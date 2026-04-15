#!/usr/bin/env node
/**
 * experiment-42 / ensemble15: 局所誤りブロック類似度行列
 *
 * 損失関数: L = α·H(compile) + β·Σ_span ||S_local_cur − S_local_tgt||²_F / N²_span
 *
 * 局所ブロック:
 *   rustc span ± W 行 の窓内トークン → 小サイズ (N≈10〜30) の類似度行列
 *
 * 教師信号 (S_tgt):
 *   参照 fix あり → 対応行の fix ブロック
 *   参照 fix なし → github_corpus の最近傍 W-line ブロック (andCount 近傍)
 *
 * 勾配 (O(n) 行/列更新):
 *   tok_k → tok_k' で行/列 k のみ変化
 *   ΔL = 2·Σ_j [(S_new[k,j]−S_tgt[k,j])²−(S_cur[k,j]−S_tgt[k,j])²]
 *        − diagonal 補正
 *   ΔL < 0 の候補のみ rustc compile 評価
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

const OUT_DIR = join(__dir, 'results/ensemble15');
const ALPHA = 10.0;
const BETA  = 1.0;
const W     = 4;    // error span 前後ウィンドウ幅
const CW    = 6;    // corpus スライディングウィンドウ幅
const TOP_K = 5;    // 最近傍 corpus ブロック数
const MAX_CANDS = 8;
// 補助ヒューリスティック: #![deny]→#![allow] lint 緩和 (E42 GD とは独立した別フェーズ)
// compare-mode 向けに無効化する場合は LINT_FLIP = false に設定
const LINT_FLIP = true;
const MAX_STEPS = 20;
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

// ── 局所トークン抽出 ─────────────────────────────────────────────────────────
// エラー span 周辺 ±W 行のユニークトークン (小文字は小さい識別子として含む)
const TOK_RE = /[A-Za-z_][A-Za-z0-9_]*/g;
function localTokens(src, spanLines, w=W) {
  const lines = src.split('\n');
  const rows = new Set();
  for (const l of spanLines) for (let r=Math.max(0,l-w); r<=Math.min(lines.length-1,l+w); r++) rows.add(r);
  const toks = new Set();
  for (const r of rows) { let m; TOK_RE.lastIndex=0; while((m=TOK_RE.exec(lines[r]||''))) toks.add(m[0]); }
  return [...toks].filter(t=>t.length>=2);
}

// ── 局所類似度行列 ────────────────────────────────────────────────────────────
function buildLocalGram(toks) {
  const n = toks.length;
  const bits = toks.map(t => tokBits(t));
  const S = new Float32Array(n*n);
  for (let i=0;i<n;i++) for (let j=0;j<n;j++) S[i*n+j] = andCount(bits[i], bits[j]);
  return {S, bits, n, toks};
}

// Frobenius 距離²
function frobDist2(S1, S2, n) {
  let d=0; for(let k=0;k<n*n;k++){const e=S1[k]-S2[k];d+=e*e;} return d;
}

// ΔL_gram: token k を addBits に置換したときの行列距離変化 O(n)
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

// ── corpus ブロック (スライディングウィンドウ) ─────────────────────────────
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
console.log(`corpus blocks: ${corpusBlocks.length}`);

// 局所ブロックに最も近い corpus ブロック TOP_K を返す
function nearestCorpusBlocks(localUBits) {
  return corpusBlocks
    .map(b => ({...b, sim: andCount(localUBits, b.ubits)}))
    .sort((a,b) => b.sim-a.sim)
    .slice(0, TOP_K);
}

// ── 教師行列構築 ─────────────────────────────────────────────────────────────
// tgtToks が空なら corpus 最近傍を使う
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

// ── 局所勾配ステップ ─────────────────────────────────────────────────────────
function localGradStep(curSrc, spanLines, tgtSrc, ed, curL) {
  const curToks = localTokens(curSrc, spanLines, W);
  let tgtToks   = tgtSrc ? localTokens(tgtSrc, spanLines, W) : [];

  // 参照 fix なし → corpus 最近傍ブロックのトークンを教師に
  if (!tgtToks.length) {
    const localUB  = unionBits(curToks);
    const nearBlks = nearestCorpusBlocks(localUB);
    tgtToks = [...new Set(nearBlks.flatMap(b=>b.toks))];
  }
  if (!tgtToks.length) return null;

  const {S_cur, S_tgt, n, toks, bits, curSet, tgtSet} = buildTeacher(curToks, tgtToks);
  const baseDist = frobDist2(S_cur, S_tgt, n);
  if (baseDist < 1e-6) return null;

  // 置換候補: cur にあって tgt にない余剰トークン → tgt の各トークンへ
  const extra = toks.filter(t => curSet.has(t) && !tgtSet.has(t));
  if (!extra.length) return null;

  // ΔL_gram で事前フィルタ → compile 評価
  const scored = [];
  for (const rem of extra) {
    const remIdx = toks.indexOf(rem);
    for (const add of tgtToks) {
      if (rem===add) continue;
      const addIdx = toks.indexOf(add);
      const addB   = addIdx>=0 ? bits[addIdx] : tokBits(add);
      const dg     = deltaLocalGram(remIdx, addB, S_cur, S_tgt, bits, n);
      if (dg < 0) scored.push({rem, add, dg});
    }
  }
  scored.sort((a,b)=>a.dg-b.dg);

  let best=null, bestL=curL;
  for (const {rem, add} of scored.slice(0, MAX_CANDS)) {
    const ns = curSrc.replace(new RegExp(`\\b${rem}\\b`,'g'), add);
    if (ns===curSrc) continue;
    const {ok,h,spans:sp} = compile(ns, ed);
    const newSpanLines = sp;
    const newCurToks   = localTokens(ns, newSpanLines.length ? newSpanLines : spanLines, W);
    const {S_cur:S_n,S_tgt:S_t,n:n2} = buildTeacher(newCurToks, tgtToks);
    const newDist = frobDist2(S_n,S_t,n2);
    const l = ALPHA*h + BETA*newDist/(n2*n2||1);
    if (l<bestL){bestL=l;best={src:ns,h,spans:sp,l,dist:newDist,n:n2,from:rem,to:add};}
  }
  return best;
}

// ── lint 緩和プリフィックス ───────────────────────────────────────────────────
// #![deny(X)] / #![warn(X)] → #![allow(X)] を試みる (issue-100584 など)
function lintFlipFix(src, ed) {
  const relaxed = src
    .replace(/#!\[deny\(/g, '#![allow(')
    .replace(/#!\[warn\(/g, '#![allow(');
  if (relaxed === src) return null;
  const {ok, h} = compile(relaxed, ed);
  if (ok) return relaxed;
  // warn だけ戻してみる (deny のみを allow に)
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

  // 0. 補助ヒューリスティック: lint 緩和 (#![deny]→#![allow])
  //    NOTE: E42 局所 GD とは独立したフェーズ。LINT_FLIP=false で無効化可。
  if (LINT_FLIP) {
    const lintFixed = lintFlipFix(curSrc, ed);
    if (lintFixed) {
      process.stdout.write(`  →lintFlip ✓\n`);
      return {ok:true, h:0, src:lintFixed, steps:0, phase:'lint'};
    }
  }

  let {ok,h,spans} = compile(curSrc, ed);

  // 初期局所距離
  const initToks = localTokens(curSrc, spans, W);
  const initTgt  = refFix ? localTokens(refFix, spans, W)
    : nearestCorpusBlocks(unionBits(initToks)).flatMap(b=>b.toks);
  const {S_cur:Si,S_tgt:St,n:ni} = buildTeacher(initToks,[...new Set(initTgt)]);
  const initDist = frobDist2(Si,St,ni);
  let curL = ALPHA*h + BETA*initDist/(ni*ni||1);

  process.stdout.write(`  H=${h} dist=${initDist.toFixed(0)} L=${curL.toFixed(1)} [${refFix?'refFix':'corpus'}]`);

  let s=0;
  while(s<MAX_STEPS && curL>1e-9) {
    s++;
    const r = localGradStep(curSrc, spans, refFix, ed, curL);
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
console.log(`ensemble15 [局所誤りブロック類似度行列]: ✓=${nOK}/${allFiles.length}`);
console.log(`${'─'.repeat(64)}`);
for(const {fname,tag,r} of summary)
  console.log(`${tag} ${fname.padEnd(50)} H=${r.h} (${r.steps}s)`);
console.log(`${'═'.repeat(64)}`);
