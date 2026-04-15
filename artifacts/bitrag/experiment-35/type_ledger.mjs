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

// ── 型名 u4 nibble gram (スコープなし) ──────────────────────
const TYPE_N = [2, 4, 6, 8];
function typeNibGrams(typeStr) {
  const bytes = Buffer.from(typeStr, 'utf8');
  const grams = new Set();
  const nib   = [];
  for (const b of bytes) {
    nib.push((b >> 4) & 0xF, b & 0xF);
    for (const n of TYPE_N)
      if (nib.length >= n)
        grams.add(nib.slice(nib.length - n).map(v => v.toString(16)).join(''));
  }
  return grams;
}

function jaccardTypeGrams(ga, gb) {
  let inter = 0;
  for (const g of ga) if (gb.has(g)) inter++;
  return inter / (ga.size + gb.size - inter);
}

// ── 語彙 intern ───────────────────────────────────────────
const typeVocab = new Map(); const typeList = [];  // typeHex → id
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

// ── 仕訳エントリ抽出 ─────────────────────────────────────
function extractEntries(text) {
  const src     = normalize(text);
  const entries = [];
  const RUST_HEX = nibHex('rust', 6);
  let m;

  // ① let NAME: TYPE = VALUE  (アノテーションあり)
  const letTypedRe = /\blet\s+(?:mut\s+)?\w+\s*:\s*([^=\n]+?)\s*=\s*([^;{\n]+)/g;
  while ((m = letTypedRe.exec(src)) !== null) {
    const t = m[1].trim(), v = m[2].trim().slice(0, 10);
    if (t.length > 0 && !t.includes('{'))
      entries.push({ kind: 'let', typeStr: t, typeHex: nibHex(t, 6), valHex: nibHex(v, 2), raw: `${t} = ${v}` });
  }

  // ①' let NAME = VALUE  (アノテーションなし → rust 型)
  const letUntypedRe = /\blet\s+(?:mut\s+)?\w+\s*=\s*([^;{\n]+)/g;
  while ((m = letUntypedRe.exec(src)) !== null) {
    const before = src.slice(Math.max(0, m.index - 2), m.index + 10);
    if (before.includes(':')) continue;
    const v = m[1].trim().slice(0, 10);
    entries.push({ kind: 'rust', typeStr: 'rust', typeHex: RUST_HEX, valHex: nibHex(v, 2), raw: `rust = ${v}` });
  }

  // ② fn パラメータ (口座開設のみ — alien 判定除外)
  const fnRe = /\bfn\s+\w+[^(]*\(([^)]*)\)\s*(?:->\s*([^\n{;]+))?/g;
  while ((m = fnRe.exec(src)) !== null) {
    for (const p of m[1].split(',')) {
      const pm = p.trim().match(/^(?:mut\s+)?\w+\s*:\s*(.+)$/);
      if (pm) {
        const t = pm[1].trim();
        entries.push({ kind: 'param', typeStr: t, typeHex: nibHex(t, 6), valHex: nibHex('_p', 2), raw: `param:${t}` });
      }
    }
    // ③ 戻り型 × 本体先頭
    const retType = (m[2] ?? '').trim();
    if (retType.length > 0 && !retType.includes('{')) {
      const bodyStart = src.indexOf('{', m.index + m[0].length);
      if (bodyStart !== -1) {
        const firstTok = src.slice(bodyStart + 1, bodyStart + 80).trim()
          .match(/^([^\n;{}]+)/)?.[1].trim().slice(0, 10) ?? '';
        if (firstTok.length > 0)
          entries.push({ kind: 'ret', typeStr: retType, typeHex: nibHex(retType, 6), valHex: nibHex(firstTok, 2), raw: `ret:${retType} ← ${firstTok}` });
      }
    }
  }

  // ④ struct / enum フィールド (口座開設のみ)
  const fldRe = /\b(\w+)\s*:\s*([\w&'<>[\] ,*]+?)\s*,/g;
  while ((m = fldRe.exec(src)) !== null) {
    const name = m[1], t = m[2].trim();
    if (!['let','fn','use','pub','mod','impl'].includes(name) && t.length > 0)
      entries.push({ kind: 'field', typeStr: t, typeHex: nibHex(t, 6), valHex: nibHex('_f', 2), raw: `field:${t}` });
  }

  return entries;
}

function ledgerGrams(text) {
  const ids = new Set();
  for (const { typeHex, valHex } of extractEntries(text))
    ids.add((iType(typeHex) << 20) | iVal(valHex));
  return new Uint32Array([...ids].sort((a, b) => a - b));
}

// ── ファイル収集 & corpus 構築 ────────────────────────────
function collectRs(dir) {
  const r = [];
  for (const e of readdirSync(dir)) {
    const p = join(dir, e);
    statSync(p).isDirectory() ? r.push(...collectRs(p)) : p.endsWith('.rs') && r.push(p);
  }
  return r.sort();
}

const DIR    = new URL('./github_corpus', import.meta.url).pathname;
const files  = collectRs(DIR);
console.log(`corpus: ${files.length} files`);

const fileLedgers = files.map(f => ledgerGrams(readFileSync(f, 'utf-8')));
const knownSet = new Set();
for (const lg of fileLedgers) for (const g of lg) knownSet.add(g);

console.log(`type vocab: ${typeList.length}  val vocab: ${valList.length}  ledger grams: ${knownSet.size}`);

// ── 型類似度行列 (corpus 確定後に構築) ────────────────────
// typeList[i] は nibHex — 元の型文字列に戻す逆引きが必要
// iType() は nibHex をキーにしているので、型文字列は entries の typeStr から収集
const typeStrById = new Array(typeList.length).fill('');

// corpus ファイルから全型文字列を収集して逆引きを埋める
for (const f of files) {
  for (const e of extractEntries(readFileSync(f, 'utf-8'))) {
    const id = typeVocab.get(e.typeHex);
    if (id !== undefined && typeStrById[id] === '') typeStrById[id] = e.typeStr;
  }
}

// 型名 nibble gram セット (全既知型)
const typeGramSets = typeStrById.map(t => t ? typeNibGrams(t) : new Set());

// 未知型 → 最近傍既知型 (類似度行列をオンザフライ計算)
function nearestKnownTypeId(unknownTypeStr, minSim = 0.05) {
  const qg = typeNibGrams(unknownTypeStr);
  let bestId = -1, bestSim = minSim;
  for (let id = 0; id < typeList.length; id++) {
    if (!typeGramSets[id].size) continue;
    const s = jaccardTypeGrams(qg, typeGramSets[id]);
    if (s > bestSim) { bestSim = s; bestId = id; }
  }
  return { id: bestId, sim: bestSim };
}

// ── 評価 ─────────────────────────────────────────────────
const RUST_HEX = nibHex('rust', 6);
const rustId   = typeVocab.get(RUST_HEX);

function resolveEntry(e) {
  if (e.kind === 'param' || e.kind === 'field') return { status: 'skip' };
  const tid = typeVocab.get(e.typeHex);
  const vid = valVocab.get(e.valHex);

  // ① TYPE×VAL 完全一致
  const g = (tid !== undefined && vid !== undefined) ? (tid << 20) | vid : -1;
  if (g !== -1 && knownSet.has(g)) return { status: 'exact' };

  // ② rust×VAL フォールバック
  const gRust = (rustId !== undefined && vid !== undefined) ? (rustId << 20) | vid : -1;
  if (gRust !== -1 && knownSet.has(gRust)) return { status: 'rust_fb' };

  // ③ 未知型 u4 × 類似度行列 フォールバック
  if (vid !== undefined) {
    const { id: nearId, sim } = nearestKnownTypeId(e.typeStr);
    if (nearId !== -1) {
      const gNear = (nearId << 20) | vid;
      if (knownSet.has(gNear))
        return { status: 'sim_fb', nearType: typeStrById[nearId], sim };
    }
  }

  // ④ alien
  return { status: 'alien' };
}

function evalCode(label, code, showAll = false) {
  const entries = extractEntries(code);
  if (!entries.length) { console.log(`  (no entries)  ${label}`); return; }

  let alienCnt = 0, total = 0;
  const lines = [];
  for (const e of entries) {
    const r = resolveEntry(e);
    if (r.status === 'skip') continue;
    total++;
    const isAlien = r.status === 'alien';
    if (isAlien) alienCnt++;
    if (showAll || isAlien) {
      const mark = {
        exact:   '✅ exact',
        rust_fb: '🔁 rust',
        sim_fb:  `🔍 sim→${r.nearType}(${(r.sim*100).toFixed(0)}%)`,
        alien:   '❌ alien',
      }[r.status];
      lines.push(`       [${e.kind}] TYPE="${e.typeStr.slice(0,20)}"  VAL="${decNib(e.valHex)}"  ${mark}`);
    }
  }

  const er  = total === 0 ? '  0.0' : (alienCnt / total * 100).toFixed(1);
  const bar = total === 0 ? ' '.repeat(20) : '▓'.repeat(Math.round(alienCnt / total * 20)).padEnd(20);
  console.log(`${er.padStart(5)}%  ${bar}  ${label}  (${total}件 alien:${alienCnt})`);
  lines.forEach(l => console.log(l));
}

// ── ✅ 正常 ───────────────────────────────────────────────
console.log('\n── ✅ 正常 ──────────────────────────────────────────────');
evalCode('単純関数',       `fn add(x: i32, y: i32) -> i32 { x + y }`, true);
evalCode('文字列返却',     `fn greet(name: &str) -> String { format!("hello {}", name) }`, true);
evalCode('Vec 操作',       `fn push_val(v: &mut Vec<i32>, n: i32) { v.push(n); }`, true);
evalCode('bool 返却',      `fn is_empty(s: &str) -> bool { s.is_empty() }`, true);
evalCode('Option 返却',    `fn find(v: &[u8], n: u8) -> Option<usize> { v.iter().position(|&x| x == n) }`, true);
evalCode('HashMap 操作',   `fn count(m: &mut HashMap<String, u64>, k: &str) { let e = m.entry(k.to_string()).or_insert(0); *e += 1; }`, true);

// ── ❌ 型ミスマッチ ────────────────────────────────────────
console.log('\n── ❌ 型ミスマッチ ──────────────────────────────────────');
evalCode('i32 返却 → 文字列',    `fn bad() -> i32 { "hello" }`, true);
evalCode('&str 返却 → 整数',     `fn bad() -> &str { 42 }`, true);
evalCode('bool 返却 → 整数',     `fn bad() -> bool { 42 }`, true);
evalCode('let i32 = 文字列',     `fn bad() { let x: i32 = "hello"; }`, true);
evalCode('Option → 裸の整数',    `fn bad() -> Option<i32> { 42 }`, true);

// ── 類似度行列のサマリ ────────────────────────────────────
console.log('\n── 未知型の最近傍推定 ───────────────────────────────────');
const testUnknowns = ['i32','i64','u32','f64','Vec<i32>','&mut i32','HashMap<String,i32>','Option<i32>'];
for (const ut of testUnknowns) {
  const { id, sim } = nearestKnownTypeId(ut);
  const near = id !== -1 ? typeStrById[id] : '(none)';
  const inV  = typeVocab.has(nibHex(ut, 6)) ? '✅' : '❌';
  console.log(`  ${inV} ${ut.padEnd(26)} → nearest: "${near}" (${(sim*100).toFixed(1)}%)`);
}

// ── corpus 頻出 TYPE ─────────────────────────────────────
console.log('\n── corpus 頻出 TYPE 勘定科目 (上位 15) ─────────────────');
const tf = new Array(typeList.length).fill(0);
for (const lg of fileLedgers) for (const g of lg) tf[g >> 20]++;
[...tf.entries()].sort((a,b)=>b[1]-a[1]).slice(0,15)
  .forEach(([id,n]) => console.log(`  ${String(n).padStart(4)}  "${typeStrById[id] || decNib(typeList[id])}"`));
