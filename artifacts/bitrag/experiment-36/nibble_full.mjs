import { readFileSync, readdirSync, statSync } from 'fs';
import { join, relative } from 'path';

// ── 前処理 ──────────────────────────────────────────────
function normalize(src) {
  return src
    .replace(/\r\n/g, '\n')
    .replace(/\r/g,   '\n')
    .replace(/\u3000/g, ' ')
    .replace(/\t/g,     ' ');
}

// ── u4 nibble gram (スコープカウンタ付き) ────────────────
const OPEN   = 0x7B; // {
const CLOSE  = 0x7D; // }
const N_SIZES = [4, 6, 8, 10];

function nibbleGrams(text) {
  const bytes = Buffer.from(normalize(text), 'utf8');
  const grams = new Set();
  const stack = [new Map()];
  const nib   = [];

  for (const b of bytes) {
    if (b === OPEN) {
      nib.length = 0;
      stack.push(new Map());
    } else if (b === CLOSE) {
      nib.length = 0;
      if (stack.length > 1) stack.pop();
    }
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

// ── ファイル再帰収集 ──────────────────────────────────────
function collectRsFiles(dir) {
  const result = [];
  for (const entry of readdirSync(dir)) {
    const p = join(dir, entry);
    if (statSync(p).isDirectory()) result.push(...collectRsFiles(p));
    else if (p.endsWith('.rs'))    result.push(p);
  }
  return result.sort();
}

// ── leave-one-out 評価 ────────────────────────────────────
const CORPUS_DIR = new URL('./github_corpus', import.meta.url).pathname;
const files = collectRsFiles(CORPUS_DIR);
console.log(`files: ${files.length}\n`);

// 全ファイルの gram を事前計算
const gramSets = files.map(f => nibbleGrams(readFileSync(f, 'utf-8')));

// ヘッダ
const COL_W = 50;
console.log('error%  multi%  grams    alien    file');
console.log('─'.repeat(80));

const rows = [];

for (let i = 0; i < files.length; i++) {
  // corpus = 自分以外の全ファイル
  const known = new Set();
  for (let j = 0; j < files.length; j++) {
    if (j !== i) for (const g of gramSets[j]) known.add(g);
  }

  const qg    = gramSets[i];
  const alien = [...qg].filter(g => !known.has(g));
  const multi = alien.filter(g => parseInt(g.match(/_(\d+)$/)?.[1] ?? 0) >= 2);
  const er    = (alien.length / qg.size * 100).toFixed(1);
  const mr    = (multi.length / qg.size * 100).toFixed(1);
  const label = relative(CORPUS_DIR, files[i]);

  rows.push({ er: parseFloat(er), mr: parseFloat(mr), qg: qg.size, alien: alien.length, multi: multi.length, label });
  console.log(
    `${er.padStart(6)}%  ${mr.padStart(5)}%  ${String(qg.size).padStart(6)}   ${String(alien.length).padStart(6)}   ${label}`
  );
}

// ── サマリ ────────────────────────────────────────────────
const ers  = rows.map(r => r.er);
const avg  = (ers.reduce((a,b) => a+b,0) / ers.length).toFixed(1);
const minR = rows.reduce((a,b) => a.er < b.er ? a : b);
const maxR = rows.reduce((a,b) => a.er > b.er ? a : b);

console.log('─'.repeat(80));
console.log(`avg error: ${avg}%   min: ${minR.er}% (${minR.label})   max: ${maxR.er}% (${maxR.label})`);
console.log(`\n★ multi≥2 alien が多いファイル (重複パターン):`);
rows.sort((a,b) => b.mr - a.mr).slice(0,5).forEach(r =>
  console.log(`  ${r.mr.toFixed(1).padStart(5)}% multi  ${r.er.toFixed(1).padStart(5)}% error  ${r.label}`)
);
