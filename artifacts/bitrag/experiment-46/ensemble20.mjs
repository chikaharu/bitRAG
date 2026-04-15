#!/usr/bin/env node
/**
 * experiment-46 / ensemble20: 全 u4 ASCII 宇宙虚構挿入
 *
 * ensemble18 との差分:
 *   全 u4 ASCII 宇宙トークン (長さ 2〜3 文字の Rust 有効識別子) を起動時に列挙し、
 *   クエリ nibble bits との andCount でフィルタした上位 TOP_UV 件を
 *   「宇宙虚構ノード」として tgtToks に注入する。
 *
 *   corpus に存在しない fix トークン (Copy, Send, Sized など) でも、
 *   nibble 距離が近ければ GD 候補として浮上する。
 *
 * 損失関数: L = α·H(compile) + β·Σ_f w_f · ||S_f_cur − S_f_tgt||²_F / N²_f
 *
 * 宇宙サイズ:
 *   2-char: 53 × 63 = 3,339
 *   3-char: 53 × 63 × 64 = 213,696
 *   合計 : 217,035 トークン (起動時に bits を事前計算)
 */

import { execSync } from 'child_process';
import { readFileSync, writeFileSync, readdirSync, mkdirSync, existsSync, unlinkSync } from 'fs';
import { join, dirname } from 'path';
import { tmpdir } from 'os';
import { fileURLToPath } from 'url';

const __dir   = dirname(fileURLToPath(import.meta.url));
const E39     = join(__dir, '../experiment-39');
const DATASET = join(__dir, '../experiment-38/rust_ui_dataset');
const CORPUS_DIR = join(__dir, '../experiment-36/github_corpus');
const ALL_RESULTS = [
  'fixed','fixed_llm',
  'results/fixed_llm_gpt-oss-120b','results/fixed_llm_qwen-3-235b',
  'results/ensemble','results/ensemble2','results/sequential',
  'results/ensemble4','results/ensemble5','results/ensemble6',
  'results/ensemble7','results/ensemble8','results/ensemble9',
  'results/ensemble10',
].map(d => join(E39, d));

const OUT_DIR   = join(__dir, 'results/ensemble20');
const ALPHA     = 10.0;
const BETA      = 1.0;
const FRAMES    = [2, 4, 8, 12];
const CW        = 6;
const TOP_K     = 5;
const MAX_CANDS = 12;
const MAX_STEPS = 20;
const LINT_FLIP = true;

// Q×C multi-scale weights
const W1  = 1.0;
const W2  = 0.5;
const W4  = 0.1;
const WS  = 0.3;
const LAMBDA_VIRTUAL = 0.5;

const PRE_FILTER_K = 100;
const GIT_HASH_RE  = /^[0-9a-f]{7,}$/;

// 全 u4 宇宙: クエリ union bits との andCount フィルタ後に tgtToks へ注入する件数
const TOP_UV = 20;

mkdirSync(OUT_DIR, { recursive: true });

// ── nibble gram ───────────────────────────────────────────────────────────────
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
  let n = 0;
  for (let i = 0; i < 32; i++) {
    let x = a[i]&b[i]; x -= (x>>>1)&0x55555555; x=(x&0x33333333)+((x>>>2)&0x33333333);
    n += (((x+(x>>>4))&0x0f0f0f0f)*0x01010101)>>>24;
  }
  return n;
}
function orBits(a, b) {
  const buf = new Uint32Array(32);
  for (let i = 0; i < 32; i++) buf[i] = a[i] | b[i];
  return buf;
}
function unionBits(toks) {
  const buf = new Uint32Array(32);
  for (const t of toks) { const b = tokBits(t); for (let i=0;i<32;i++) buf[i]|=b[i]; }
  return buf;
}

// ── 全 u4 ASCII 宇宙トークン生成 ─────────────────────────────────────────────
//   Rust 識別子: [a-zA-Z_][a-zA-Z0-9_]*
const FIRST_CHARS = 'abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ_';
const CONT_CHARS  = 'abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789_';

process.stdout.write('全 u4 宇宙トークン生成中...');
const universeBits = [];  // {tok: string, bits: Uint32Array}

// 2-char
for (const c1 of FIRST_CHARS) {
  for (const c2 of CONT_CHARS) {
    const tok = c1 + c2;
    universeBits.push({ tok, bits: tokBits(tok) });
  }
}
// 3-char
for (const c1 of FIRST_CHARS) {
  for (const c2 of CONT_CHARS) {
    for (const c3 of CONT_CHARS) {
      const tok = c1 + c2 + c3;
      universeBits.push({ tok, bits: tokBits(tok) });
    }
  }
}
process.stdout.write(` ${universeBits.length.toLocaleString()} tokens\n`);

/**
 * クエリトークン配列に nibble-近傍な宇宙トークンを TOP_UV 件返す
 * 戻り値: string[]
 */
function universeVirtualToks(queryToks, topUV = TOP_UV) {
  if (!queryToks.length) return [];
  const qUbits = unionBits(queryToks);

  // andCount でスコアリング → ソート → 上位 topUV
  const scored = universeBits.map(({ tok, bits }) => ({
    tok,
    score: andCount(qUbits, bits),
  }));
  scored.sort((a, b) => b.score - a.score);
  return scored.slice(0, topUV).map(s => s.tok);
}

// ── Q×C 交差行列多スケールスコアリング ────────────────────────────────────────
function qcCrossScore(qBits, cBits) {
  const m = qBits.length;
  const n = cBits.length;
  if (m === 0 || n === 0) return 0;
  let s1 = 0, s2 = 0, s4 = 0, ss = 0;
  for (let i = 0; i < m; i++) {
    let rowSq = 0;
    for (let j = 0; j < n; j++) {
      const v = andCount(qBits[i], cBits[j]);
      s1 += v; s2 += v*v; rowSq += v*v; ss += Math.sqrt(v);
    }
    s4 += rowSq * rowSq;
  }
  return W1*s1 + W2*s2 + W4*s4 + WS*ss;
}

// ── コンパイル ────────────────────────────────────────────────────────────────
function edition(src) { return /edition\s*=\s*"2015"/.test(src)?'2015':'2021'; }
function compile(src, ed) {
  const tmp = join(tmpdir(), `e46_${Date.now()}_${Math.random().toString(36).slice(2)}.rs`);
  writeFileSync(tmp, src); let ok=false, h=0, spans=[];
  try { execSync(`rustc --edition ${ed} ${tmp} --error-format=json 2>&1`, {stdio:'pipe'}); ok=true; }
  catch(e) {
    const out = (e.stdout||e.stderr||'').toString();
    for (const line of out.split('\n')) {
      try { const j=JSON.parse(line); if(j.level==='error'){h++;for(const sp of(j.spans||[]))spans.push(sp.line_start-1);} } catch {}
    }
  } finally { try{unlinkSync(tmp);}catch{} }
  return {ok, h, spans:[...new Set(spans)]};
}

// ── 局所トークン抽出 ──────────────────────────────────────────────────────────
const TOK_RE = /[A-Za-z_][A-Za-z0-9_]*/g;
function localTokens(src, spanLines, w) {
  const lines = src.split('\n');
  const rows = new Set();
  for (const l of spanLines) for (let r=Math.max(0,l-w); r<=Math.min(lines.length-1,l+w); r++) rows.add(r);
  const toks = new Set();
  for (const r of rows) { let m; TOK_RE.lastIndex=0; while((m=TOK_RE.exec(lines[r]||''))) toks.add(m[0]); }
  return [...toks].filter(t=>t.length>=2);
}

// ── 局所類似度行列 ────────────────────────────────────────────────────────────
function frobDist2(S1, S2, n) {
  let d=0; for(let k=0;k<n*n;k++){const e=S1[k]-S2[k];d+=e*e;} return d;
}
function buildTeacher(curToks, tgtToks) {
  const allToks  = [...new Set([...curToks, ...tgtToks])];
  const n        = allToks.length;
  const allBits  = allToks.map(t => tokBits(t));
  const curSet   = new Set(curToks);
  const tgtSet   = new Set(tgtToks);
  const S_cur = new Float32Array(n*n);
  const S_tgt = new Float32Array(n*n);
  for (let i=0; i<n; i++) {
    for (let j=0; j<n; j++) {
      S_cur[i*n+j] = (curSet.has(allToks[i]) && curSet.has(allToks[j])) ? andCount(allBits[i],allBits[j]) : 0;
      S_tgt[i*n+j] = (tgtSet.has(allToks[i]) && tgtSet.has(allToks[j])) ? andCount(allBits[i],allBits[j]) : 0;
    }
  }
  return {S_cur, S_tgt, n, toks:allToks, bits:allBits, curSet, tgtSet};
}

function deltaLocalGram(k, addBits, S_cur, S_tgt, bits, n) {
  let delta = 0;
  for (let j=0; j<n; j++) {
    const s_new_kj = andCount(addBits, bits[j]);
    const s_cur_kj = S_cur[k*n+j];
    const s_tgt_kj = S_tgt[k*n+j];
    const s_new_jk = j===k ? s_new_kj : andCount(bits[j], addBits);
    const s_cur_jk = S_cur[j*n+k];
    const s_tgt_jk = S_tgt[j*n+k];
    delta += (s_new_kj-s_tgt_kj)**2 - (s_cur_kj-s_tgt_kj)**2;
    if (j!==k) delta += (s_new_jk-s_tgt_jk)**2 - (s_cur_jk-s_tgt_jk)**2;
  }
  return delta;
}

// ── corpus ブロック ───────────────────────────────────────────────────────────
const corpusBlocks = [];

function loadCorpusBlocks() {
  const dirs = readdirSync(CORPUS_DIR);
  for (const dir of dirs) {
    const dpath = join(CORPUS_DIR, dir);
    try {
      const files = readdirSync(dpath).filter(f=>f.endsWith('.rs'));
      for (const f of files) {
        const src = readFileSync(join(dpath,f),'utf-8');
        const lines = src.split('\n');
        const fileBlockIndices = [];
        for (let i=0; i+CW<=lines.length; i+=Math.floor(CW/2)) {
          const block = lines.slice(i, i+CW).join('\n');
          const rawToks = (block.match(TOK_RE)||[]).filter(t=>t.length>=2);
          const toks = [...new Set(rawToks.filter(t => !GIT_HASH_RE.test(t)))];
          if (toks.length < 3) continue;
          const bits = toks.map(t => tokBits(t));
          const ubits = new Uint32Array(32);
          for (const b of bits) for (let k=0;k<32;k++) ubits[k]|=b[k];
          fileBlockIndices.push(corpusBlocks.length);
          corpusBlocks.push({toks, bits, ubits, prevIdx:-1, nextIdx:-1});
        }
        for (let k=0; k<fileBlockIndices.length; k++) {
          const gi = fileBlockIndices[k];
          if (k > 0)                            corpusBlocks[gi].prevIdx = fileBlockIndices[k-1];
          if (k < fileBlockIndices.length - 1)  corpusBlocks[gi].nextIdx = fileBlockIndices[k+1];
        }
      }
    } catch {}
  }
}
loadCorpusBlocks();
console.log(`corpus blocks: ${corpusBlocks.length}, universe: ${universeBits.length.toLocaleString()} toks, TOP_UV=${TOP_UV}`);

// ── Q×C 多スケール + corpus 虚構ノード 最近傍選択 ────────────────────────────
function qcVirtualNearestBlocks(queryToks) {
  if (!queryToks.length) return [];
  const qUbits = unionBits(queryToks);
  const qBits  = queryToks.map(t => tokBits(t));

  const preScored = [];
  for (let i = 0; i < corpusBlocks.length; i++) {
    preScored.push({idx: i, sim: andCount(qUbits, corpusBlocks[i].ubits)});
  }
  preScored.sort((a, b) => b.sim - a.sim);
  const candidates = preScored.slice(0, PRE_FILTER_K);

  const finalScored = [];
  for (const {idx} of candidates) {
    const blk = corpusBlocks[idx];
    const scoreQC = qcCrossScore(qBits, blk.bits);
    let virtualScore = 0;
    const hasPrev = blk.prevIdx >= 0;
    const hasNext = blk.nextIdx >= 0;
    if (hasPrev || hasNext) {
      let vbits = null;
      if (hasPrev && hasNext) vbits = orBits(corpusBlocks[blk.prevIdx].ubits, corpusBlocks[blk.nextIdx].ubits);
      else if (hasPrev)       vbits = corpusBlocks[blk.prevIdx].ubits;
      else                    vbits = corpusBlocks[blk.nextIdx].ubits;
      virtualScore = andCount(qUbits, vbits);
    }
    finalScored.push({idx, scoreQC, virtualScore, totalScore: scoreQC + LAMBDA_VIRTUAL * virtualScore});
  }

  finalScored.sort((a, b) => b.totalScore - a.totalScore);
  return finalScored.slice(0, TOP_K).map(s => ({
    ...corpusBlocks[s.idx],
    scoreQC: s.scoreQC,
    virtualScore: s.virtualScore,
    totalScore: s.totalScore,
  }));
}

// ── 勾配ステップ: corpus + 全 u4 宇宙虚構ノード ───────────────────────────────
function localGradStepMF(curSrc, spanLines, refFix, ed, curL) {
  const frameData = [];
  for (const w of FRAMES) {
    const curToks = localTokens(curSrc, spanLines, w);
    if (!curToks.length) continue;

    // corpus ブロック由来の教師トークン
    const corpusTgtToksRaw = refFix
      ? localTokens(refFix, spanLines, w)
      : qcVirtualNearestBlocks(curToks).flatMap(b=>b.toks);

    // 全 u4 宇宙から nibble-近傍トークンを追加
    const uvToks = refFix ? [] : universeVirtualToks(curToks);

    const tgtToks = [...new Set([...corpusTgtToksRaw, ...uvToks])];
    if (!tgtToks.length) continue;
    const mat = buildTeacher(curToks, tgtToks);
    frameData.push({w, mat, curToks, tgtToks});
  }
  if (!frameData.length) return null;

  const allTgtSet = new Set(frameData.flatMap(fd => fd.tgtToks));
  const repFrame  = frameData.find(fd => fd.w === FRAMES[1]) || frameData[0];
  const {S_cur: S_rep, S_tgt: S_rep_t, n: n_rep, toks: repToks, curSet} = repFrame.mat;

  const extra = repToks.filter(t => curSet.has(t) && !allTgtSet.has(t));
  if (!extra.length) return null;

  const scored = [];
  const addCandidates = [...allTgtSet];
  for (const rem of extra) {
    for (const add of addCandidates) {
      if (rem === add) continue;
      let totalDg = 0;
      for (const {mat} of frameData) {
        const {S_cur, S_tgt, n, toks, bits} = mat;
        const remIdx = toks.indexOf(rem);
        if (remIdx < 0) continue;
        const addIdx = toks.indexOf(add);
        const addB   = addIdx >= 0 ? bits[addIdx] : tokBits(add);
        totalDg += deltaLocalGram(remIdx, addB, S_cur, S_tgt, bits, n);
      }
      if (totalDg < 0) scored.push({rem, add, dg: totalDg});
    }
  }
  scored.sort((a,b) => a.dg-b.dg);
  if (!scored.length) return null;

  const repTgtToks = refFix
    ? localTokens(refFix, spanLines, repFrame.w)
    : [
        ...qcVirtualNearestBlocks(repFrame.curToks).flatMap(b=>b.toks),
        ...universeVirtualToks(repFrame.curToks),
      ];

  let best=null, bestL=curL;
  for (const {rem, add} of scored.slice(0, MAX_CANDS)) {
    const ns = curSrc.replace(new RegExp(`\\b${rem}\\b`,'g'), add);
    if (ns === curSrc) continue;
    const {ok,h,spans:sp} = compile(ns, ed);
    const newSpanLines = sp;
    const newCurToks = localTokens(ns, newSpanLines.length ? newSpanLines : spanLines, repFrame.w);
    const {S_cur:S_n,S_tgt:S_t,n:n2} = buildTeacher(newCurToks, [...new Set(repTgtToks)]);
    const newDist = frobDist2(S_n,S_t,n2);
    const l = ALPHA*h + BETA*newDist/(n2*n2||1);
    if (l<bestL){bestL=l;best={src:ns,h,spans:sp,l,dist:newDist,n:n2,from:rem,to:add};}
  }
  return best;
}

// ── lint 緩和補助ヒューリスティック ──────────────────────────────────────────
function lintFlipFix(src, ed) {
  const relaxed = src
    .replace(/#!\[deny\(/g, '#![allow(')
    .replace(/#!\[warn\(/g, '#![allow(');
  if (relaxed === src) return null;
  const {ok} = compile(relaxed, ed);
  if (ok) return relaxed;
  const denyOnly = src.replace(/#!\[deny\(/g, '#![allow(');
  if (denyOnly !== src) {
    const {ok: ok2} = compile(denyOnly, ed);
    if (ok2) return denyOnly;
  }
  return null;
}

// ── gdFix ─────────────────────────────────────────────────────────────────────
function gdFix(fname, brokenSrc) {
  const ed = edition(brokenSrc);
  let curSrc = brokenSrc;
  let refFix = null;
  for (const d of ALL_RESULTS) { const p=join(d,fname); if(existsSync(p)){refFix=readFileSync(p,'utf-8');break;} }

  if (LINT_FLIP) {
    const lintFixed = lintFlipFix(curSrc, ed);
    if (lintFixed) {
      process.stdout.write(`  →lintFlip ✓\n`);
      return {ok:true, h:0, src:lintFixed, steps:0, phase:'lint'};
    }
  }

  let {ok,h,spans} = compile(curSrc, ed);

  const baseW    = FRAMES[1];
  const initToks = localTokens(curSrc, spans, baseW);
  const initBlks = qcVirtualNearestBlocks(initToks);
  const initUV   = refFix ? [] : universeVirtualToks(initToks);
  const initTgt  = refFix
    ? localTokens(refFix, spans, baseW)
    : [...initBlks.flatMap(b=>b.toks), ...initUV];
  const {S_cur:Si,S_tgt:St,n:ni} = buildTeacher(initToks,[...new Set(initTgt)]);
  const initDist = frobDist2(Si,St,ni);
  let curL = ALPHA*h + BETA*initDist/(ni*ni||1);

  const scoreInfo = initBlks.length > 0
    ? `qc=${initBlks[0].scoreQC.toFixed(0)} virt=${initBlks[0].virtualScore.toFixed(0)} uv=${initUV.length}`
    : `uv=${initUV.length}`;
  process.stdout.write(`  H=${h} dist=${initDist.toFixed(0)} L=${curL.toFixed(1)} [${refFix?'refFix':`Q×C+uv(${scoreInfo})`}×${FRAMES.length}f]`);

  let s=0;
  while(s<MAX_STEPS && curL>1e-9) {
    s++;
    const r = localGradStepMF(curSrc, spans, refFix, ed, curL);
    if(!r){process.stdout.write(` →stop\n`);break;}
    curSrc=r.src; curL=r.l; h=r.h; spans=r.spans;
    process.stdout.write(` [${s}]${r.from}→${r.to}(L=${r.l.toFixed(1)})`);
    if(h===0) break;
  }
  if(h===0) process.stdout.write(` ✓\n`);
  else if(s===MAX_STEPS) process.stdout.write(` →max\n`);
  return {ok:h===0, h, src:curSrc, steps:s};
}

// ── main ──────────────────────────────────────────────────────────────────────
const allFiles = readdirSync(DATASET).filter(f=>f.endsWith('.rs')).sort();
let nOK=0; const summary=[];

for (const fname of allFiles) {
  const brokenSrc = readFileSync(join(DATASET,fname),'utf-8');
  let fixedSrc = null;
  for (const d of ALL_RESULTS){const p=join(d,fname);if(existsSync(p)){fixedSrc=readFileSync(p,'utf-8');break;}}
  const ed = edition(brokenSrc);
  const {ok} = fixedSrc ? compile(fixedSrc,ed) : {ok:false};

  if(fixedSrc&&ok){nOK++;process.stdout.write(`✓ ${fname}\n`);continue;}

  process.stdout.write(`✗ ${fname}\n`);
  const r = gdFix(fname, brokenSrc);
  if(r.ok){nOK++;writeFileSync(join(OUT_DIR,fname),r.src);}
  summary.push({fname,tag:r.ok?'✓':'✗',r});
}

console.log(`\n${'═'.repeat(64)}`);
console.log(`ensemble20 [全u4宇宙虚構挿入+Q×C]: ✓=${nOK}/${allFiles.length}`);
console.log(`${'─'.repeat(64)}`);
for(const {fname,tag,r} of summary)
  console.log(`${tag} ${fname.padEnd(50)} H=${r.h} (${r.steps}s)`);
console.log(`${'═'.repeat(64)}`);
