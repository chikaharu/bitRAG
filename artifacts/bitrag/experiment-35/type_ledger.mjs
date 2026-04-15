import { readFileSync, readdirSync, statSync } from 'fs';
import { join, relative } from 'path';

// ── 前処理 ────────────────────────────────────────────────
function normalize(src) {
  return src.replace(/\r\n/g, '\n').replace(/\r/g, '\n')
            .replace(/\u3000/g, ' ').replace(/\t/g, ' ');
}

// ── nibble ユーティリティ ─────────────────────────────────
function nibHex(str, maxBytes = 6) {
  return Buffer.from(str.slice(0, maxBytes * 2), 'utf8')
    .slice(0, maxBytes)
    .reduce((s, b) => s + ((b >> 4) & 0xF).toString(16) + (b & 0xF).toString(16), '');
}
function decNib(hex) {
  let s = '';
  for (let i = 0; i < hex.length; i += 2) {
    const b = parseInt(hex.slice(i, i + 2), 16);
    s += b >= 0x20 && b < 0x7F ? String.fromCharCode(b) : '.';
  }
  return s;
}

// ── 語彙 intern ───────────────────────────────────────────
const typeVocab = new Map(); const typeList = [];
const valVocab  = new Map(); const valList  = [];

function iType(h) {
  let id = typeVocab.get(h);
  if (id === undefined) { id = typeList.length; typeVocab.set(h, id); typeList.push(h); }
  return id;
}
function iVal(h) {
  let id = valVocab.get(h);
  if (id === undefined) { id = valList.length; valVocab.set(h, id); valList.push(h); }
  return id;
}

// ── 仕訳エントリ種別 ─────────────────────────────────────
// 1. let NAME: TYPE = VALUE  → (TYPE, VALUE_prefix)
// 2. fn params: fn f(name: TYPE)  → (TYPE, "_param") (口座開設)
// 3. fn return: fn f() -> TYPE { FIRST_EXPR }  → (TYPE, FIRST_EXPR_prefix)
// 4. struct field: name: TYPE,  → (TYPE, "_field")

function extractEntries(text) {
  const src     = normalize(text);
  const entries = [];

  // ① let NAME: TYPE = VALUE;  (型アノテーションあり)
  const letTypedRe = /\blet\s+(?:mut\s+)?\w+\s*:\s*([^=\n]+?)\s*=\s*([^;{\n]+)/g;
  let m;
  while ((m = letTypedRe.exec(src)) !== null) {
    const t = m[1].trim(); const v = m[2].trim().slice(0, 10);
    if (t.length > 0 && !t.includes('{'))
      entries.push({ kind: 'let', typeHex: nibHex(t, 6), valHex: nibHex(v, 2), raw: `${t} = ${v}` });
  }

  // ①′ let NAME = VALUE;  (型アノテーションなし → TYPE="rust")
  const RUST_HEX = nibHex('rust', 6);
  const letUntypedRe = /\blet\s+(?:mut\s+)?\w+\s*=\s*([^;{\n]+)/g;
  while ((m = letUntypedRe.exec(src)) !== null) {
    // アノテーション付きと重複しないよう : を含む場合はスキップ
    const before = src.slice(Math.max(0, m.index - 2), m.index + 10);
    if (before.includes(':')) continue;
    const v = m[1].trim().slice(0, 10);
    entries.push({ kind: 'rust', typeHex: RUST_HEX, valHex: nibHex(v, 2), raw: `rust = ${v}` });
  }

  // ② fn params
  const fnRe = /\bfn\s+\w+[^(]*\(([^)]*)\)\s*(?:->\s*([^\n{;]+))?/g;
  while ((m = fnRe.exec(src)) !== null) {
    const params   = m[1].split(',');
    const retType  = (m[2] ?? '').trim();
    for (const p of params) {
      const pm = p.trim().match(/^(?:mut\s+)?\w+\s*:\s*(.+)$/);
      if (pm) {
        const t = pm[1].trim();
        entries.push({ kind: 'param', typeHex: nibHex(t, 6), valHex: nibHex('_p', 2), raw: `param:${t}` });
      }
    }
    // ③ 戻り型 (BODYの最初の式の先頭バイト)
    if (retType && retType.length > 0 && !retType.includes('{')) {
      // 関数本体の最初のトークンを探す
      const bodyStart = src.indexOf('{', m.index + m[0].length);
      if (bodyStart !== -1) {
        const bodyFrag = src.slice(bodyStart + 1, bodyStart + 80).trim();
        const firstTok = bodyFrag.match(/^([^\n;{}]+)/)?.[1].trim().slice(0, 10) ?? '';
        if (firstTok.length > 0)
          entries.push({ kind: 'ret', typeHex: nibHex(retType, 6), valHex: nibHex(firstTok, 2), raw: `ret:${retType} ← ${firstTok}` });
      }
    }
  }

  // ④ struct / enum フィールド: NAME: TYPE,
  const fldRe = /\b(\w+)\s*:\s*([\w&'<>[\] ,*]+?)\s*,/g;
  while ((m = fldRe.exec(src)) !== null) {
    const name = m[1], t = m[2].trim();
    if (!['let','fn','use','pub','mod','impl'].includes(name) && t.length > 0)
      entries.push({ kind: 'field', typeHex: nibHex(t, 6), valHex: nibHex('_f', 2), raw: `field:${t}` });
  }

  return entries;
}

function ledgerGrams(text) {
  const ids = new Set();
  for (const { typeHex, valHex } of extractEntries(text))
    ids.add((iType(typeHex) << 20) | iVal(valHex));
  return new Uint32Array([...ids].sort((a, b) => a - b));
}

// ── ファイル収集 ──────────────────────────────────────────
function collectRs(dir) {
  const r = [];
  for (const e of readdirSync(dir)) {
    const p = join(dir, e);
    statSync(p).isDirectory() ? r.push(...collectRs(p)) : p.endsWith('.rs') && r.push(p);
  }
  return r.sort();
}

// ── corpus 構築 ───────────────────────────────────────────
const DIR    = new URL('./github_corpus', import.meta.url).pathname;
const files  = collectRs(DIR);
const labels = files.map(f => relative(DIR, f));
console.log(`corpus: ${files.length} files`);

const fileLedgers = files.map(f => ledgerGrams(readFileSync(f, 'utf-8')));
console.log(`type vocab:  ${typeList.length}  val vocab: ${valList.length}`);

const knownSet = new Set();
for (const lg of fileLedgers) for (const g of lg) knownSet.add(g);
console.log(`known ledger grams: ${knownSet.size}\n`);

// inverted index: gram → bitmask
const inv = new Map();
for (let fi = 0; fi < files.length; fi++) {
  const bit = 1n << BigInt(fi);
  for (const g of fileLedgers[fi])
    inv.set(g, (inv.get(g) ?? 0n) | bit);
}

// ── 評価 ─────────────────────────────────────────────────
function evalCode(label, code, showAll = false) {
  const entries = extractEntries(code);
  if (entries.length === 0) { console.log(`  (no entries)  ${label}`); return; }

  const RUST_HEX = nibHex('rust', 6);
  const rustId  = typeVocab.get(RUST_HEX);
  const alienE  = [];
  for (const e of entries) {
    // param / field は「口座開設」のみ — 仕訳 VALUE がないので alien 判定しない
    if (e.kind === 'param' || e.kind === 'field') continue;

    const tid = typeVocab.get(e.typeHex);
    const vid = valVocab.get(e.valHex);

    // ① 完全一致: TYPE×VAL が known
    const g = (tid !== undefined && vid !== undefined) ? (tid << 20) | vid : -1;
    if (g !== -1 && knownSet.has(g)) continue;

    // ② フォールバック: rust×VAL (TYPE が corpus 未知 → rust 口座で代替)
    const gRust = (rustId !== undefined && vid !== undefined) ? (rustId << 20) | vid : -1;
    if (gRust !== -1 && knownSet.has(gRust)) { e.fallback = true; continue; }

    // ③ VAL 自体が corpus 未知 → alien
    alienE.push(e);
  }

  const er  = (alienE.length / entries.length * 100).toFixed(1);
  const bar = '▓'.repeat(Math.round(alienE.length / entries.length * 20)).padEnd(20);
  console.log(`${er.padStart(5)}%  ${bar}  ${label}  (${entries.length}件 alien:${alienE.length})`);

  const toShow = showAll ? entries : alienE;
  for (const e of toShow) {
    const g = (typeVocab.get(e.typeHex) !== undefined && valVocab.get(e.valHex) !== undefined)
      ? ((typeVocab.get(e.typeHex)) << 20) | valVocab.get(e.valHex) : -1;
    const mark = knownSet.has(g) ? '✅' : '❌ alien';
    console.log(`       [${e.kind}] TYPE="${decNib(e.typeHex)}"  VAL="${decNib(e.valHex)}"  ${mark}`);
  }
}

// ── ✅ 正常 ───────────────────────────────────────────────
console.log('── ✅ 正常 ──────────────────────────────────────────────');
evalCode('単純関数',
  `fn add(x: i32, y: i32) -> i32 { x + y }`, true);
evalCode('文字列返却',
  `fn greet(name: &str) -> String { format!("hello {}", name) }`, true);
evalCode('Vec操作',
  `fn push_val(v: &mut Vec<i32>, n: i32) { v.push(n); }`, true);
evalCode('bool返却',
  `fn is_empty(s: &str) -> bool { s.is_empty() }`, true);

// ── ❌ 型ミスマッチ ────────────────────────────────────────
console.log('\n── ❌ 型ミスマッチ ──────────────────────────────────────');
evalCode('i32返却関数で文字列を返す',
  `fn bad() -> i32 { "hello" }`, true);
evalCode('&str返却関数で整数を返す',
  `fn bad() -> &str { 42 }`, true);
evalCode('bool返却で整数を返す',
  `fn bad() -> bool { 42 }`, true);
evalCode('let: i32に文字列',
  `fn bad() { let x: i32 = "hello"; }`, true);

// ── corpus の頻出勘定科目 ─────────────────────────────────
console.log('\n── corpus 頻出 TYPE 勘定科目 ────────────────────────────');
const tf = new Array(typeList.length).fill(0);
for (const lg of fileLedgers)
  for (const g of lg) tf[g >> 20]++;
[...tf.entries()]
  .sort((a, b) => b[1] - a[1]).slice(0, 15)
  .forEach(([id, n]) => console.log(`  ${String(n).padStart(4)}  "${decNib(typeList[id])}"`));
