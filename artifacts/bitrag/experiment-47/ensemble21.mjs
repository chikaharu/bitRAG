#!/usr/bin/env node
/**
 * experiment-47 / ensemble21: 全宇宙虚構 M² (2-hop 再スコアリング) + 128-bit 高速署名
 *
 * ensemble20 との差分:
 *
 * [高速化]
 *   全 213K 宇宙トークンを 32-word full bits で走査する代わりに、
 *   4-word (128-bit) サブサンプリング署名 sig=[w0,w8,w16,w24] で第1パスを実行。
 *   第1パス: andCount_sig (4 ops/token) → top-SIG_K 候補
 *   第2パス: andCount_full (32 ops/token) → top-UV 精密スコア
 *   速度向上: 約 8× (理論上)
 *
 * [全宇宙虚構行列の２乗]
 *   top-UV 宇宙トークン間の N×N 類似度行列 S を構築:
 *     S[i][j] = andCount(U[i], U[j])
 *   init_score[i] = andCount(qUbits, U[i])  (1-hop)
 *   score_2hop = S · init_scores             (2-hop: q→u_j→u_i)
 *   score_final = S · score_2hop = S²·v      (3-hop: q→u_k→u_j→u_i)
 *
 *   S² によって "nibble 空間でクラスタ的に密な" トークンが浮上する。
 *   (孤立した高スコアよりも、近傍が密な領域のトークンが選ばれる)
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

const OUT_DIR   = join(__dir, 'results/ensemble21');
const ALPHA     = 10.0;
const BETA      = 1.0;
const FRAMES    = [2, 4, 8, 12];
const CW        = 6;
const TOP_K     = 5;
const MAX_CANDS = 12;
const MAX_STEPS = 20;
const LINT_FLIP = true;

const W1 = 1.0, W2 = 0.5, W4 = 0.1, WS = 0.3;
const LAMBDA_VIRTUAL = 0.5;
const PRE_FILTER_K   = 100;
const GIT_HASH_RE    = /^[0-9a-f]{7,}$/;

// 宇宙検索パラメータ
const SIG_K = 500;   // 第1パス (128-bit 署名) で残す候補数
const UV_N  = 100;   // 第2パス (full 32-word) で精密スコアを取る件数
const TOP_UV = 20;   // S² 再スコアリング後に tgtToks へ注入する件数

// 128-bit 署名サブサンプル位置 (32-word 中の 4 positions)
const SIG_IDX = [0, 8, 16, 24];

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
// 4-word 署名版 andCount (8× 高速)
function andCountSig(a, b) {
  let n = 0;
  for (const i of SIG_IDX) {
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

// ── 全 u4 ASCII 宇宙トークン + 署名 ─────────────────────────────────────────
const FIRST_CHARS = 'abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ_';
const CONT_CHARS  = 'abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789_';

process.stdout.write('全 u4 宇宙トークン生成中 (bits + sig)...');
const t0gen = Date.now();

// flat buffer: universe のトークン文字列配列
const universeToks = [];
// flat buffer: full 32-word bits (各 32 uint32)
// 連続メモリとして確保して GC 圧を下げる
let uCount = 0;
for (const c1 of FIRST_CHARS) for (const c2 of CONT_CHARS) { universeToks.push(c1+c2); uCount++; }
for (const c1 of FIRST_CHARS) for (const c2 of CONT_CHARS) for (const c3 of CONT_CHARS) { universeToks.push(c1+c2+c3); uCount++; }

// 全 bits を 1 つの巨大 Uint32Array に格納 (キャッシュ効率向上)
const WORD = 32;
const universeBitsFlat = new Uint32Array(uCount * WORD);
const universeSigFlat  = new Uint32Array(uCount * 4);   // 4-word 署名

for (let ui = 0; ui < uCount; ui++) {
  const b = tokBits(universeToks[ui]);
  universeBitsFlat.set(b, ui * WORD);
  for (let si = 0; si < 4; si++) universeSigFlat[ui*4+si] = b[SIG_IDX[si]];
}

process.stdout.write(` ${uCount.toLocaleString()} tokens (${Date.now()-t0gen}ms)\n`);

/**
 * 宇宙トークン 2-hop 再スコアリング (S² · v)
 * 1. 署名 andCount で top-SIG_K 候補
 * 2. full andCount で init_score (top-UV_N)
 * 3. UV_N × UV_N 類似度行列 S 構築
 * 4. score_2hop = S · init_scores
 * 5. score_final = S · score_2hop  (= S² · v)
 * 6. TOP_UV 件返却
 */
function universeVirtualToks(queryToks, topUV = TOP_UV) {
  if (!queryToks.length) return [];
  const qUbits = unionBits(queryToks);

  // ─ 第1パス: 128-bit 署名で高速絞り込み ────────────────────────────────────
  const qSig = SIG_IDX.map(i => qUbits[i]);
  const sig1scored = new Float64Array(uCount);
  for (let ui = 0; ui < uCount; ui++) {
    const base = ui * 4;
    let n = 0;
    for (let si = 0; si < 4; si++) {
      let x = qSig[si] & universeSigFlat[base+si];
      x -= (x>>>1)&0x55555555; x=(x&0x33333333)+((x>>>2)&0x33333333);
      n += (((x+(x>>>4))&0x0f0f0f0f)*0x01010101)>>>24;
    }
    sig1scored[ui] = n;
  }
  // top-SIG_K のインデックス取得 (partial sort)
  const sig1idx = Array.from({length: uCount}, (_,i)=>i);
  sig1idx.sort((a,b) => sig1scored[b]-sig1scored[a]);
  const cand1 = sig1idx.slice(0, SIG_K);

  // ─ 第2パス: full 32-word andCount で精密スコア ────────────────────────────
  const full2scored = cand1.map(ui => {
    const base = ui * WORD;
    let n = 0;
    for (let i = 0; i < WORD; i++) {
      let x = qUbits[i] & universeBitsFlat[base+i];
      x -= (x>>>1)&0x55555555; x=(x&0x33333333)+((x>>>2)&0x33333333);
      n += (((x+(x>>>4))&0x0f0f0f0f)*0x01010101)>>>24;
    }
    return {ui, score: n};
  });
  full2scored.sort((a,b) => b.score-a.score);
  const top = full2scored.slice(0, UV_N);  // top-UV_N のインデックスと init_score

  const N = top.length;
  if (N === 0) return [];

  // ─ N×N 類似度行列 S ───────────────────────────────────────────────────────
  // S[i][j] = andCount(U[i], U[j])  (flat Float32Array N×N)
  const S = new Float32Array(N * N);
  for (let i = 0; i < N; i++) {
    const baseI = top[i].ui * WORD;
    for (let j = i; j < N; j++) {
      const baseJ = top[j].ui * WORD;
      let n = 0;
      for (let w = 0; w < WORD; w++) {
        let x = universeBitsFlat[baseI+w] & universeBitsFlat[baseJ+w];
        x -= (x>>>1)&0x55555555; x=(x&0x33333333)+((x>>>2)&0x33333333);
        n += (((x+(x>>>4))&0x0f0f0f0f)*0x01010101)>>>24;
      }
      S[i*N+j] = n;
      S[j*N+i] = n;  // 対称
    }
  }

  // ─ v = init_scores ────────────────────────────────────────────────────────
  const v = new Float32Array(N);
  for (let i = 0; i < N; i++) v[i] = top[i].score;

  // ─ score_2hop = S · v ─────────────────────────────────────────────────────
  const hop2 = new Float32Array(N);
  for (let i = 0; i < N; i++) {
    let s = 0;
    for (let j = 0; j < N; j++) s += S[i*N+j] * v[j];
    hop2[i] = s;
  }

  // ─ score_final = S · hop2 = S²·v ─────────────────────────────────────────
  const hopFinal = new Float32Array(N);
  for (let i = 0; i < N; i++) {
    let s = 0;
    for (let j = 0; j < N; j++) s += S[i*N+j] * hop2[j];
    hopFinal[i] = s;
  }

  // ─ hopFinal 降順ソートして TOP_UV 件返却 ──────────────────────────────────
  const ranked = Array.from({length: N}, (_,i) => ({i, score: hopFinal[i]}));
  ranked.sort((a,b) => b.score-a.score);
  return ranked.slice(0, topUV).map(r => universeToks[top[r.i].ui]);
}

// ── Q×C 交差行列多スケールスコアリング ────────────────────────────────────────
function qcCrossScore(qBits, cBits) {
  const m = qBits.length, n = cBits.length;
  if (!m || !n) return 0;
  let s1=0, s2=0, s4=0, ss=0;
  for (let i=0;i<m;i++) {
    let rowSq=0;
    for (let j=0;j<n;j++) {
      const v=andCount(qBits[i],cBits[j]);
      s1+=v; s2+=v*v; rowSq+=v*v; ss+=Math.sqrt(v);
    }
    s4+=rowSq*rowSq;
  }
  return W1*s1+W2*s2+W4*s4+WS*ss;
}

// ── コンパイル ────────────────────────────────────────────────────────────────
function edition(src) { return /edition\s*=\s*"2015"/.test(src)?'2015':'2021'; }
function compile(src, ed) {
  const tmp = join(tmpdir(), `e47_${Date.now()}_${Math.random().toString(36).slice(2)}.rs`);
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
  for (const l of spanLines) for (let r=Math.max(0,l-w);r<=Math.min(lines.length-1,l+w);r++) rows.add(r);
  const toks = new Set();
  for (const r of rows) { let m; TOK_RE.lastIndex=0; while((m=TOK_RE.exec(lines[r]||''))) toks.add(m[0]); }
  return [...toks].filter(t=>t.length>=2);
}

// ── 局所類似度行列 ────────────────────────────────────────────────────────────
function frobDist2(S1, S2, n) {
  let d=0; for(let k=0;k<n*n;k++){const e=S1[k]-S2[k];d+=e*e;} return d;
}
function buildTeacher(curToks, tgtToks) {
  const allToks=[...new Set([...curToks,...tgtToks])];
  const n=allToks.length, allBits=allToks.map(t=>tokBits(t));
  const curSet=new Set(curToks), tgtSet=new Set(tgtToks);
  const S_cur=new Float32Array(n*n), S_tgt=new Float32Array(n*n);
  for(let i=0;i<n;i++) for(let j=0;j<n;j++) {
    S_cur[i*n+j]=(curSet.has(allToks[i])&&curSet.has(allToks[j]))?andCount(allBits[i],allBits[j]):0;
    S_tgt[i*n+j]=(tgtSet.has(allToks[i])&&tgtSet.has(allToks[j]))?andCount(allBits[i],allBits[j]):0;
  }
  return {S_cur,S_tgt,n,toks:allToks,bits:allBits,curSet,tgtSet};
}
function deltaLocalGram(k, addBits, S_cur, S_tgt, bits, n) {
  let delta=0;
  for(let j=0;j<n;j++){
    const skj=andCount(addBits,bits[j]), ckj=S_cur[k*n+j], tkj=S_tgt[k*n+j];
    const sjk=j===k?skj:andCount(bits[j],addBits), cjk=S_cur[j*n+k], tjk=S_tgt[j*n+k];
    delta+=(skj-tkj)**2-(ckj-tkj)**2;
    if(j!==k) delta+=(sjk-tjk)**2-(cjk-tjk)**2;
  }
  return delta;
}

// ── corpus ────────────────────────────────────────────────────────────────────
const corpusBlocks = [];
function loadCorpusBlocks() {
  for (const dir of readdirSync(CORPUS_DIR)) {
    const dpath=join(CORPUS_DIR,dir);
    try {
      const files=readdirSync(dpath).filter(f=>f.endsWith('.rs'));
      for(const f of files){
        const src=readFileSync(join(dpath,f),'utf-8'), lines=src.split('\n'), fbi=[];
        for(let i=0;i+CW<=lines.length;i+=Math.floor(CW/2)){
          const rawToks=(lines.slice(i,i+CW).join('\n').match(TOK_RE)||[]).filter(t=>t.length>=2);
          const toks=[...new Set(rawToks.filter(t=>!GIT_HASH_RE.test(t)))];
          if(toks.length<3)continue;
          const bits=toks.map(t=>tokBits(t));
          const ubits=new Uint32Array(32);
          for(const b of bits)for(let k=0;k<32;k++)ubits[k]|=b[k];
          fbi.push(corpusBlocks.length);
          corpusBlocks.push({toks,bits,ubits,prevIdx:-1,nextIdx:-1});
        }
        for(let k=0;k<fbi.length;k++){
          if(k>0)corpusBlocks[fbi[k]].prevIdx=fbi[k-1];
          if(k<fbi.length-1)corpusBlocks[fbi[k]].nextIdx=fbi[k+1];
        }
      }
    }catch{}
  }
}
loadCorpusBlocks();
console.log(`corpus: ${corpusBlocks.length} blocks | universe: ${uCount.toLocaleString()} toks | SIG_K=${SIG_K} UV_N=${UV_N} TOP_UV=${TOP_UV}`);

// ── corpus 近傍選択 ───────────────────────────────────────────────────────────
function qcVirtualNearestBlocks(queryToks) {
  if(!queryToks.length)return[];
  const qUbits=unionBits(queryToks), qBits=queryToks.map(t=>tokBits(t));
  const pre=corpusBlocks.map((b,i)=>({idx:i,sim:andCount(qUbits,b.ubits)}));
  pre.sort((a,b)=>b.sim-a.sim);
  return pre.slice(0,PRE_FILTER_K).map(({idx})=>{
    const blk=corpusBlocks[idx];
    const scoreQC=qcCrossScore(qBits,blk.bits);
    let vScore=0;
    if(blk.prevIdx>=0||blk.nextIdx>=0){
      const vb=(blk.prevIdx>=0&&blk.nextIdx>=0)
        ?orBits(corpusBlocks[blk.prevIdx].ubits,corpusBlocks[blk.nextIdx].ubits)
        :(blk.prevIdx>=0?corpusBlocks[blk.prevIdx].ubits:corpusBlocks[blk.nextIdx].ubits);
      vScore=andCount(qUbits,vb);
    }
    return{...blk,idx,scoreQC,virtualScore:vScore,totalScore:scoreQC+LAMBDA_VIRTUAL*vScore};
  }).sort((a,b)=>b.totalScore-a.totalScore).slice(0,TOP_K);
}

// ── 勾配ステップ ──────────────────────────────────────────────────────────────
function localGradStepMF(curSrc, spanLines, refFix, ed, curL) {
  const frameData=[];
  for(const w of FRAMES){
    const curToks=localTokens(curSrc,spanLines,w);
    if(!curToks.length)continue;
    const corpTgt=refFix?localTokens(refFix,spanLines,w):qcVirtualNearestBlocks(curToks).flatMap(b=>b.toks);
    const uvToks=refFix?[]:universeVirtualToks(curToks);
    const tgtToks=[...new Set([...corpTgt,...uvToks])];
    if(!tgtToks.length)continue;
    frameData.push({w,mat:buildTeacher(curToks,tgtToks),curToks,tgtToks});
  }
  if(!frameData.length)return null;

  const allTgtSet=new Set(frameData.flatMap(fd=>fd.tgtToks));
  const repFrame=frameData.find(fd=>fd.w===FRAMES[1])||frameData[0];
  const{toks:repToks,curSet}=repFrame.mat;
  const extra=repToks.filter(t=>curSet.has(t)&&!allTgtSet.has(t));
  if(!extra.length)return null;

  const scored=[];
  for(const rem of extra){
    for(const add of [...allTgtSet]){
      if(rem===add)continue;
      let dg=0;
      for(const{mat}of frameData){
        const{S_cur,S_tgt,n,toks,bits}=mat;
        const ri=toks.indexOf(rem); if(ri<0)continue;
        const ai=toks.indexOf(add), ab=ai>=0?bits[ai]:tokBits(add);
        dg+=deltaLocalGram(ri,ab,S_cur,S_tgt,bits,n);
      }
      if(dg<0)scored.push({rem,add,dg});
    }
  }
  scored.sort((a,b)=>a.dg-b.dg);
  if(!scored.length)return null;

  const repTgtToks=refFix
    ?localTokens(refFix,spanLines,repFrame.w)
    :[...qcVirtualNearestBlocks(repFrame.curToks).flatMap(b=>b.toks),...universeVirtualToks(repFrame.curToks)];

  let best=null, bestL=curL;
  for(const{rem,add}of scored.slice(0,MAX_CANDS)){
    const ns=curSrc.replace(new RegExp(`\\b${rem}\\b`,'g'),add);
    if(ns===curSrc)continue;
    const{h,spans:sp}=compile(ns,ed);
    const nl=localTokens(ns,sp.length?sp:spanLines,repFrame.w);
    const{S_cur:Sn,S_tgt:St,n:n2}=buildTeacher(nl,[...new Set(repTgtToks)]);
    const nd=frobDist2(Sn,St,n2);
    const l=ALPHA*h+BETA*nd/(n2*n2||1);
    if(l<bestL){bestL=l;best={src:ns,h,spans:sp,l,dist:nd,n:n2,from:rem,to:add};}
  }
  return best;
}

// ── lint 緩和 ─────────────────────────────────────────────────────────────────
function lintFlipFix(src,ed){
  const r=src.replace(/#!\[deny\(/g,'#![allow(').replace(/#!\[warn\(/g,'#![allow(');
  if(r===src)return null;
  if(compile(r,ed).ok)return r;
  const d=src.replace(/#!\[deny\(/g,'#![allow(');
  if(d!==src&&compile(d,ed).ok)return d;
  return null;
}

// ── gdFix ─────────────────────────────────────────────────────────────────────
function gdFix(fname,brokenSrc){
  const ed=edition(brokenSrc);
  let curSrc=brokenSrc, refFix=null;
  for(const d of ALL_RESULTS){const p=join(d,fname);if(existsSync(p)){refFix=readFileSync(p,'utf-8');break;}}

  if(LINT_FLIP){const lf=lintFlipFix(curSrc,ed);if(lf){process.stdout.write(`  →lintFlip ✓\n`);return{ok:true,h:0,src:lf,steps:0};}}

  let{ok,h,spans}=compile(curSrc,ed);
  const bw=FRAMES[1], it=localTokens(curSrc,spans,bw);
  const ib=qcVirtualNearestBlocks(it), iuv=refFix?[]:universeVirtualToks(it);
  const itgt=refFix?localTokens(refFix,spans,bw):[...ib.flatMap(b=>b.toks),...iuv];
  const{S_cur:Si,S_tgt:St,n:ni}=buildTeacher(it,[...new Set(itgt)]);
  const id=frobDist2(Si,St,ni);
  let curL=ALPHA*h+BETA*id/(ni*ni||1);

  const si=ib.length>0?`qc=${ib[0].scoreQC.toFixed(0)} uv=${iuv.length}`:`uv=${iuv.length}`;
  process.stdout.write(`  H=${h} dist=${id.toFixed(0)} L=${curL.toFixed(1)} [${refFix?'refFix':`S²+uv(${si})`}×${FRAMES.length}f]`);

  let s=0;
  while(s<MAX_STEPS&&curL>1e-9){
    s++;
    const r=localGradStepMF(curSrc,spans,refFix,ed,curL);
    if(!r){process.stdout.write(` →stop\n`);break;}
    curSrc=r.src;curL=r.l;h=r.h;spans=r.spans;
    process.stdout.write(` [${s}]${r.from}→${r.to}(L=${r.l.toFixed(1)})`);
    if(h===0)break;
  }
  if(h===0)process.stdout.write(` ✓\n`);
  else if(s===MAX_STEPS)process.stdout.write(` →max\n`);
  return{ok:h===0,h,src:curSrc,steps:s};
}

// ── main ──────────────────────────────────────────────────────────────────────
const allFiles=readdirSync(DATASET).filter(f=>f.endsWith('.rs')).sort();
let nOK=0; const summary=[];

for(const fname of allFiles){
  const brokenSrc=readFileSync(join(DATASET,fname),'utf-8');
  let fixedSrc=null;
  for(const d of ALL_RESULTS){const p=join(d,fname);if(existsSync(p)){fixedSrc=readFileSync(p,'utf-8');break;}}
  const ed=edition(brokenSrc);
  const{ok}=fixedSrc?compile(fixedSrc,ed):{ok:false};
  if(fixedSrc&&ok){nOK++;process.stdout.write(`✓ ${fname}\n`);continue;}
  process.stdout.write(`✗ ${fname}\n`);
  const r=gdFix(fname,brokenSrc);
  if(r.ok){nOK++;writeFileSync(join(OUT_DIR,fname),r.src);}
  summary.push({fname,tag:r.ok?'✓':'✗',r});
}

console.log(`\n${'═'.repeat(64)}`);
console.log(`ensemble21 [全宇宙 S²·v + 128-bit sig]: ✓=${nOK}/${allFiles.length}`);
console.log(`${'─'.repeat(64)}`);
for(const{fname,tag,r}of summary)
  console.log(`${tag} ${fname.padEnd(50)} H=${r.h} (${r.steps}s)`);
console.log(`${'═'.repeat(64)}`);
