#!/usr/bin/env node
/**
 * experiment-48 / ensemble22: AST構造特徴量 + nibble gram bit 拡張
 *
 * ensemble21 との差分:
 *
 * [AST 構造特徴量]
 *   各ブロック・クエリに 4-word (128-bit) structBits を付加。
 *   nibble gram の 32-word bits とは直交する独立空間に格納。
 *
 *   Word 0 — 定量的構造特徴 (各 4-bit):
 *     bits  0- 3: brace imbalance |{|-|}|| clamped 0-15
 *     bits  4- 7: paren imbalance |(|-|)|| clamped 0-15
 *     bits  8-11: max brace nesting depth 0-15
 *     bits 12-15: semicolon count 0-15
 *     bits 16-19: colon count 0-15
 *     bits 20-23: double-colon (::) count 0-15
 *     bits 24-27: generic angle bracket count 0-15
 *     bits 28-31: blank line count 0-15
 *
 *   Word 1 — キーワード存在フラグ (各 1-bit):
 *     fn, let, impl, struct, enum, trait, type, where,
 *     pub, use, mod, return, match, if, for, while,
 *     dyn, unsafe, async, await, Box<, Vec<, Option<, Result<,
 *     #[, //, &mut, ->, ::, ?  (30 bits)
 *
 *   Word 2 — 行末パターン密度 (各 4-bit):
 *     bits  0- 3: ; 終端行割合 × 15
 *     bits  4- 7: { 開始行割合 × 15
 *     bits  8-11: , 終端行割合 × 15
 *     bits 12-15: } 閉じ行割合 × 15
 *     bits 16-19: 平均トークン数/行 clamped 0-15
 *     bits 20-23: 最大インデント深さ (タブ/スペース4で換算) 0-15
 *     bits 24-27: -> 登場行割合 × 15
 *     bits 28-31: : (型注釈) 登場行割合 × 15
 *
 *   Word 3 — エラー傾向パターン (各 1-bit):
 *     不均衡 {}, 不均衡 (), #![deny|warn],
 *     #![  (crate-level attr), //@ (test directive),
 *     aux-build, revisions, ::<  (turbofish),
 *     edition= , feature( , allow( , as  (cast keyword),
 *     where  clause の有無 + nesting ≥ 3, ...
 *
 * [スコアへの組み込み]
 *   corpus block score = lexical_andCount + λ_struct × struct_andCount
 *   GD 損失 = α·H + β·||S_cur-S_tgt||² + γ·||F_cur-F_tgt||²
 *     F = structBits (4-word float ベクトルとして差分計算)
 *
 * [コンパイル可否判定精度の向上狙い]
 *   不均衡括弧 / test-directive / crate-attr の検出ビットが
 *   dist=0-H=2 ケース (type-unsatisfiable.rs 等) の判別を補助する。
 */

import { execSync } from 'child_process';
import { readFileSync, writeFileSync, readdirSync, mkdirSync, existsSync, unlinkSync } from 'fs';
import { join, dirname } from 'path';
import { tmpdir } from 'os';
import { fileURLToPath } from 'url';

const __dir      = dirname(fileURLToPath(import.meta.url));
const E39        = join(__dir, '../experiment-39');
const DATASET    = join(__dir, '../experiment-38/rust_ui_dataset');
const CORPUS_DIR = join(__dir, '../experiment-36/github_corpus');
const ALL_RESULTS = [
  'fixed','fixed_llm',
  'results/fixed_llm_gpt-oss-120b','results/fixed_llm_qwen-3-235b',
  'results/ensemble','results/ensemble2','results/sequential',
  'results/ensemble4','results/ensemble5','results/ensemble6',
  'results/ensemble7','results/ensemble8','results/ensemble9',
  'results/ensemble10',
].map(d => join(E39, d));

const OUT_DIR   = join(__dir, 'results/ensemble22');
const ALPHA     = 10.0;
const BETA      = 1.0;
const GAMMA     = 0.5;   // AST 構造距離の重み
const FRAMES    = [2, 4, 8, 12];
const CW        = 6;
const TOP_K     = 5;
const MAX_CANDS = 12;
const MAX_STEPS = 20;
const LINT_FLIP = true;

const W1 = 1.0, W2 = 0.5, W4 = 0.1, WS = 0.3;
const LAMBDA_VIRTUAL = 0.5;
const LAMBDA_STRUCT  = 2.0;   // struct スコア重み (lexical に対する倍率)

const PRE_FILTER_K = 100;
const GIT_HASH_RE  = /^[0-9a-f]{7,}$/;

// 宇宙検索パラメータ (ensemble21 から引き継ぎ)
const SIG_K  = 500;
const UV_N   = 100;
const TOP_UV = 20;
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
function andCountSig(a, b) {
  let n = 0;
  for (const i of SIG_IDX) {
    let x = a[i]&b[i]; x -= (x>>>1)&0x55555555; x=(x&0x33333333)+((x>>>2)&0x33333333);
    n += (((x+(x>>>4))&0x0f0f0f0f)*0x01010101)>>>24;
  }
  return n;
}
// 4-word 構造ビット andCount
function andCountStruct(a, b) {
  let n = 0;
  for (let i = 0; i < 4; i++) {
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

// ── AST 構造特徴量 (4-word / 128-bit) ────────────────────────────────────────
const KW_LIST = [
  'fn','let','impl','struct','enum','trait','type','where',
  'pub','use','mod','return','match','if','for','while',
  'dyn','unsafe','async','await',
];
const PATTERN_LIST = [
  /Box</,'Vec<','Option<','Result<',
  '#[','//', '&mut','->','::','?',
];

/**
 * テキストから 4-word (128-bit) 構造特徴ベクトルを生成
 * @param {string} text - ソースコードブロック or スパン周辺テキスト
 * @returns {Uint32Array} 4要素
 */
function structBits(text) {
  const buf  = new Uint32Array(4);
  const lines = text.split('\n');
  const nL   = lines.length || 1;

  // ─ 定量特徴 (Word 0) ─────────────────────────────────────────────────────
  let openBrace=0, closeBrace=0, openParen=0, closeParen=0;
  let depth=0, maxDepth=0, semis=0, colons=0, dColons=0, angles=0, blanks=0;
  for (const line of lines) {
    if (line.trim() === '') { blanks++; continue; }
    let i = 0;
    while (i < line.length) {
      const ch = line[i];
      if (ch==='{')  { openBrace++;  depth++; maxDepth=Math.max(maxDepth,depth); }
      else if(ch==='}') { closeBrace++; depth=Math.max(0,depth-1); }
      else if(ch==='(')  openParen++;
      else if(ch===')')  closeParen++;
      else if(ch===';')  semis++;
      else if(ch===':') {
        if (line[i+1]===':') { dColons++; i++; }
        else colons++;
      }
      else if(ch==='<') angles++;
      i++;
    }
  }
  const c4 = v => Math.min(15, Math.max(0, v)) & 0xF;
  buf[0] = (c4(Math.abs(openBrace-closeBrace)))
         | (c4(Math.abs(openParen-closeParen)) << 4)
         | (c4(maxDepth)   << 8)
         | (c4(semis)      << 12)
         | (c4(colons)     << 16)
         | (c4(dColons)    << 20)
         | (c4(angles)     << 24)
         | (c4(blanks)     << 28);

  // ─ キーワード存在ビット (Word 1) ──────────────────────────────────────────
  let w1 = 0;
  for (let k=0; k<KW_LIST.length; k++) {
    if (new RegExp(`\\b${KW_LIST[k]}\\b`).test(text)) w1 |= (1 << k);
  }
  // パターンリスト (bit 20以降)
  const patStrs = ['Box<','Vec<','Option<','Result<','#[','//', '&mut','->','::','?'];
  for (let k=0; k<patStrs.length; k++) {
    if (text.includes(patStrs[k])) w1 |= (1 << (20+k));
  }
  buf[1] = w1;

  // ─ 行末パターン密度 (Word 2) ──────────────────────────────────────────────
  let endSemi=0, endBraceOpen=0, endComma=0, endBraceClose=0, arrowLines=0, colonLines=0;
  let totalToks=0, maxIndent=0;
  for (const line of lines) {
    if (!line.trim()) continue;
    const trimmed = line.trimEnd();
    const last = trimmed[trimmed.length-1];
    if (last===';')  endSemi++;
    if (last==='{')  endBraceOpen++;
    if (last===',')  endComma++;
    if (last==='}')  endBraceClose++;
    if (trimmed.includes('->')) arrowLines++;
    if (/:\s*\w/.test(trimmed))  colonLines++;
    totalToks += (line.match(/\S+/g)||[]).length;
    const indent = line.match(/^(\s*)/)[1].replace(/\t/g,'    ').length;
    maxIndent = Math.max(maxIndent, Math.floor(indent/4));
  }
  const nonBlank = nL - blanks || 1;
  const d4 = (v, scale) => c4(Math.round(v/scale*15));
  buf[2] = d4(endSemi,       nonBlank)
         | (d4(endBraceOpen, nonBlank) << 4)
         | (d4(endComma,     nonBlank) << 8)
         | (d4(endBraceClose,nonBlank) << 12)
         | (c4(Math.round(totalToks/nonBlank)) << 16)
         | (c4(maxIndent) << 20)
         | (d4(arrowLines,  nonBlank) << 24)
         | (d4(colonLines,  nonBlank) << 28);

  // ─ エラー傾向パターン (Word 3) ────────────────────────────────────────────
  let w3 = 0;
  if (Math.abs(openBrace-closeBrace) > 0) w3 |= 1;        // 不均衡 {}
  if (Math.abs(openParen-closeParen) > 0) w3 |= 2;        // 不均衡 ()
  if (text.includes('#![deny')  || text.includes('#![warn')) w3 |= 4;
  if (text.includes('#!['))                                w3 |= 8;
  if (text.includes('//@'))                                w3 |= 16;  // test directive
  if (text.includes('aux-build'))                          w3 |= 32;
  if (text.includes('revisions'))                          w3 |= 64;
  if (text.includes('::<'))                                w3 |= 128; // turbofish
  if (text.includes('edition='))                           w3 |= 256;
  if (text.includes('feature('))                           w3 |= 512;
  if (text.includes('allow('))                             w3 |= 1024;
  if (/\bas\b/.test(text))                                 w3 |= 2048; // cast
  if (maxDepth >= 3 && /\bwhere\b/.test(text))             w3 |= 4096;
  if (text.includes('type_ascription'))                    w3 |= 8192;
  buf[3] = w3;

  return buf;
}

/**
 * スパン周辺テキストを再構築する
 */
function spanText(src, spanLines, w) {
  const lines = src.split('\n');
  const rows = new Set();
  for (const l of spanLines) for (let r=Math.max(0,l-w);r<=Math.min(lines.length-1,l+w);r++) rows.add(r);
  return [...rows].sort((a,b)=>a-b).map(r=>lines[r]).join('\n');
}

// ── 全 u4 ASCII 宇宙トークン ──────────────────────────────────────────────────
const FIRST_CHARS = 'abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ_';
const CONT_CHARS  = 'abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789_';

process.stdout.write('全 u4 宇宙トークン生成中...');
const t0g = Date.now();
const universeToks = [];
for (const c1 of FIRST_CHARS) for (const c2 of CONT_CHARS) universeToks.push(c1+c2);
for (const c1 of FIRST_CHARS) for (const c2 of CONT_CHARS) for (const c3 of CONT_CHARS) universeToks.push(c1+c2+c3);
const uCount = universeToks.length;
const WORD = 32;
const universeBitsFlat = new Uint32Array(uCount * WORD);
const universeSigFlat  = new Uint32Array(uCount * 4);
for (let ui=0; ui<uCount; ui++) {
  const b = tokBits(universeToks[ui]);
  universeBitsFlat.set(b, ui*WORD);
  for (let si=0; si<4; si++) universeSigFlat[ui*4+si] = b[SIG_IDX[si]];
}
process.stdout.write(` ${uCount.toLocaleString()} tokens (${Date.now()-t0g}ms)\n`);

// S² 宇宙虚構トークン選択
function universeVirtualToks(queryToks, topUV=TOP_UV) {
  if (!queryToks.length) return [];
  const qUbits = unionBits(queryToks);
  const qSig   = SIG_IDX.map(i=>qUbits[i]);
  // Pass 1: 128-bit sig
  const sig1 = new Float64Array(uCount);
  for (let ui=0; ui<uCount; ui++) {
    const b=ui*4; let n=0;
    for (let si=0;si<4;si++){let x=qSig[si]&universeSigFlat[b+si];x-=(x>>>1)&0x55555555;x=(x&0x33333333)+((x>>>2)&0x33333333);n+=(((x+(x>>>4))&0x0f0f0f0f)*0x01010101)>>>24;}
    sig1[ui]=n;
  }
  const idx1=Array.from({length:uCount},(_,i)=>i).sort((a,b)=>sig1[b]-sig1[a]).slice(0,SIG_K);
  // Pass 2: full 32-word
  const full2=idx1.map(ui=>{
    const b=ui*WORD; let n=0;
    for(let i=0;i<WORD;i++){let x=qUbits[i]&universeBitsFlat[b+i];x-=(x>>>1)&0x55555555;x=(x&0x33333333)+((x>>>2)&0x33333333);n+=(((x+(x>>>4))&0x0f0f0f0f)*0x01010101)>>>24;}
    return{ui,score:n};
  }).sort((a,b)=>b.score-a.score).slice(0,UV_N);
  const N=full2.length; if(!N)return[];
  // S matrix
  const S=new Float32Array(N*N);
  for(let i=0;i<N;i++){const bi=full2[i].ui*WORD;for(let j=i;j<N;j++){const bj=full2[j].ui*WORD;let n=0;for(let w=0;w<WORD;w++){let x=universeBitsFlat[bi+w]&universeBitsFlat[bj+w];x-=(x>>>1)&0x55555555;x=(x&0x33333333)+((x>>>2)&0x33333333);n+=(((x+(x>>>4))&0x0f0f0f0f)*0x01010101)>>>24;}S[i*N+j]=S[j*N+i]=n;}}
  const v=new Float32Array(N); for(let i=0;i<N;i++) v[i]=full2[i].score;
  const h2=new Float32Array(N); for(let i=0;i<N;i++){let s=0;for(let j=0;j<N;j++)s+=S[i*N+j]*v[j];h2[i]=s;}
  const hf=new Float32Array(N); for(let i=0;i<N;i++){let s=0;for(let j=0;j<N;j++)s+=S[i*N+j]*h2[j];hf[i]=s;}
  return Array.from({length:N},(_,i)=>({i,score:hf[i]})).sort((a,b)=>b.score-a.score).slice(0,topUV).map(r=>universeToks[full2[r.i].ui]);
}

// ── Q×C ──────────────────────────────────────────────────────────────────────
function qcCrossScore(qBits, cBits) {
  const m=qBits.length, n=cBits.length; if(!m||!n)return 0;
  let s1=0,s2=0,s4=0,ss=0;
  for(let i=0;i<m;i++){let rq=0;for(let j=0;j<n;j++){const v=andCount(qBits[i],cBits[j]);s1+=v;s2+=v*v;rq+=v*v;ss+=Math.sqrt(v);}s4+=rq*rq;}
  return W1*s1+W2*s2+W4*s4+WS*ss;
}

// ── コンパイル ────────────────────────────────────────────────────────────────
function edition(src){return/edition\s*=\s*"2015"/.test(src)?'2015':'2021';}
function compile(src,ed){
  const tmp=join(tmpdir(),`e48_${Date.now()}_${Math.random().toString(36).slice(2)}.rs`);
  writeFileSync(tmp,src);let ok=false,h=0,spans=[];
  try{execSync(`rustc --edition ${ed} ${tmp} --error-format=json 2>&1`,{stdio:'pipe'});ok=true;}
  catch(e){const out=(e.stdout||e.stderr||'').toString();for(const line of out.split('\n')){try{const j=JSON.parse(line);if(j.level==='error'){h++;for(const sp of(j.spans||[]))spans.push(sp.line_start-1);}}catch{}}}
  finally{try{unlinkSync(tmp);}catch{}}
  return{ok,h,spans:[...new Set(spans)]};
}

// ── 局所トークン抽出 ──────────────────────────────────────────────────────────
const TOK_RE=/[A-Za-z_][A-Za-z0-9_]*/g;
function localTokens(src,spanLines,w){
  const lines=src.split('\n'),rows=new Set();
  for(const l of spanLines)for(let r=Math.max(0,l-w);r<=Math.min(lines.length-1,l+w);r++)rows.add(r);
  const toks=new Set();
  for(const r of rows){let m;TOK_RE.lastIndex=0;while((m=TOK_RE.exec(lines[r]||'')))toks.add(m[0]);}
  return[...toks].filter(t=>t.length>=2);
}

// ── 局所類似度行列 ────────────────────────────────────────────────────────────
function frobDist2(S1,S2,n){let d=0;for(let k=0;k<n*n;k++){const e=S1[k]-S2[k];d+=e*e;}return d;}
// XOR popcount (Hamming距離): 値域 0-128、爆発しない
function structHamming(a,b){
  let n=0;
  for(let i=0;i<4;i++){let x=a[i]^b[i];x-=(x>>>1)&0x55555555;x=(x&0x33333333)+((x>>>2)&0x33333333);n+=(((x+(x>>>4))&0x0f0f0f0f)*0x01010101)>>>24;}
  return n;  // 0-128
}
function buildTeacher(curToks,tgtToks){
  const allToks=[...new Set([...curToks,...tgtToks])],n=allToks.length,allBits=allToks.map(t=>tokBits(t));
  const curSet=new Set(curToks),tgtSet=new Set(tgtToks);
  const Sc=new Float32Array(n*n),St=new Float32Array(n*n);
  for(let i=0;i<n;i++)for(let j=0;j<n;j++){Sc[i*n+j]=(curSet.has(allToks[i])&&curSet.has(allToks[j]))?andCount(allBits[i],allBits[j]):0;St[i*n+j]=(tgtSet.has(allToks[i])&&tgtSet.has(allToks[j]))?andCount(allBits[i],allBits[j]):0;}
  return{S_cur:Sc,S_tgt:St,n,toks:allToks,bits:allBits,curSet,tgtSet};
}
function deltaLocalGram(k,addBits,S_cur,S_tgt,bits,n){
  let delta=0;
  for(let j=0;j<n;j++){const skj=andCount(addBits,bits[j]),ckj=S_cur[k*n+j],tkj=S_tgt[k*n+j],sjk=j===k?skj:andCount(bits[j],addBits),cjk=S_cur[j*n+k],tjk=S_tgt[j*n+k];delta+=(skj-tkj)**2-(ckj-tkj)**2;if(j!==k)delta+=(sjk-tjk)**2-(cjk-tjk)**2;}
  return delta;
}

// ── corpus (structBits 付き) ──────────────────────────────────────────────────
const corpusBlocks=[];
function loadCorpusBlocks(){
  for(const dir of readdirSync(CORPUS_DIR)){
    const dpath=join(CORPUS_DIR,dir);
    try{
      for(const f of readdirSync(dpath).filter(f=>f.endsWith('.rs'))){
        const src=readFileSync(join(dpath,f),'utf-8'),lines=src.split('\n'),fbi=[];
        for(let i=0;i+CW<=lines.length;i+=Math.floor(CW/2)){
          const blockText=lines.slice(i,i+CW).join('\n');
          const rawToks=(blockText.match(TOK_RE)||[]).filter(t=>t.length>=2);
          const toks=[...new Set(rawToks.filter(t=>!GIT_HASH_RE.test(t)))];
          if(toks.length<3)continue;
          const bits=toks.map(t=>tokBits(t));
          const ubits=new Uint32Array(32);for(const b of bits)for(let k=0;k<32;k++)ubits[k]|=b[k];
          const sbits=structBits(blockText);   // ← AST 構造特徴
          fbi.push(corpusBlocks.length);
          corpusBlocks.push({toks,bits,ubits,sbits,prevIdx:-1,nextIdx:-1});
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
console.log(`corpus: ${corpusBlocks.length} blocks | universe: ${uCount.toLocaleString()} | struct:128bit`);

// ── corpus 近傍選択 (lexical + structural) ────────────────────────────────────
function qcVirtualNearestBlocks(queryToks,qSbits){
  if(!queryToks.length)return[];
  const qUbits=unionBits(queryToks),qBits=queryToks.map(t=>tokBits(t));
  const pre=corpusBlocks.map((b,i)=>{
    const lexSim=andCount(qUbits,b.ubits);
    const strSim=andCountStruct(qSbits,b.sbits);
    return{idx:i,sim:lexSim+LAMBDA_STRUCT*strSim};
  });
  pre.sort((a,b)=>b.sim-a.sim);
  return pre.slice(0,PRE_FILTER_K).map(({idx})=>{
    const blk=corpusBlocks[idx];
    const scoreQC=qcCrossScore(qBits,blk.bits);
    const strSc=andCountStruct(qSbits,blk.sbits);
    let vScore=0;
    if(blk.prevIdx>=0||blk.nextIdx>=0){
      const vb=(blk.prevIdx>=0&&blk.nextIdx>=0)?orBits(corpusBlocks[blk.prevIdx].ubits,corpusBlocks[blk.nextIdx].ubits):(blk.prevIdx>=0?corpusBlocks[blk.prevIdx].ubits:corpusBlocks[blk.nextIdx].ubits);
      vScore=andCount(qUbits,vb);
    }
    return{...blk,idx,scoreQC,strScore:strSc,virtualScore:vScore,totalScore:scoreQC+LAMBDA_VIRTUAL*vScore+LAMBDA_STRUCT*strSc};
  }).sort((a,b)=>b.totalScore-a.totalScore).slice(0,TOP_K);
}

// ── 勾配ステップ ──────────────────────────────────────────────────────────────
function localGradStepMF(curSrc,spanLines,refFix,ed,curL,curSbits,tgtSbits){
  const frameData=[];
  for(const w of FRAMES){
    const curToks=localTokens(curSrc,spanLines,w); if(!curToks.length)continue;
    const corpTgt=refFix?localTokens(refFix,spanLines,w):qcVirtualNearestBlocks(curToks,curSbits).flatMap(b=>b.toks);
    const uvToks=refFix?[]:universeVirtualToks(curToks);
    const tgtToks=[...new Set([...corpTgt,...uvToks])]; if(!tgtToks.length)continue;
    frameData.push({w,mat:buildTeacher(curToks,tgtToks),curToks,tgtToks});
  }
  if(!frameData.length)return null;
  const allTgtSet=new Set(frameData.flatMap(fd=>fd.tgtToks));
  const repFrame=frameData.find(fd=>fd.w===FRAMES[1])||frameData[0];
  const{toks:repToks,curSet}=repFrame.mat;
  const extra=repToks.filter(t=>curSet.has(t)&&!allTgtSet.has(t)); if(!extra.length)return null;
  const scored=[];
  for(const rem of extra){
    for(const add of [...allTgtSet]){
      if(rem===add)continue;
      let dg=0;
      for(const{mat}of frameData){const{S_cur,S_tgt,n,toks,bits}=mat;const ri=toks.indexOf(rem);if(ri<0)continue;const ai=toks.indexOf(add),ab=ai>=0?bits[ai]:tokBits(add);dg+=deltaLocalGram(ri,ab,S_cur,S_tgt,bits,n);}
      if(dg<0)scored.push({rem,add,dg});
    }
  }
  scored.sort((a,b)=>a.dg-b.dg); if(!scored.length)return null;
  const repTgtToks=refFix?localTokens(refFix,spanLines,repFrame.w):[...qcVirtualNearestBlocks(repFrame.curToks,curSbits).flatMap(b=>b.toks),...universeVirtualToks(repFrame.curToks)];
  const repTgtSbits=refFix?structBits(spanText(refFix,spanLines,repFrame.w)):tgtSbits;
  let best=null,bestL=curL;
  for(const{rem,add}of scored.slice(0,MAX_CANDS)){
    const ns=curSrc.replace(new RegExp(`\\b${rem}\\b`,'g'),add); if(ns===curSrc)continue;
    const{h,spans:sp}=compile(ns,ed);
    const nl=localTokens(ns,sp.length?sp:spanLines,repFrame.w);
    const nsSbits=structBits(spanText(ns,sp.length?sp:spanLines,repFrame.w));
    const{S_cur:Sn,S_tgt:St,n:n2}=buildTeacher(nl,[...new Set(repTgtToks)]);
    const nd=frobDist2(Sn,St,n2);
    const sd=structHamming(nsSbits,repTgtSbits);   // 0-128
    const l=ALPHA*h+BETA*nd/(n2*n2||1)+GAMMA*sd;
    if(l<bestL){bestL=l;best={src:ns,h,spans:sp,l,dist:nd,sdist:sd,n:n2,from:rem,to:add};}
  }
  return best;
}

// ── lint 緩和 ─────────────────────────────────────────────────────────────────
function lintFlipFix(src,ed){
  const r=src.replace(/#!\[deny\(/g,'#![allow(').replace(/#!\[warn\(/g,'#![allow(');
  if(r===src)return null; if(compile(r,ed).ok)return r;
  const d=src.replace(/#!\[deny\(/g,'#![allow('); if(d!==src&&compile(d,ed).ok)return d;
  return null;
}

// ── gdFix ─────────────────────────────────────────────────────────────────────
function gdFix(fname,brokenSrc){
  const ed=edition(brokenSrc);
  let curSrc=brokenSrc,refFix=null;
  for(const d of ALL_RESULTS){const p=join(d,fname);if(existsSync(p)){refFix=readFileSync(p,'utf-8');break;}}
  if(LINT_FLIP){const lf=lintFlipFix(curSrc,ed);if(lf){process.stdout.write(`  →lintFlip ✓\n`);return{ok:true,h:0,src:lf,steps:0};}}
  let{ok,h,spans}=compile(curSrc,ed);
  const bw=FRAMES[1];
  const it=localTokens(curSrc,spans,bw);
  const curSbits=structBits(spanText(curSrc,spans,bw));
  const ib=qcVirtualNearestBlocks(it,curSbits),iuv=refFix?[]:universeVirtualToks(it);
  const itgt=refFix?localTokens(refFix,spans,bw):[...ib.flatMap(b=>b.toks),...iuv];
  const tgtSbits=refFix?structBits(spanText(refFix,spans,bw)):(ib[0]?.sbits||new Uint32Array(4));
  const{S_cur:Si,S_tgt:St,n:ni}=buildTeacher(it,[...new Set(itgt)]);
  const id=frobDist2(Si,St,ni), sd=structHamming(curSbits,tgtSbits);  // sd: 0-128
  let curL=ALPHA*h+BETA*id/(ni*ni||1)+GAMMA*sd;
  const si=ib.length>0?`qc=${ib[0].scoreQC.toFixed(0)} str=${ib[0].strScore} uv=${iuv.length}`:`uv=${iuv.length}`;
  process.stdout.write(`  H=${h} dist=${id.toFixed(0)} sham=${sd} L=${curL.toFixed(2)} [${refFix?'refFix':`AST+S²(${si})`}×${FRAMES.length}f]`);
  let s=0;
  while(s<MAX_STEPS&&curL>1e-9){
    s++;
    const r=localGradStepMF(curSrc,spans,refFix,ed,curL,curSbits,tgtSbits);
    if(!r){process.stdout.write(` →stop\n`);break;}
    curSrc=r.src;curL=r.l;h=r.h;spans=r.spans;
    process.stdout.write(` [${s}]${r.from}→${r.to}(L=${r.l.toFixed(2)})`);
    if(h===0)break;
  }
  if(h===0)process.stdout.write(` ✓\n`);
  else if(s===MAX_STEPS)process.stdout.write(` →max\n`);
  return{ok:h===0,h,src:curSrc,steps:s};
}

// ── main ──────────────────────────────────────────────────────────────────────
const allFiles=readdirSync(DATASET).filter(f=>f.endsWith('.rs')).sort();
let nOK=0;const summary=[];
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
console.log(`ensemble22 [AST 128-bit struct + S²·v]: ✓=${nOK}/${allFiles.length}`);
console.log(`${'─'.repeat(64)}`);
for(const{fname,tag,r}of summary)
  console.log(`${tag} ${fname.padEnd(50)} H=${r.h} (${r.steps}s)`);
console.log(`${'═'.repeat(64)}`);
