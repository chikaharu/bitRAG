// experiment-38: LOO vocab の全 TYPE を rustc 構文チェック
// vocab 構築は experiment-37.3 と同じ; 各 TYPE に VALID/SYN_OK/SYN_ERR を付与

import { readFileSync, readdirSync } from 'fs';
import { join } from 'path';
import { rustTypeCheck } from './rustcheck.mjs';

// ── 語彙構築 (experiment-37.3 と同一) ──────────────────────────
const DIR = './github_corpus';
function collectRs(dir) {
  const out = [];
  for (const e of readdirSync(dir, {withFileTypes:true})) {
    const p = join(dir, e.name);
    if (e.isDirectory()) out.push(...collectRs(p));
    else if (e.name.endsWith('.rs')) out.push(p);
  }
  return out.sort();
}
const files = collectRs(DIR);
const texts = files.map(f => {
  let s = readFileSync(f,'utf-8');
  return s.replace(/\r\n/g,'\n').replace(/\t/g,' ').replace(/\u3000/g,' ');
});

function nibHex(str, maxBytes) {
  const bytes = [];
  for (let i = 0; i < str.length && bytes.length < maxBytes; i++) {
    const c = str.charCodeAt(i);
    if (c < 0x80) bytes.push(c);
    else if (c < 0x800) { bytes.push(0xC0|(c>>6)); bytes.push(0x80|(c&0x3F)); }
    else { bytes.push(0xE0|(c>>12)); bytes.push(0x80|((c>>6)&0x3F)); bytes.push(0x80|(c&0x3F)); }
  }
  while (bytes.length < maxBytes) bytes.push(0);
  return bytes.slice(0,maxBytes).map(b=>b.toString(16).padStart(2,'0')).join('');
}

function buildVocab(srcs) {
  const tv = new Map(), tl = [], tsb = [];
  const iT = h => { if(!tv.has(h)){ tv.set(h,tl.length); tl.push(h); } };
  for (const src of srcs) {
    let m;
    const letRe = /\blet\s+(?:mut\s+)?\w+\s*:\s*([^=\n]+?)\s*=\s*([^;{\n]+)/g;
    while((m=letRe.exec(src))!==null){
      const t=m[1].trim(); if(t.length&&!t.includes('{')) { iT(nibHex(t,6)); tsb[tv.get(nibHex(t,6))]??=t; }
    }
    const fnRe = /\bfn\s+\w+[^(]*\([^)]*\)\s*->\s*([^\n{;]+)/g;
    while((m=fnRe.exec(src))!==null){
      const t=m[1].trim(); if(t.length&&!t.includes('{')) { iT(nibHex(t,6)); tsb[tv.get(nibHex(t,6))]??=t; }
    }
  }
  while(tsb.length<tl.length) tsb.push('');
  return { tv, tl, tsb };
}

const { tsb } = buildVocab(texts);
const types = tsb.filter(Boolean);

console.log(`═══ experiment-38: TYPE vocab rustc 構文チェック ═══`);
console.log(`語彙: ${types.length} TYPE, ${files.length} .rs ファイル\n`);

// ── 各 TYPE をチェック ───────────────────────────────────────────
const results = { VALID:[], SYN_OK:[], SYN_ERR:[] };

for (const t of types) {
  process.stdout.write(`  checking: ${t.slice(0,40).padEnd(40)} ... `);
  const r = rustTypeCheck(t);
  results[r.status].push({ type:t, detail:r.detail });
  const tag = r.status === 'VALID' ? '✓ VALID  ' :
               r.status === 'SYN_OK'  ? '~ SYN_OK ' : '✗ SYN_ERR';
  console.log(`${tag}  ${r.detail.slice(0,60)}`);
}

// ── サマリ ──────────────────────────────────────────────────────
console.log(`\n${'═'.repeat(60)}`);
console.log(`VALID   (std/core 解決) : ${results.VALID.length}`);
console.log(`SYN_OK  (構文OK・外部crate): ${results.SYN_OK.length}`);
console.log(`SYN_ERR (構文エラー)     : ${results.SYN_ERR.length}`);

if (results.VALID.length) {
  console.log(`\n─ VALID ─`);
  results.VALID.forEach(({type}) => console.log(`  ${type}`));
}
if (results.SYN_ERR.length) {
  console.log(`\n─ SYN_ERR ─`);
  results.SYN_ERR.forEach(({type,detail}) => console.log(`  ${type}\n    → ${detail}`));
}
