import { readFileSync, readdirSync, statSync } from 'fs';
import { join, relative } from 'path';

// ── 前処理 ────────────────────────────────────────────────
function normalize(src) {
  return src.replace(/\r\n/g, '\n').replace(/\r/g, '\n')
            .replace(/\u3000/g, ' ').replace(/\t/g, ' ');
}

// ── nibble hex ────────────────────────────────────────────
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

// ── Shift + popcount Jaccard ──────────────────────────────
// nibble gram → 1024-bit bitset (32×Uint32)
// TYPE_N/VAL_N = [2,4,6,8]: セグメント 0-3 各 256 bits
// bit = (segIdx << 8) | (gramInt & 0xFF)
function popcount32(v) {
  v = v | 0;
  v -= (v >>> 1) & 0x55555555;
  v  = (v & 0x33333333) + ((v >>> 2) & 0x33333333);
  v  = (v + (v >>> 4)) & 0x0F0F0F0F;
  return Math.imul(v, 0x01010101) >>> 24;
}
function jaccardBits(a, b) {
  let inter = 0, union = 0;
  for (let i = 0; i < 32; i++) {
    inter += popcount32(a[i] & b[i]);
    union += popcount32(a[i] | b[i]);
  }
  return union === 0 ? 0 : inter / union;
}

// ── TYPE 次元: u4 nibble gram ─────────────────────────────
const TYPE_N = [2, 4, 6, 8];
function typeGramBits(str) {
  const bits = new Uint32Array(32);
  const bytes = Buffer.from(str, 'utf8'), nib = [];
  for (const b of bytes) {
    nib.push((b >> 4) & 0xF, b & 0xF);
    for (let si = 0; si < TYPE_N.length; si++) {
      const n = TYPE_N[si];
      if (nib.length < n) continue;
      let gv = 0;
      for (let j = nib.length - n; j < nib.length; j++) gv = (gv << 4) | nib[j];
      const bit = (si << 8) | (gv & 0xFF);
      bits[bit >>> 5] |= 1 << (bit & 31);
    }
  }
  return bits;
}

// ── VAL 次元: nibble hex 文字列をそのまま nibble gram 化 ──
const VAL_N = [2, 4, 6, 8];
function valGramBits(valHex) {
  const bits = new Uint32Array(32);
  const nibs = [...valHex].map(c => parseInt(c, 16));
  for (let si = 0; si < VAL_N.length; si++) {
    const n = VAL_N[si];
    for (let i = 0; i <= nibs.length - n; i++) {
      let gv = 0;
      for (let j = i; j < i + n; j++) gv = (gv << 4) | nibs[j];
      const bit = (si << 8) | (gv & 0xFF);
      bits[bit >>> 5] |= 1 << (bit & 31);
    }
  }
  return bits;
}

function jaccard(ga, gb) {
  let inter = 0;
  for (const g of ga) if (gb.has(g)) inter++;
  return inter / (ga.size + gb.size - inter);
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

// ── 仕訳抽出 ─────────────────────────────────────────────
function extractEntries(text) {
  const src = normalize(text), entries = [], RUST_HEX = nibHex('rust', 6);
  let m;

  // ① let NAME: TYPE = VALUE  (アノテーションあり)
  const letTyped = /\blet\s+(?:mut\s+)?\w+\s*:\s*([^=\n]+?)\s*=\s*([^;{\n]+)/g;
  while ((m = letTyped.exec(src)) !== null) {
    const t = m[1].trim(), v = m[2].trim().slice(0, 20);
    if (t.length && !t.includes('{'))
      entries.push({ kind:'let', typeStr:t, typeHex:nibHex(t,6), valHex:nibHex(v,4), raw:`${t}=${v}` });
  }
  // ①' let NAME = VALUE  (型なし → rust)
  const letUntyped = /\blet\s+(?:mut\s+)?\w+\s*=\s*([^;{\n]+)/g;
  while ((m = letUntyped.exec(src)) !== null) {
    if (src.slice(Math.max(0, m.index - 2), m.index + 10).includes(':')) continue;
    const v = m[1].trim().slice(0, 20);
    entries.push({ kind:'rust', typeStr:'rust', typeHex:RUST_HEX, valHex:nibHex(v,4), raw:`rust=${v}` });
  }
  // ② fn params (口座開設のみ)
  const fnRe = /\bfn\s+\w+[^(]*\(([^)]*)\)\s*(?:->\s*([^\n{;]+))?/g;
  while ((m = fnRe.exec(src)) !== null) {
    for (const p of m[1].split(',')) {
      const pm = p.trim().match(/^(?:mut\s+)?\w+\s*:\s*(.+)$/);
      if (pm) { const t = pm[1].trim(); entries.push({ kind:'param', typeStr:t, typeHex:nibHex(t,6), valHex:nibHex('_p__',4), raw:`param:${t}` }); }
    }
    // ③ 戻り型 × 本体先頭
    const ret = (m[2] ?? '').trim();
    if (ret.length && !ret.includes('{')) {
      const bs = src.indexOf('{', m.index + m[0].length);
      if (bs !== -1) {
        const ft = src.slice(bs+1, bs+80).trim().match(/^([^\n;{}]+)/)?.[1].trim().slice(0,20) ?? '';
        if (ft.length) entries.push({ kind:'ret', typeStr:ret, typeHex:nibHex(ret,6), valHex:nibHex(ft,4), raw:`ret:${ret}←${ft}` });
      }
    }
  }
  // ④ フィールド (口座開設のみ)
  const fldRe = /\b(\w+)\s*:\s*([\w&'<>[\] ,*]+?)\s*,/g;
  while ((m = fldRe.exec(src)) !== null) {
    const name = m[1], t = m[2].trim();
    if (!['let','fn','use','pub','mod','impl'].includes(name) && t.length)
      entries.push({ kind:'field', typeStr:t, typeHex:nibHex(t,6), valHex:nibHex('_f__',4), raw:`field:${t}` });
  }
  return entries;
}

function ledgerGrams(text) {
  const ids = new Set();
  for (const { typeHex, valHex } of extractEntries(text))
    ids.add((iType(typeHex) << 20) | iVal(valHex));
  return new Uint32Array([...ids].sort((a, b) => a - b));
}

// ── インフラ行列 (rust 口座に事前投入) ──────────────────────
// corpus なしでも既知にすべき共通 Rust 表現を rust×val として登録する
const INFRA_CODE = `
fn _infra_bool(s: &str, v: &[u8], x: i32, b: bool) {
  let _ = s.is_empty();
  let _ = s.starts_with("");
  let _ = s.ends_with("");
  let _ = s.contains("");
  let _ = v.is_empty();
  let _ = x == 0;
  let _ = x != 0;
  let _ = x < 0;
  let _ = x > 0;
  let _ = x <= 0;
  let _ = x >= 0;
  let _ = !b;
  let _ = true;
  let _ = false;
  let _ = b && b;
  let _ = b || b;
}
fn _infra_option(v: &[u8], s: &str, x: i32) {
  let _ = v.iter().position(|&c| c == 0);
  let _ = v.iter().find(|&&c| c == 0);
  let _ = s.find('a');
  let _ = s.chars().next();
  let _ = Some(x);
  let _ = None::<i32>;
  let _ = v.get(0);
  let _ = v.first();
  let _ = v.last();
}
fn _infra_numeric(x: i32, y: i32, n: usize, m: usize, v: &[u8]) {
  let _ = x + y;
  let _ = x - y;
  let _ = x * y;
  let _ = x / y;
  let _ = x % y;
  let _ = n + m;
  let _ = n - m;
  let _ = n * m;
  let _ = v.len();
  let _ = n.len();
  let _ = 0usize;
  let _ = 0u8;
  let _ = 0i32;
  let _ = 1;
  let _ = 0;
}
fn _infra_string(s: &str, t: &str) {
  let _ = format!("{}", s);
  let _ = s.to_string();
  let _ = String::from(s);
  let _ = s.to_owned();
  let _ = s.trim().to_string();
  let _ = s.replace("", "");
  let _ = vec![s.to_string()];
}
fn _infra_result(s: &str) {
  let _ = Ok(());
  let _ = Err(s);
  let _ = Ok(s);
  let _ = s.parse::<i32>();
  let _ = s.parse::<u64>();
}
fn _infra_iter(v: &[u8], s: &str) {
  let _ = v.iter();
  let _ = v.iter().collect::<Vec<_>>();
  let _ = v.iter().map(|x| x);
  let _ = v.iter().filter(|x| true);
  let _ = v.iter().enumerate();
  let _ = s.chars();
  let _ = s.bytes();
  let _ = s.split(' ');
  let _ = s.lines();
}
fn _infra_misc() {
  let _ = self.method();
  let _ = Default::default();
  let _ = Vec::new();
  let _ = HashMap::new();
  let _ = String::new();
}
`;

// ── corpus 構築 ───────────────────────────────────────────
function collectRs(dir) {
  const r = [];
  for (const e of readdirSync(dir)) {
    const p = join(dir, e);
    statSync(p).isDirectory() ? r.push(...collectRs(p)) : p.endsWith('.rs') && r.push(p);
  }
  return r.sort();
}

const DIR   = new URL('./github_corpus', import.meta.url).pathname;
const files = collectRs(DIR);

// インフラ行列を最初に登録 → rust×val として knownSet に入る
const knownSet = new Set();
for (const g of ledgerGrams(INFRA_CODE)) knownSet.add(g);
const infraSize = knownSet.size;

const fileLedgers = files.map(f => ledgerGrams(readFileSync(f, 'utf-8')));
for (const lg of fileLedgers) for (const g of lg) knownSet.add(g);

// 型文字列の逆引き
const typeStrById = new Array(typeList.length).fill('');
for (const f of files)
  for (const e of extractEntries(readFileSync(f, 'utf-8'))) {
    const id = typeVocab.get(e.typeHex);
    if (id !== undefined && !typeStrById[id]) typeStrById[id] = e.typeStr;
  }

console.log(`infra grams: ${infraSize}  corpus: ${files.length} files`);
console.log(`TYPE vocab: ${typeList.length}  VAL vocab: ${valList.length}  ledger grams: ${knownSet.size}  (infra+corpus)`);

// ── 型推定インフラ² ───────────────────────────────────────
// TYPE × VAL bitset (Shift+popcount Jaccard で高速化)
const typeBitsets = typeStrById.map(t => t ? typeGramBits(t) : null);
const valBitsets  = valList.map(h => valGramBits(h));

// TYPE 最近傍
function nearestType(typeStr, minSim = 0.05) {
  const qb = typeGramBits(typeStr);
  let bestId = -1, bestSim = minSim;
  for (let id = 0; id < typeList.length; id++) {
    const b = typeBitsets[id];
    if (!b) continue;
    const s = jaccardBits(qb, b);
    if (s > bestSim) { bestSim = s; bestId = id; }
  }
  return { id: bestId, sim: bestSim, str: bestId >= 0 ? typeStrById[bestId] : '' };
}

// VAL 最近傍
function nearestVal(valHex, minSim = 0.10) {
  const qb = valGramBits(valHex);
  let bestId = -1, bestSim = minSim;
  for (let id = 0; id < valList.length; id++) {
    const b = valBitsets[id];
    if (!b) continue;
    const s = jaccardBits(qb, b);
    if (s > bestSim) { bestSim = s; bestId = id; }
  }
  return { id: bestId, sim: bestSim, hex: bestId >= 0 ? valList[bestId] : '' };
}

// ── 虚構挿入 ─────────────────────────────────────────────
// sim(Ti, Tj) >= θ のとき Ti の VAL 分布を Tj にも転写して knownSet を拡張。
// TYPE 構造的類似 (Option<X>→Option<Y>, Vec<X>→Vec<Y> など) を一般化する。
// jaccardBits (Shift+popcount) で O(n²) を高速化。
function fictivalInsertion(θ = 0.25) {
  const valsByTid = new Map();
  for (const g of knownSet) {
    const t = g >>> 20, v = g & 0xFFFFF;
    if (!valsByTid.has(t)) valsByTid.set(t, new Set());
    valsByTid.get(t).add(v);
  }
  let inserted = 0;
  const n = typeList.length;
  for (let ti = 0; ti < n; ti++) {
    const vset = valsByTid.get(ti);
    if (!vset || !vset.size) continue;
    const bi = typeBitsets[ti];
    if (!bi) continue;
    for (let tj = 0; tj < n; tj++) {
      if (tj === ti) continue;
      const bj = typeBitsets[tj];
      if (!bj) continue;
      if (jaccardBits(bi, bj) < θ) continue;
      for (const vid of vset) {
        const ng = (tj << 20) | vid;
        if (!knownSet.has(ng)) { knownSet.add(ng); inserted++; }
      }
    }
  }
  return { inserted, valsByTid };
}

const RUST_ID = typeVocab.get(nibHex('rust', 6));

// 虚構挿入を実行
const { inserted: fiInserted, valsByTid } = fictivalInsertion(0.25);
console.log(`虚構挿入: +${fiInserted} grams → total ${knownSet.size}`);

// ── 5段フォールバック解決 ─────────────────────────────────
function resolveEntry(e) {
  if (e.kind === 'param' || e.kind === 'field') return { status: 'skip' };

  const tid = typeVocab.get(e.typeHex);
  const vid = valVocab.get(e.valHex);

  const try_ = (t, v, tag) => {
    if (t === undefined || v === undefined) return null;
    const g = (t << 20) | v;
    return knownSet.has(g) ? tag : null;
  };

  // ① TYPE × VAL  (exact または虚構挿入済み)
  const r1 = try_(tid, vid, { status:'exact' });
  if (r1) return r1;

  // ② rust × VAL
  const r2 = try_(RUST_ID, vid, { status:'rust_fb' });
  if (r2) return r2;

  // ③ nearest(TYPE) × VAL
  const nt = nearestType(e.typeStr);
  if (nt.id >= 0) {
    const r3 = try_(nt.id, vid, { status:'type_sim', nearType:nt.str, typeSim:nt.sim });
    if (r3) return r3;
  }

  // ④ TYPE × nearest(VAL)
  const nv = nearestVal(e.valHex);
  if (tid !== undefined && nv.id >= 0) {
    const r4 = try_(tid, nv.id, { status:'val_sim', nearVal:nv.hex, valSim:nv.sim });
    if (r4) return r4;
  }

  // ⑤ nearest(TYPE) × nearest(VAL)
  if (nt.id >= 0 && nv.id >= 0 && nt.sim >= 0.25 && nv.sim >= 0.25) {
    const r5 = try_(nt.id, nv.id, { status:'both_sim', nearType:nt.str, typeSim:nt.sim, nearVal:nv.hex, valSim:nv.sim });
    if (r5) return r5;
  }

  return { status: 'alien' };
}

// ── 評価 ─────────────────────────────────────────────────
function evalCode(label, code, showAll = false) {
  const entries = extractEntries(code);
  let alien = 0, total = 0;
  const lines = [];
  for (const e of entries) {
    const r = resolveEntry(e);
    if (r.status === 'skip') continue;
    total++;
    if (r.status === 'alien') alien++;
    if (showAll || r.status === 'alien') {
      let mark;
      switch (r.status) {
        case 'exact':    mark = '✅①'; break;
        case 'rust_fb':  mark = '🔁②rust'; break;
        case 'type_sim': mark = `🔍③type→${r.nearType}(${(r.typeSim*100).toFixed(0)}%)`; break;
        case 'val_sim':  mark = `🔍④val→"${decNib(r.nearVal)}"(${(r.valSim*100).toFixed(0)}%)`; break;
        case 'both_sim': mark = `🔍⑤${r.nearType}×"${decNib(r.nearVal)}"(T${(r.typeSim*100).toFixed(0)}%V${(r.valSim*100).toFixed(0)}%)`; break;
        default:         mark = '❌alien';
      }
      lines.push(`       [${e.kind}] "${e.typeStr.slice(0,18)}" × "${decNib(e.valHex)}"  ${mark}`);
    }
  }
  const er = total ? (alien/total*100).toFixed(1) : '0.0';
  const bar = total ? '▓'.repeat(Math.round(alien/total*20)).padEnd(20) : ' '.repeat(20);
  console.log(`${er.padStart(5)}%  ${bar}  ${label}  (${total}件 alien:${alien})`);
  lines.forEach(l => console.log(l));
}

// ── ✅ 正常 ───────────────────────────────────────────────
console.log('\n── ✅ 正常 ──────────────────────────────────────────────');
evalCode('単純関数',     `fn add(x: i32, y: i32) -> i32 { x + y }`, true);
evalCode('文字列返却',   `fn greet(name: &str) -> String { format!("hello {}", name) }`, true);
evalCode('Vec 操作',     `fn push(v: &mut Vec<i32>, n: i32) { v.push(n); }`, true);
evalCode('bool 返却',    `fn is_empty(s: &str) -> bool { s.is_empty() }`, true);
evalCode('Option 返却',  `fn find(v: &[u8], n: u8) -> Option<usize> { v.iter().position(|&x| x == n) }`, true);

// ── ❌ 型ミスマッチ ────────────────────────────────────────
console.log('\n── ❌ 型ミスマッチ ──────────────────────────────────────');
evalCode('i32 → 文字列',   `fn bad() -> i32 { "hello" }`, true);
evalCode('&str → 整数',    `fn bad() -> &str { 42 }`, true);
evalCode('bool → 整数',    `fn bad() -> bool { 42 }`, true);
evalCode('Option → 整数',  `fn bad() -> Option<i32> { 42 }`, true);
evalCode('let i32 = str',  `fn bad() { let x: i32 = "hi"; }`, true);

// ── VAL 類似度の例 ────────────────────────────────────────
console.log('\n── VAL nibble gram 類似度 ───────────────────────────────');
const sampleVals = ['"hello"', 's.is_e', 'v.iter', 'x + y', '42u32', 'true', 'format', 'Some(x'];
for (const a of sampleVals) {
  const ah = nibHex(a, 4);
  const top = sampleVals.filter(b => b !== a).map(b => {
    const bh = nibHex(b, 4);
    return { b, sim: jaccard(valNibGrams(ah), valNibGrams(bh)) };
  }).sort((x,y)=>y.sim-x.sim).slice(0,3);
  console.log(`  "${a}" → ${top.map(t=>`"${t.b}"(${(t.sim*100).toFixed(0)}%)`).join('  ')}`);
}
