import { readFileSync, readdirSync, statSync } from 'fs';
import { join, relative } from 'path';

function normalize(src) {
  return src.replace(/\r\n/g, '\n').replace(/\r/g, '\n')
            .replace(/\u3000/g, ' ').replace(/\t/g, ' ');
}

const OPEN = 0x7B, CLOSE = 0x7D;
const N_SIZES = [4, 6, 8, 10];

function nibbleGrams(text) {
  const bytes = Buffer.from(normalize(text), 'utf8');
  const grams = new Set();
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
        grams.add(key + '_' + cnt);
      }
    }
  }
  return grams;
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

function collectRsFiles(dir) {
  const r = [];
  for (const e of readdirSync(dir)) {
    const p = join(dir, e);
    statSync(p).isDirectory() ? r.push(...collectRsFiles(p)) : p.endsWith('.rs') && r.push(p);
  }
  return r.sort();
}

// ── corpus 読み込み ───────────────────────────────────────
const DIR   = new URL('./github_corpus', import.meta.url).pathname;
const files = collectRsFiles(DIR);
const labels = files.map(f => relative(DIR, f));
const gramSets = files.map(f => nibbleGrams(readFileSync(f, 'utf-8')));

console.log(`files: ${files.length}`);

// ── inverted index: gram → BitSet (ファイルインデックス集合) ─
const inv = new Map(); // gram → Set<fileIdx>
for (let i = 0; i < files.length; i++) {
  for (const g of gramSets[i]) {
    if (!inv.has(g)) inv.set(g, new Set());
    inv.get(g).add(i);
  }
}
console.log(`total unique grams: ${inv.size.toLocaleString()}\n`);

// ── DF (document frequency) 分布 ─────────────────────────
const dfDist = new Array(files.length + 1).fill(0);
for (const [, s] of inv) dfDist[s.size]++;

console.log('── DF 分布 (何ファイルに出るか) ────────────────────────');
for (let df = 1; df <= files.length; df++) {
  if (dfDist[df] === 0) continue;
  const bar = '█'.repeat(Math.min(40, Math.round(dfDist[df] / 500)));
  console.log(`  df=${String(df).padStart(2)}: ${String(dfDist[df]).padStart(7)} grams  ${bar}`);
}

// ── 共通 gram (全ファイル or 多数ファイル) ───────────────────
console.log('\n── 全ファイル共通 gram (df=35) ─ 上位20 (count=1のみ) ──');
const universalC1 = [...inv.entries()]
  .filter(([k, s]) => s.size === files.length && k.endsWith('_1'))
  .sort((a,b) => b[0].length - a[0].length)
  .slice(0, 20);
universalC1.forEach(([k]) => process.stdout.write(decodeKey(k) + '  '));
console.log('');

// ── ファイル固有 gram (df=1) の多いファイル ───────────────
console.log('\n── ファイル固有 gram (df=1) 件数 ──────────────────────');
const uniquePerFile = new Array(files.length).fill(0);
const multiUniquePerFile = new Array(files.length).fill(0);
for (const [g, s] of inv) {
  if (s.size === 1) {
    const idx = [...s][0];
    uniquePerFile[idx]++;
    if (parseInt(g.match(/_(\d+)$/)?.[1] ?? 0) >= 2) multiUniquePerFile[idx]++;
  }
}
const ranked = labels.map((l,i) => ({
  label: l, unique: uniquePerFile[i], multiUniq: multiUniquePerFile[i], total: gramSets[i].size
})).sort((a,b) => b.unique - a.unique);

console.log('  unique/total  multi≥2  file');
for (const r of ranked.slice(0, 15)) {
  const pct = (r.unique / r.total * 100).toFixed(1);
  const bar = '▓'.repeat(Math.round(r.unique / r.total * 20)).padEnd(20);
  console.log(`  ${String(r.unique).padStart(6)}/${String(r.total).padStart(6)} (${pct.padStart(4)}%)  ${bar}  multi:${String(r.multiUniq).padStart(4)}  ${r.label}`);
}

// ── gram 串刺し: 任意のgram がどのファイルに出るか ──────────
console.log('\n── 串刺し例: "&mut" を含む gram (count=2) ─────────────');
const TARGET_BYTES = Buffer.from('&mut', 'utf8');
const targetHex = TARGET_BYTES.toString('hex'); // "266d7574"
const candidates = [...inv.entries()].filter(([k]) => {
  const hex = k.replace(/_\d+$/, '');
  return hex.includes(targetHex) && k.endsWith('_2');
});
if (candidates.length === 0) {
  console.log('  (候補なし — nibble 境界でずれている可能性あり)');
  // nibble レベルで部分マッチを試みる
  const nibHex = TARGET_BYTES.reduce((s,b)=>s+(b>>4).toString(16)+(b&0xF).toString(16),'');
  console.log(`  nibble: ${nibHex}`);
  const nibCands = [...inv.entries()].filter(([k]) => {
    const hex = k.replace(/_\d+$/, '');
    return hex.includes(nibHex.slice(0,8)) && k.endsWith('_2');
  }).slice(0, 5);
  nibCands.forEach(([k, s]) =>
    console.log(`  ${decodeKey(k).padEnd(20)}  → [${[...s].map(i=>labels[i]).join(', ')}]`)
  );
} else {
  candidates.slice(0, 10).forEach(([k, s]) =>
    console.log(`  ${decodeKey(k).padEnd(20)}  → ${s.size}files: [${[...s].map(i=>labels[i]).join(', ')}]`)
  );
}

// ── ファイル間 Jaccard 類似度 (nibble gram) ─────────────────
console.log('\n── Jaccard 類似度 行列 (上位ペア) ─────────────────────');
const top = [];
for (let i = 0; i < files.length; i++) {
  for (let j = i+1; j < files.length; j++) {
    let inter = 0;
    for (const g of gramSets[i]) if (gramSets[j].has(g)) inter++;
    const union = gramSets[i].size + gramSets[j].size - inter;
    top.push({ i, j, jac: inter / union });
  }
}
top.sort((a,b) => b.jac - a.jac);
top.slice(0, 10).forEach(({i,j,jac}) =>
  console.log(`  ${(jac*100).toFixed(1).padStart(5)}%  ${labels[i]}  ↔  ${labels[j]}`)
);
console.log('\n  最も非類似:');
top.slice(-5).forEach(({i,j,jac}) =>
  console.log(`  ${(jac*100).toFixed(1).padStart(5)}%  ${labels[i]}  ↔  ${labels[j]}`)
);
