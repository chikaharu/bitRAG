import { readFileSync, readdirSync, statSync } from 'fs';
import { join, relative } from 'path';

// ── u4 nibble gram (型名用・スコープなし) ────────────────
const N_SIZES = [2, 4, 6, 8];

function typeNibGrams(typeStr) {
  const bytes = Buffer.from(typeStr, 'utf8');
  const grams = new Set();
  const nib   = [];
  for (const b of bytes) {
    nib.push((b >> 4) & 0xF, b & 0xF);
    for (const n of N_SIZES) {
      if (nib.length >= n)
        grams.add(nib.slice(nib.length - n).map(v => v.toString(16)).join(''));
    }
  }
  return grams;
}

// ── 型 intern ────────────────────────────────────────────
const typeVocab = new Map(); // string → id
const typeList  = [];        // id → string

function intern(t) {
  let id = typeVocab.get(t);
  if (id === undefined) { id = typeList.length; typeVocab.set(t, id); typeList.push(t); }
  return id;
}

// ── Jaccard (nibble gram ベース) ──────────────────────────
function jaccardTypes(a, b) {
  const ga = typeNibGrams(a), gb = typeNibGrams(b);
  let inter = 0;
  for (const g of ga) if (gb.has(g)) inter++;
  return inter / (ga.size + gb.size - inter);
}

// ── corpus から型名を収集 ─────────────────────────────────
function normalize(src) {
  return src.replace(/\r\n/g, '\n').replace(/\r/g, '\n')
            .replace(/\u3000/g, ' ').replace(/\t/g, ' ');
}

function collectRs(dir) {
  const r = [];
  for (const e of readdirSync(dir)) {
    const p = join(dir, e);
    statSync(p).isDirectory() ? r.push(...collectRs(p)) : p.endsWith('.rs') && r.push(p);
  }
  return r.sort();
}

function extractTypes(src) {
  const types = new Set(['rust']); // rust 型を常に含める
  const norm  = normalize(src);

  // fn params: fn f(name: TYPE)
  const fnRe = /\bfn\s+\w+[^(]*\(([^)]*)\)/g;
  let m;
  while ((m = fnRe.exec(norm)) !== null) {
    for (const p of m[1].split(',')) {
      const pm = p.trim().match(/^(?:mut\s+)?\w+\s*:\s*(.+)$/);
      if (pm) types.add(pm[1].trim().slice(0, 30));
    }
  }
  // let NAME: TYPE = ...
  const letRe = /\blet\s+(?:mut\s+)?\w+\s*:\s*([^=\n]{1,30}?)\s*=/g;
  while ((m = letRe.exec(norm)) !== null) {
    const t = m[1].trim();
    if (t.length > 0 && !t.includes('{')) types.add(t);
  }
  // -> TYPE (return)
  const retRe = /->\s*([\w&'<>[\] ,*:]+?)(?:\s*(?:where|{|;))/g;
  while ((m = retRe.exec(norm)) !== null) {
    const t = m[1].trim().slice(0, 30);
    if (t.length > 0) types.add(t);
  }
  return types;
}

const DIR   = new URL('./github_corpus', import.meta.url).pathname;
const files = collectRs(DIR);
for (const f of files) {
  for (const t of extractTypes(readFileSync(f, 'utf-8'))) intern(t);
}

const N = typeList.length;
console.log(`corpus type vocab: ${N} 種類\n`);

// ── 類似度行列 (N×N, float32) ─────────────────────────────
const sim = new Float32Array(N * N);
for (let i = 0; i < N; i++) {
  sim[i * N + i] = 1.0;
  for (let j = i + 1; j < N; j++) {
    const s = jaccardTypes(typeList[i], typeList[j]);
    sim[i * N + j] = s;
    sim[j * N + i] = s;
  }
}

// ── 最近傍関数 ────────────────────────────────────────────
function nearest(typeStr, topK = 5) {
  const id   = typeVocab.get(typeStr);
  const row  = id !== undefined
    ? Array.from({ length: N }, (_, j) => ({ type: typeList[j], sim: sim[id * N + j] }))
    : typeList.map(t => ({ type: t, sim: jaccardTypes(typeStr, t) }));
  return row
    .filter(r => r.type !== typeStr)
    .sort((a, b) => b.sim - a.sim)
    .slice(0, topK);
}

// ── 既知型クラスタ (上位型の近傍) ────────────────────────
console.log('── 既知型の最近傍 (類似度行列から) ──────────────────────');
const keyTypes = ['rust', 'bool', '&str', 'String', 'Option', 'Result', 'usize', 'Self'];
for (const t of keyTypes) {
  if (!typeVocab.has(t)) continue;
  const top = nearest(t, 4);
  const ns  = top.map(r => `${r.type}(${(r.sim*100).toFixed(0)}%)`).join('  ');
  console.log(`  ${t.padEnd(12)} → ${ns}`);
}

// ── 未知型の推定 ──────────────────────────────────────────
console.log('\n── 未知型 → 最近傍既知型による型推定 ───────────────────');
const unknownTypes = [
  'i32', 'i64', 'u32', 'u8', 'f64',
  'Vec<i32>', 'Vec<String>', 'Vec<u8>',
  '&mut i32', '&mut Vec<i32>',
  'HashMap<String, i32>',
  '&[u8]', 'Option<i32>', 'Result<i32, String>',
];

for (const ut of unknownTypes) {
  const top = nearest(ut, 3);
  const ns  = top.map(r => `${r.type}(${(r.sim*100).toFixed(0)}%)`).join('  ');
  const inVocab = typeVocab.has(ut) ? '✅ known' : '❌ unknown';
  console.log(`  ${inVocab}  ${ut.padEnd(28)} → ${ns}`);
}

// ── 型グループ (cluster by sim > 0.3) ────────────────────
console.log('\n── 型クラスタ (Jaccard > 30%) ───────────────────────────');
const visited = new Set();
for (let i = 0; i < N; i++) {
  if (visited.has(i) || typeList[i] === 'rust') continue;
  const cluster = [typeList[i]];
  for (let j = i + 1; j < N; j++) {
    if (!visited.has(j) && sim[i * N + j] > 0.30) {
      cluster.push(typeList[j]);
      visited.add(j);
    }
  }
  if (cluster.length > 1) {
    visited.add(i);
    console.log(`  [${cluster.join('  ')}]`);
  }
}

// ── 類似度行列の統計 ──────────────────────────────────────
console.log('\n── 類似度行列 統計 ──────────────────────────────────────');
let sum = 0, cnt = 0, maxS = 0, minS = 1;
for (let i = 0; i < N; i++) for (let j = i+1; j < N; j++) {
  const s = sim[i * N + j]; sum += s; cnt++;
  if (s > maxS) maxS = s;
  if (s < minS) minS = s;
}
console.log(`  size:  ${N}×${N} = ${(N*N*4/1024).toFixed(0)} KB`);
console.log(`  avg:   ${(sum/cnt*100).toFixed(2)}%`);
console.log(`  max:   ${(maxS*100).toFixed(1)}%`);
console.log(`  min:   ${(minS*100).toFixed(1)}%`);
