#!/usr/bin/env node
/**
 * experiment-41 / ensemble14: 理想トークン行列を教師信号とした勾配降下
 *
 * 損失関数: L = α·H(compile) + β·||G_cur − G_ideal||²_F / N²
 *
 *   G_ideal[i][j] = andCount(bits(ideal_type_i), bits(ideal_type_j))
 *     ← 参照 fix (or brokenSrc) の型空間から構成
 *
 *   置換候補 rem→add の ΔL_gram:
 *     行/列 remIdx が変わるだけなので O(n) で計算可能
 *     ΔL = Σ_j [(G_new[r,j]−G_ideal[r,j])² − (G_cur[r,j]−G_ideal[r,j])²]
 *          + (対称項)
 *
 *   ΔL_gram < 0 の候補だけ rustc で compile 評価 → 高速化
 */

import { execSync } from 'child_process';
import { readFileSync, writeFileSync, readdirSync, mkdirSync, existsSync, unlinkSync } from 'fs';
import { join, dirname } from 'path';
import { tmpdir } from 'os';
import { fileURLToPath } from 'url';

const __dir   = dirname(fileURLToPath(import.meta.url));
const E39     = join(__dir, '../experiment-39');
const DATASET = join(__dir, '../experiment-38/rust_ui_dataset');
const ALL_RESULTS = [
  'fixed','fixed_llm',
  'results/fixed_llm_gpt-oss-120b','results/fixed_llm_qwen-3-235b',
  'results/ensemble','results/ensemble2','results/sequential',
  'results/ensemble4','results/ensemble5','results/ensemble6',
  'results/ensemble7','results/ensemble8','results/ensemble9',
  'results/ensemble10',
].map(d => join(E39, d));

const OUT_DIR   = join(__dir, 'results/ensemble14');
const ALPHA     = 10.0;
const BETA      = 1.0;
const MAX_STEPS = 20;
const MAX_CANDS = 8;   // gram-filter 後に compile 評価する最大候補数
mkdirSync(OUT_DIR, { recursive: true });

// ── nibble gram ──────────────────────────────────────────────────────────────
function nibHex(s, maxB = 6) {
  const b = [];
  for (let i = 0; i < s.length && b.length < maxB; i++) {
    const c = s.charCodeAt(i);
    if (c < 0x80) b.push(c);
    else if (c < 0x800) { b.push(0xC0|(c>>6)); b.push(0x80|(c&0x3F)); }
    else { b.push(0xE0|(c>>12)); b.push(0x80|((c>>6)&0x3F)); b.push(0x80|(c&0x3F)); }
  }
  while (b.length < maxB) b.push(0);
  return b.slice(0, maxB).map(x => x.toString(16).padStart(2,'0')).join('');
}
function tokBits(tok) {
  const hex = nibHex(tok, 6);
  const buf = new Uint32Array(32);
  for (let i = 0; i+1 < hex.length; i++) {
    const g = (parseInt(hex[i],16)<<4)|parseInt(hex[i+1],16);
    const bit = ((i%4)<<8)|g;
    buf[bit>>5] |= 1<<(bit&31);
  }
  return buf;
}
function andCount(a, b) {
  let n=0;
  for (let i=0;i<32;i++) {
    let x=a[i]&b[i]; x-=(x>>>1)&0x55555555; x=(x&0x33333333)+((x>>>2)&0x33333333);
    n+=(((x+(x>>>4))&0x0f0f0f0f)*0x01010101)>>>24;
  }
  return n;
}

// ── 型抽出 ───────────────────────────────────────────────────────────────────
function extractTypes(src) {
  const nc = src.replace(/\/\/.*$/mg,'').replace(/\/\*[\s\S]*?\*\//g,'');
  const s = new Set(); let m;
  const re = /\b([A-Z][A-Za-z0-9_]{1,40})\b/g;
  while ((m=re.exec(nc))) s.add(m[1]);
  return [...s];
}

// ── グラム行列 (union 型空間で構築) ─────────────────────────────────────────
/**
 * buildGrams(curTypes, tgtTypes)
 *   union = cur ∪ tgt のインデックス空間
 *   G_cur[i][j]  : curTypes に属する型のみ bits を使う (else 0)
 *   G_tgt[i][j]  : tgtTypes に属する型のみ bits を使う (else 0)
 *   返り値: { union, bits, G_cur, G_tgt, n }
 */
function buildGrams(curTypes, tgtTypes) {
  const unionArr = [...new Set([...curTypes, ...tgtTypes])];
  const n        = unionArr.length;
  const bits     = unionArr.map(t => tokBits(t));
  const curSet   = new Set(curTypes);
  const tgtSet   = new Set(tgtTypes);

  const G_cur = new Float32Array(n * n);
  const G_tgt = new Float32Array(n * n);

  for (let i = 0; i < n; i++) {
    const bi_c = curSet.has(unionArr[i]) ? bits[i] : null;
    const bi_t = tgtSet.has(unionArr[i]) ? bits[i] : null;
    for (let j = 0; j < n; j++) {
      const bj_c = curSet.has(unionArr[j]) ? bits[j] : null;
      const bj_t = tgtSet.has(unionArr[j]) ? bits[j] : null;
      G_cur[i*n+j] = (bi_c && bj_c) ? andCount(bi_c, bj_c) : 0;
      G_tgt[i*n+j] = (bi_t && bj_t) ? andCount(bi_t, bj_t) : 0;
    }
  }
  return { union: unionArr, bits, G_cur, G_tgt, n, curSet, tgtSet };
}

/**
 * ΔL_gram: rem→add の置換による Frobenius 距離変化 (O(n))
 * remIdx: union 内での rem のインデックス
 * addBits: add の bit ベクトル
 */
function deltaGram(remIdx, addBits, G_cur, G_tgt, bits, n) {
  let delta = 0;
  for (let j = 0; j < n; j++) {
    const g_new_rj = andCount(addBits, bits[j]);  // 新 row remIdx の値
    const g_cur_rj = G_cur[remIdx*n+j];
    const g_tgt_rj = G_tgt[remIdx*n+j];
    delta += (g_new_rj - g_tgt_rj)**2 - (g_cur_rj - g_tgt_rj)**2;
    if (j !== remIdx) {
      // 対称列も変化
      delta += (g_new_rj - g_tgt_rj)**2 - (g_cur_rj - g_tgt_rj)**2;
    }
  }
  return delta;
}

// ── コンパイル / 損失 ─────────────────────────────────────────────────────────
function edition(src) { return /edition\s*=\s*"2015"/.test(src)?'2015':'2021'; }
function compile(src, ed) {
  const tmp = join(tmpdir(),`e41t_${Date.now()}_${Math.random().toString(36).slice(2)}.rs`);
  writeFileSync(tmp, src); let ok=false, h=0, spans=[];
  try { execSync(`rustc --edition ${ed} ${tmp} --error-format=json 2>&1`,{stdio:'pipe'}); ok=true; }
  catch(e) {
    const out=(e.stdout||e.stderr||'').toString();
    for (const line of out.split('\n')) {
      try { const j=JSON.parse(line); if(j.level==='error'){h++;for(const sp of(j.spans||[]))spans.push({line:sp.line_start-1});} } catch {}
    }
  } finally { try{unlinkSync(tmp);}catch{} }
  return {ok,h,spans};
}

// ── 理想トークン行列 教師ステップ ────────────────────────────────────────────
function teacherStep(curSrc, tgtSrc, ed, curH, curL) {
  const curTypes = extractTypes(curSrc);
  const tgtTypes = extractTypes(tgtSrc);
  if (!curTypes.length || !tgtTypes.length) return null;

  // グラム行列 (union 空間)
  const { union, bits, G_cur, G_tgt, n, curSet, tgtSet } = buildGrams(curTypes, tgtTypes);

  // 置換候補: curTypes にあって tgtTypes にない型 → tgt 型への置換
  const extra = curTypes.filter(t => !tgtSet.has(t));
  if (!extra.length) return null;

  // 各候補の ΔL_gram を O(n) で計算し、負のものだけ compile 評価
  const scored = [];
  for (const rem of extra) {
    const remIdx = union.indexOf(rem);
    for (const add of tgtTypes) {
      if (rem === add) continue;
      const addBits = bits[union.indexOf(add)] || tokBits(add);
      const dg = deltaGram(remIdx, addBits, G_cur, G_tgt, bits, n);
      if (dg < 0) scored.push({ rem, add, dg });
    }
  }
  // ΔL_gram 昇順 (改善量が大きい順)
  scored.sort((a,b) => a.dg - b.dg);

  let best=null, bestL=curL;
  for (const {rem, add, dg} of scored.slice(0, MAX_CANDS)) {
    const ns = curSrc.replace(new RegExp(`\\b${rem}\\b`,'g'), add);
    if (ns === curSrc) continue;
    const {ok, h, spans} = compile(ns, ed);
    // 損失: compile エラー数 + gram 距離
    const newTypes = extractTypes(ns);
    const { G_cur: G_new, G_tgt: G_new_tgt, n: n2 } = buildGrams(newTypes, tgtTypes);
    let gramDist2 = 0;
    for (let k=0; k<n2*n2; k++) { const e=G_new[k]-G_new_tgt[k]; gramDist2+=e*e; }
    const l = ALPHA*h + BETA*gramDist2/(n2*n2||1);
    if (l < bestL) { bestL=l; best={src:ns,h,spans,l,gramDist2,n:n2,from:rem,to:add,dg}; }
  }
  return best;
}

// ── gdFix ─────────────────────────────────────────────────────────────────────
function gdFix(fname, brokenSrc) {
  const ed = edition(brokenSrc);
  let curSrc = brokenSrc;
  let refFix = null;
  for (const d of ALL_RESULTS) { const p=join(d,fname); if(existsSync(p)){refFix=readFileSync(p,'utf-8');break;} }
  const tgtSrc = refFix || brokenSrc;

  let {ok, h, spans} = compile(curSrc, ed);
  const curTypes = extractTypes(curSrc);
  const tgtTypes = extractTypes(tgtSrc);
  const { G_cur, G_tgt, n } = buildGrams(curTypes, tgtTypes);
  let gramDist2 = 0;
  for (let k=0; k<n*n; k++) { const e=G_cur[k]-G_tgt[k]; gramDist2+=e*e; }
  let curL = ALPHA*h + BETA*gramDist2/(n*n||1);

  process.stdout.write(`  H=${h} gd=${(gramDist2/(n*n||1)).toFixed(1)} L=${curL.toFixed(1)}`);

  let s=0;
  while (s<MAX_STEPS && curL>1e-9) {
    s++;
    const r = teacherStep(curSrc, tgtSrc, ed, h, curL);
    if (!r) { process.stdout.write(` →stop\n`); break; }
    curSrc=r.src; curL=r.l; h=r.h; spans=r.spans;
    process.stdout.write(` [${s}]${r.from}→${r.to}(L=${r.l.toFixed(1)},Δg=${r.dg.toFixed(0)})`);
    if (h===0) break;
  }
  if (h===0) process.stdout.write(` ✓\n`);
  else if (s===MAX_STEPS) process.stdout.write(` →max\n`);
  return { ok:h===0, h, gramDist2, src:curSrc, steps:s };
}

// ── main ──────────────────────────────────────────────────────────────────────
const allFiles = readdirSync(DATASET).filter(f=>f.endsWith('.rs')).sort();
let nOK=0; const summary=[];

for (const fname of allFiles) {
  const brokenSrc = readFileSync(join(DATASET,fname),'utf-8');
  let fixedSrc = null;
  for (const d of ALL_RESULTS) { const p=join(d,fname); if(existsSync(p)){fixedSrc=readFileSync(p,'utf-8');break;} }
  const ed = edition(brokenSrc);
  const {ok} = fixedSrc ? compile(fixedSrc,ed) : {ok:false};

  if (fixedSrc && ok) { nOK++; process.stdout.write(`✓ ${fname}\n`); continue; }

  process.stdout.write(`✗ ${fname}\n`);
  const r = gdFix(fname, brokenSrc);
  if (r.ok) { nOK++; writeFileSync(join(OUT_DIR,fname),r.src); }
  summary.push({ fname, tag:r.ok?'✓':'✗', r });
}

console.log(`\n${'═'.repeat(64)}`);
console.log(`ensemble14 [理想トークン行列教師]: ✓=${nOK}/${allFiles.length}`);
console.log(`${'─'.repeat(64)}`);
for (const {fname,tag,r} of summary)
  console.log(`${tag} ${fname.padEnd(50)} H=${r.h} gd=${r.gramDist2.toFixed(0)} (${r.steps}s)`);
console.log(`${'═'.repeat(64)}`);
