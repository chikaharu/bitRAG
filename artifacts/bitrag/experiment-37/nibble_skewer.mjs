import { readFileSync, readdirSync, statSync } from 'fs';
import { join, relative } from 'path';

// ── 前処理 ────────────────────────────────────────────────
function normalize(src) {
  return src.replace(/\r\n/g, '\n').replace(/\r/g, '\n')
            .replace(/\u3000/g, ' ').replace(/\t/g, ' ');
}

const OPEN = 0x7B, CLOSE = 0x7D;
const N_SIZES = [4, 6, 8, 10];

// ── 語彙 (gram → int) ────────────────────────────────────
const gramToId = new Map();   // string → uint
const idToGram = [];          // uint → string

function internGram(g) {
  let id = gramToId.get(g);
  if (id === undefined) { id = idToGram.length; gramToId.set(g, id); idToGram.push(g); }
  return id;
}

// ── nibble gram → Uint32Array ─────────────────────────────
function nibbleGramIds(text) {
  const bytes = Buffer.from(normalize(text), 'utf8');
  const ids   = new Set();
  const stack = [new Map()];
  const nib   = [];

  for (const b of bytes) {
    if      (b === OPEN)  { nib.length = 0; stack.push(new Map()); }
    else if (b === CLOSE) { nib.length = 0; if (stack.length > 1) stack.pop(); }
    nib.push((b >> 4) & 0xF, b & 0xF);

    const cur = stack[stack.length - 1];
    for (const n of N_SIZES) {
      if (nib.length >= n) {
        const key = nib.slice(nib.length - n).map(v => v.toString(16)).join('');
        const cnt = (cur.get(key) || 0) + 1;
        cur.set(key, cnt);
        ids.add(internGram(key + '_' + cnt));
      }
    }
  }
  return new Uint32Array([...ids].sort((a, b) => a - b));
}

// ── ファイル収集 ──────────────────────────────────────────
function collectRsFiles(dir) {
  const r = [];
  for (const e of readdirSync(dir)) {
    const p = join(dir, e);
    statSync(p).isDirectory() ? r.push(...collectRsFiles(p)) : p.endsWith('.rs') && r.push(p);
  }
  return r.sort();
}

// ── corpus 読み込み & ID 配列化 ──────────────────────────
const DIR    = new URL('./github_corpus', import.meta.url).pathname;
const files  = collectRsFiles(DIR);
const labels = files.map(f => relative(DIR, f));
console.log(`files: ${files.length}`);

const fileIds = files.map(f => nibbleGramIds(readFileSync(f, 'utf-8')));
const V = idToGram.length;  // 語彙サイズ
console.log(`vocab size: ${V.toLocaleString()}  (gram strings → uint IDs)`);

// ── inverted index: gramId → BigInt bitmask ──────────────
// bit i = ファイル i がこの gram を持つ
const inv = new BigInt64Array(V);  // 35 files < 63 bits → BigInt64 で収まる

for (let fi = 0; fi < files.length; fi++) {
  const bit = 1n << BigInt(fi);
  for (const id of fileIds[fi]) inv[id] |= bit;
}

console.log(`inverted index: ${V.toLocaleString()} × 1 BigInt64\n`);

// ── DF (popcount) 分布 ────────────────────────────────────
function popcount(mask) {
  let n = 0n, m = mask;
  while (m) { n += m & 1n; m >>= 1n; }
  return Number(n);
}

const dfDist = new Int32Array(files.length + 1);
for (let id = 0; id < V; id++) dfDist[popcount(inv[id])]++;

console.log('── DF 分布 ─────────────────────────────────────────────');
for (let df = 1; df <= files.length; df++) {
  if (dfDist[df] === 0) continue;
  const bar = '█'.repeat(Math.min(40, Math.round(dfDist[df] / 500)));
  console.log(`  df=${String(df).padStart(2)}: ${String(dfDist[df]).padStart(7)}  ${bar}`);
}

// ── gram 串刺し (ID で完結) ───────────────────────────────
function skewer(gramStr) {
  const id = gramToId.get(gramStr);
  if (id === undefined) return { mask: 0n, files: [] };
  const mask  = inv[id];
  const flist = [];
  for (let fi = 0; fi < files.length; fi++)
    if (mask & (1n << BigInt(fi))) flist.push(labels[fi]);
  return { id, mask, files: flist };
}

function decodeKey(key) {
  const hex = key.replace(/_\d+$/, ''), cnt = key.match(/_(\d+)$/)?.[1] ?? '?';
  let s = '';
  for (let i = 0; i < hex.length; i += 2) {
    const b = parseInt(hex.slice(i, i+2), 16);
    s += (b >= 0x20 && b < 0x7F) ? String.fromCharCode(b) : '.';
  }
  return `"${s}"×${cnt}`;
}

// &mut ×2 串刺し
console.log('── 串刺し: "&mut" 関連 (count=2) ──────────────────────');
const mutHex = Buffer.from('&mut', 'utf8').toString('hex');
const N2_gram_ids = [...gramToId.entries()]
  .filter(([k]) => k.replace(/_\d+$/,'').includes(mutHex) && k.endsWith('_2'))
  .map(([k, id]) => ({ key: k, id }));

for (const { key, id } of N2_gram_ids.slice(0, 8)) {
  const { files: fs, mask } = skewer(key);
  console.log(`  id=${String(id).padStart(6)}  ${decodeKey(key).padEnd(16)}  df=${fs.length.toString().padStart(2)}  mask=0b${mask.toString(2).padStart(files.length,'0')}`);
}

// ── ファイル間 Jaccard (int 演算) ────────────────────────
console.log('\n── Jaccard 類似度 (int 配列で交差カウント) ─────────────');

function jaccardIds(a, b) {
  let inter = 0, ai = 0, bi = 0;
  while (ai < a.length && bi < b.length) {
    if      (a[ai] === b[bi]) { inter++; ai++; bi++; }
    else if (a[ai]  < b[bi]) ai++;
    else                     bi++;
  }
  return inter / (a.length + b.length - inter);
}

const pairs = [];
for (let i = 0; i < files.length; i++)
  for (let j = i+1; j < files.length; j++)
    pairs.push({ i, j, jac: jaccardIds(fileIds[i], fileIds[j]) });
pairs.sort((a,b) => b.jac - a.jac);

console.log('  Top 10 最類似ペア:');
pairs.slice(0, 10).forEach(({i,j,jac}) =>
  console.log(`  ${(jac*100).toFixed(1).padStart(5)}%  ${labels[i]}  ↔  ${labels[j]}`)
);

// ── DF=35 全共通 gram の ID ───────────────────────────────
const allMask = (1n << BigInt(files.length)) - 1n;
console.log('\n── 全共通 gram (df=35) → ID 一覧 ──────────────────────');
const universalIds = [];
for (let id = 0; id < V; id++)
  if (inv[id] === allMask && idToGram[id].endsWith('_1')) universalIds.push(id);
console.log(`  count: ${universalIds.length}`);
console.log(`  IDs:   [${universalIds.slice(0,20).join(', ')}]`);
console.log(`  grams: ${universalIds.slice(0,10).map(id=>decodeKey(idToGram[id])).join('  ')}`);

// ── メモリ使用量 ─────────────────────────────────────────
const invBytes  = inv.byteLength;
const idBytes   = V * 8;  // 平均8バイト/gram文字列 (概算)
console.log(`\n── メモリ概算 ──────────────────────────────────────────`);
console.log(`  BigInt64Array (inv): ${(invBytes/1024).toFixed(0)} KB`);
console.log(`  vocab strings:       ~${(idBytes/1024).toFixed(0)} KB (概算)`);
console.log(`  Uint32Array×35:      ${(fileIds.reduce((s,a)=>s+a.byteLength,0)/1024).toFixed(0)} KB`);
