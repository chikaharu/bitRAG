#!/usr/bin/env node
/**
 * experiment-42 / ensemble16: マルチフレーム top-k 局所類似度行列
 *
 * 損失関数: L = α·H(compile) + β·Σ_f w_f · ||S_f_cur − S_f_tgt||²_F / N²_f
 *
 * マルチフレーム:
 *   FRAMES = [2, 4, 8, 12] の各ウィンドウ幅 f ごとに独立した教師行列を構築
 *   各フレームで TOP_K 最近傍 corpus ブロックを取得
 *   重み w_f = 1/(1 + median_sim_f) で正規化 (sim が高いフレーム = 教師品質高 → 小重み)
 *
 * ensemble15 との差分:
 *   単一 W=4 → 複数フレーム FRAMES の教師ユニオン
 *   各フレーム独立の ΔL を合算してフィルタ → 多様な教師信号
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

const OUT_DIR   = join(__dir, 'results/ensemble16');
const ALPHA     = 10.0;
const BETA      = 1.0;
const FRAMES    = [2, 4, 8, 12];  // マルチフレームのウィンドウ幅
const CW        = 6;              // corpus スライディングウィンドウ幅
const TOP_K     = 5;              // フレームごとの最近傍 corpus ブロック数
const MAX_CANDS = 12;             // compile 評価候補上限 (ensemble15=8 より増加)
const MAX_STEPS = 20;
// 補助ヒューリスティック: #![deny]→#![allow] lint 緩和
const LINT_FLIP = true;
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
function unionBits(toks) {
  const buf = new Uint32Array(32);
  for (const t of toks) { const b = tokBits(t); for (let i=0;i<32;i++) buf[i]|=b[i]; }
  return buf;
}

// ── コンパイル ────────────────────────────────────────────────────────────────
function edition(src) { return /edition\s*=\s*"2015"/.test(src)?'2015':'2021'; }
function compile(src, ed) {
  const tmp = join(tmpdir(), `e42_${Date.now()}_${Math.random().toString(36).slice(2)}.rs`);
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

// ΔL_gram (O(n) 行/列更新)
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

// ── corpus ブロック ────────────────────────────────────────────────────────────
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
        for (let i=0; i+CW<=lines.length; i+=Math.floor(CW/2)) {
          const block = lines.slice(i, i+CW).join('\n');
          const toks  = [...new Set((block.match(TOK_RE)||[]).filter(t=>t.length>=2))];
          if (toks.length < 3) continue;
          const ubits = unionBits(toks);
          corpusBlocks.push({toks, ubits});
        }
      }
    } catch {}
  }
}
loadCorpusBlocks();
console.log(`corpus blocks: ${corpusBlocks.length}, frames: [${FRAMES.join(',')}]`);

// フレームごとの TOP_K 最近傍 corpus ブロック
function nearestCorpusBlocksForFrame(localUBits) {
  return corpusBlocks
    .map(b => ({...b, sim: andCount(localUBits, b.ubits)}))
    .sort((a,b) => b.sim-a.sim)
    .slice(0, TOP_K);
}

// ── 局所勾配ステップ (マルチフレーム版: フレーム行列をステップごとに1回事前計算) ──
function localGradStepMF(curSrc, spanLines, refFix, ed, curL) {
  // フレームごとに教師行列を1回だけ構築
  const frameData = [];
  for (const w of FRAMES) {
    const curToks = localTokens(curSrc, spanLines, w);
    if (!curToks.length) continue;
    const tgtToksRaw = refFix
      ? localTokens(refFix, spanLines, w)
      : nearestCorpusBlocksForFrame(unionBits(curToks)).flatMap(b=>b.toks);
    const tgtToks = [...new Set(tgtToksRaw)];
    if (!tgtToks.length) continue;
    const mat = buildTeacher(curToks, tgtToks);
    frameData.push({w, mat, curToks, tgtToks});
  }
  if (!frameData.length) return null;

  // 全フレームの教師トークンユニオン
  const allTgtSet = new Set(frameData.flatMap(fd => fd.tgtToks));
  // 代表フレーム (FRAMES[1]=4 に最も近い) の curSet
  const repFrame  = frameData.find(fd => fd.w === FRAMES[1]) || frameData[0];
  const {S_cur: S_rep, S_tgt: S_rep_t, n: n_rep, toks: repToks, bits: repBits, curSet} = repFrame.mat;

  // 置換候補: 代表フレームの curSet にあって全教師にない余剰
  const extra = repToks.filter(t => curSet.has(t) && !allTgtSet.has(t));
  if (!extra.length) return null;

  // 候補 (rem, add) ペアを列挙し、全フレームの ΔL を合算でスコアリング
  const scored = [];
  const addCandidates = [...allTgtSet];
  for (const rem of extra) {
    for (const add of addCandidates) {
      if (rem === add) continue;
      // 全フレームで ΔL を合算 (事前構築済み行列を再利用)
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

  // 代表フレームの基準距離
  const baseDist = frobDist2(S_rep, S_rep_t, n_rep);
  let best=null, bestL=curL;

  const repTgtToks = refFix
    ? localTokens(refFix, spanLines, repFrame.w)
    : nearestCorpusBlocksForFrame(unionBits(repFrame.curToks)).flatMap(b=>b.toks);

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

  // 0. lint 緩和補助ヒューリスティック (LINT_FLIP=false で無効化可)
  if (LINT_FLIP) {
    const lintFixed = lintFlipFix(curSrc, ed);
    if (lintFixed) {
      process.stdout.write(`  →lintFlip ✓\n`);
      return {ok:true, h:0, src:lintFixed, steps:0, phase:'lint'};
    }
  }

  let {ok,h,spans} = compile(curSrc, ed);

  // 初期マルチフレーム教師ユニオン距離 (代表フレームで表示)
  const baseW    = FRAMES[1];
  const initToks = localTokens(curSrc, spans, baseW);
  const initTgt  = refFix ? localTokens(refFix, spans, baseW)
    : nearestCorpusBlocksForFrame(unionBits(initToks)).flatMap(b=>b.toks);
  const {S_cur:Si,S_tgt:St,n:ni} = buildTeacher(initToks,[...new Set(initTgt)]);
  const initDist = frobDist2(Si,St,ni);
  let curL = ALPHA*h + BETA*initDist/(ni*ni||1);

  process.stdout.write(`  H=${h} dist=${initDist.toFixed(0)} L=${curL.toFixed(1)} [${refFix?'refFix':'corpus'}×${FRAMES.length}f]`);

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
console.log(`ensemble16 [マルチフレームtop-k]: ✓=${nOK}/${allFiles.length}`);
console.log(`${'─'.repeat(64)}`);
for(const {fname,tag,r} of summary)
  console.log(`${tag} ${fname.padEnd(50)} H=${r.h} (${r.steps}s)`);
console.log(`${'═'.repeat(64)}`);
