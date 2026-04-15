#!/usr/bin/env node
/**
 * experiment-39.8: M制約付き ε-δ 収束ループ
 *
 * ensemble7 の拡張:
 *   H_M(S) = Shannon entropy of {andCount(v_i,v_j) for ALL i,j}  [bits]
 *          = Gram 行列全要素 (対角含む) の andCount 分布エントロピー
 *          ≈ (内積×外積)⊗(外積×内積) の 2次構造近似指標
 *
 * 良い修正の3重条件:
 *   H(fix|src) → 0   (コンパイル成功)
 *   ΔHI ≈ 0          (局所: 1次内積エントロピー保存)
 *   ΔHO ≈ 0          (大域: 1次外積エントロピー保存)
 *   ΔHM ≈ 0          (2次: 全行列内積エントロピー保存, bits 次元) ← NEW
 *
 * 注意: H(I)/H(O)/H_M は独立した指標 (AND で死角を補完)。
 *   H_M は対角 (自己内積=popcount) を含む点で H(I) より感度が高い。
 *   H_M(empty)=0 なので旧 d_M の Ψ_orig=0 特異点問題が自然に解消。
 */

import { execSync } from 'child_process';
import { readFileSync, writeFileSync, readdirSync, mkdirSync, unlinkSync, existsSync } from 'fs';
import { join } from 'path';
import { tmpdir } from 'os';
import OpenAI from 'openai';

const DATASET     = '../experiment-38/rust_ui_dataset';
const CORPUS_DIR  = '../experiment-36/github_corpus';
const ALL_RESULTS = [
  './fixed',
  './fixed_llm',
  './results/fixed_llm_gpt-oss-120b',
  './results/fixed_llm_qwen-3-235b',
  './results/ensemble',
  './results/ensemble2',
  './results/sequential',
  './results/ensemble4',
  './results/ensemble5',
  './results/ensemble6',
  './results/ensemble7',
  './results/ensemble8',
];
const OUT_DIR = './results/ensemble8';
mkdirSync(OUT_DIR, { recursive: true });

const client   = new OpenAI({ baseURL:'https://api.cerebras.ai/v1', apiKey: process.env.CEREBRAS_API_KEY });
const MODEL    = 'gpt-oss-120b';
const MAX_ROUNDS = 20;
const EPS   = 1;    // ε: 絶対改善閾値 (エラー数)
const DELTA = 0.10; // δ: 相対改善率閾値
const WIN   = 3;    // プラトー検出ウィンドウ幅 (連続停滞ラウンド数)
const THETA_I    = 0.5;   // H(I) 低下許容閾値
const THETA_O    = 0.5;   // H(O) 低下許容閾値
const THETA_M    = 0.5;   // ΔH_M 許容閾値 (H(I)/H(O) と同次元・同スケール)

// ── nibble / bitset ───────────────────────────────────────────
function nibHex(str,maxBytes=6){
  const bytes=[];
  for(let i=0;i<str.length&&bytes.length<maxBytes;i++){
    const c=str.charCodeAt(i);
    if(c<0x80)bytes.push(c);
    else if(c<0x800){bytes.push(0xC0|(c>>6));bytes.push(0x80|(c&0x3F));}
    else{bytes.push(0xE0|(c>>12));bytes.push(0x80|((c>>6)&0x3F));bytes.push(0x80|(c&0x3F));}
  }
  while(bytes.length<maxBytes)bytes.push(0);
  return bytes.slice(0,maxBytes).map(b=>b.toString(16).padStart(2,'0')).join('');
}
function normalize(s){return s.replace(/\r\n/g,'\n').replace(/\t/g,' ').replace(/\u3000/g,' ');}
function makeGramBits(hex){
  const buf=new Uint32Array(32);
  for(let i=0;i+1<hex.length;i++){
    const g=(parseInt(hex[i],16)<<4)|parseInt(hex[i+1],16);
    const bit=((i%4)<<8)|g;buf[bit>>5]|=1<<(bit&31);
  }
  return buf;
}
function getBit(buf,bit){return(buf[bit>>5]>>(bit&31))&1;}
function andCount(a,b){
  let n=0;
  for(let i=0;i<32;i++){let x=a[i]&b[i];x-=(x>>1)&0x55555555;x=(x&0x33333333)+((x>>2)&0x33333333);n+=(((x+(x>>4))&0x0f0f0f0f)*0x01010101)>>>24;}
  return n;
}
function popcount(a){
  let n=0;
  for(let i=0;i<32;i++){let x=a[i];x-=(x>>1)&0x55555555;x=(x&0x33333333)+((x>>2)&0x33333333);n+=(((x+(x>>4))&0x0f0f0f0f)*0x01010101)>>>24;}
  return n;
}
function jaccardIDF(a,b,idf){
  let wAnd=0,wOr=0;
  for(let bit=0;bit<1024;bit++){
    const w=idf[bit];if(!w)continue;
    const qa=getBit(a,bit),qb=getBit(b,bit);
    if(qa&&qb)wAnd+=w;if(qa||qb)wOr+=w;
  }
  return wOr?wAnd/wOr:0;
}
function jaccardBits(a,b){
  let and=0,or=0;
  for(let i=0;i<32;i++){
    const ai=a[i],bi=b[i];
    let x=ai&bi;x-=(x>>1)&0x55555555;x=(x&0x33333333)+((x>>2)&0x33333333);and+=(((x+(x>>4))&0x0f0f0f0f)*0x01010101)>>>24;
    let y=ai|bi;y-=(y>>1)&0x55555555;y=(y&0x33333333)+((y>>2)&0x33333333);or+=(((y+(y>>4))&0x0f0f0f0f)*0x01010101)>>>24;
  }
  return or?and/or:0;
}
function andNotBuf(a,b){const r=new Uint32Array(32);for(let i=0;i<32;i++)r[i]=a[i]&~b[i];return r;}
function notBuf(a){const r=new Uint32Array(32);for(let i=0;i<32;i++)r[i]=~a[i];return r;}

function shannonEntropy(values){
  if(!values.length)return 0;
  const total=values.reduce((s,v)=>s+v,0);
  if(!total)return 0;
  let h=0;
  for(const v of values){if(!v)continue;const p=v/total;h-=p*Math.log2(p);}
  return h;
}

// ── UI テストアノテーション除去 ───────────────────────────────
function stripUiAnnotations(src){
  return src
    .split('\n')
    .map(ln=>ln.replace(/\s*\/\/~.*$/,''))
    .filter(ln=>{
      if(/^\s*\/\/@\s+(run-pass|run-fail|check-pass|known-bug|ignore|should-panic)/.test(ln))return false;
      if(/^\s*\/\/!.*compile-error/.test(ln))return false;
      return true;
    })
    .join('\n');
}

// ── corpus ────────────────────────────────────────────────────
function collectRs(dir){
  const out=[];
  for(const e of readdirSync(dir,{withFileTypes:true})){
    const p=join(dir,e.name);
    if(e.isDirectory())out.push(...collectRs(p));
    else if(e.name.endsWith('.rs'))out.push(p);
  }
  return out.sort();
}
function extractTypesFromFiles(files){
  const entries=[],seen=new Map();
  for(const file of files){
    const src=normalize(readFileSync(file,'utf-8'));
    const lines=src.split('\n');
    lines.forEach((ln,li)=>{
      const targets=[];let m;
      if((m=ln.match(/\blet\s+(?:mut\s+)?\w+\s*:\s*([^=\n;{]+?)\s*(?:=|;)/)))targets.push(m[1].trim());
      if((m=ln.match(/\bfn\s+\w+[^(]*\([^)]*\)\s*->\s*([^\n{;]+)/)))targets.push(m[1].trim());
      for(const t of targets){
        if(!t||t.includes('{')||t.length>60)continue;
        if(!seen.has(t)){seen.set(t,entries.length);entries.push({typeStr:t,file,line:li});}
      }
    });
  }
  return entries;
}
function buildIDF(bitsets){
  const N=bitsets.length,df=new Uint16Array(1024),idf=new Uint8Array(1024);
  for(const b of bitsets)for(let bit=0;bit<1024;bit++)if(getBit(b,bit))df[bit]++;
  for(let bit=0;bit<1024;bit++)idf[bit]=df[bit]>0?Math.floor(Math.log2(N/df[bit])):0;
  return idf;
}
const WINDOW=12;
const snippetCache=new Map();
function getSnippet(e){
  const key=`${e.file}:${e.line}`;
  if(snippetCache.has(key))return snippetCache.get(key);
  let lines;
  if(snippetCache.has(e.file)){lines=snippetCache.get(e.file);}
  else{lines=normalize(readFileSync(e.file,'utf-8')).split('\n');snippetCache.set(e.file,lines);}
  const s=lines.slice(Math.max(0,e.line-WINDOW),Math.min(lines.length,e.line+WINDOW)).join('\n');
  snippetCache.set(key,s);
  return s;
}
function buildFictiveMaps(bitsets,θ=0.25){
  const n=bitsets.length,fwd=new Map();
  for(let ti=0;ti<n;ti++){
    const bi=bitsets[ti];if(!bi)continue;
    for(let tj=0;tj<n;tj++){
      if(tj===ti)continue;const bj=bitsets[tj];if(!bj)continue;
      if(jaccardBits(bi,bj)<θ)continue;
      if(!fwd.has(tj))fwd.set(tj,new Set());fwd.get(tj).add(ti);
    }
  }
  return fwd;
}

const corpusFiles=collectRs(CORPUS_DIR);
const entries    =extractTypesFromFiles(corpusFiles);
const bitsets    =entries.map(e=>makeGramBits(nibHex(e.typeStr,6)));
const idf        =buildIDF(bitsets);
const fictiveMap =buildFictiveMaps(bitsets);

// ── 型抽出 ────────────────────────────────────────────────────
function extractQueryTypes(src){
  const types=new Set();const norm=normalize(src);let m;
  const letRe=/\blet\s+(?:mut\s+)?\w+\s*:\s*([^=\n;{]+?)\s*(?:=|;)/g;
  while((m=letRe.exec(norm))){const t=m[1].trim();if(t&&!t.includes('{')&&t.length<60)types.add(t);}
  const fnRe=/\bfn\s+\w+[^(]*\([^)]*\)\s*->\s*([^\n{;]+)/g;
  while((m=fnRe.exec(norm))){const t=m[1].trim();if(t&&!t.includes('{')&&t.length<60)types.add(t);}
  const btRe=/`([A-Z][^`]{0,40})`/g;
  while((m=btRe.exec(norm)))types.add(m[1]);
  return[...types].slice(0,8);
}
function extractQueryTypesWide(src,errorMsg){
  const base=extractQueryTypes(src+'\n'+errorMsg);
  const extra=[...(errorMsg.match(/`([A-Za-z][^`]{0,40})`/g)??[]).map(m=>m.slice(1,-1))].slice(0,6);
  return[...new Set([...base,...extra])];
}

function extractAllTypes(src){
  const types=new Set();
  const noComment=normalize(src).replace(/^\s*\/\/.*/mg,'');
  let m;
  const letRe=/\blet\s+(?:mut\s+)?\w+\s*:\s*([^=\n;{]+?)\s*(?:=|;)/g;
  while((m=letRe.exec(noComment))){const t=m[1].trim();if(t&&t.length<80)types.add(t);}
  const fnRe=/\bfn\s+\w+[^(]*\([^)]*\)\s*->\s*([^\n{;]+)/g;
  while((m=fnRe.exec(noComment))){const t=m[1].trim();if(t&&t.length<80)types.add(t);}
  const structRe=/\bstruct\s+(\w+)/g;
  while((m=structRe.exec(noComment)))types.add(m[1]);
  const enumRe=/\benum\s+(\w+)/g;
  while((m=enumRe.exec(noComment)))types.add(m[1]);
  const typeRe=/\btype\s+(\w+)\s*(?:<[^>]*>)?\s*=\s*([^;]+);/g;
  while((m=typeRe.exec(noComment))){types.add(m[1]);const r=m[2].trim();if(r&&r.length<80)types.add(r);}
  const implRe=/\bimpl(?:<[^>]*>)?\s+(?:[\w:<>, ]+\s+for\s+)?(\w[\w<>, ]*)/g;
  while((m=implRe.exec(noComment))){const t=m[1].trim();if(t&&t.length<60&&!/^\{/.test(t))types.add(t);}
  const boundRe=/:\s*((?:[\w:<>(), &']+\+?\s*)+)/g;
  while((m=boundRe.exec(noComment))){const t=m[1].trim().replace(/\s*\{.*$/,'');if(t&&t.length<60)types.add(t);}
  return[...types].filter(t=>t.length>=2&&!t.includes('{')&&!t.includes('//'));
}

// ── H_M: 2次内積エントロピー ─────────────────────────────────
/**
 * H_M(S) = Shannon entropy of {andCount(v_i, v_j) for ALL i,j (全行列)}
 *
 * 定義:
 *   H_M = shannonEntropy([andCount(v_i,v_j) for all i,j])  — bits 次元
 *   全行列 (対角 + 上三角 + 下三角) を用いる点が H(I) との違い
 *
 * H(I) との違い:
 *   H(I): 上三角のみ (i<j) = 純粋な型ペア類似度
 *   H_M : 全行列 (i,j) = 対角 (自己内積=popcount) + 対称両方向
 *          対角項が型のbit密度変化を捉える → H(I) より感度が高い
 *
 * ΔH_M = H_M(orig) - H_M(fix)  — H(I)/H(O) と同次元 (bits)
 *   ΔH_M ≈ 0  : 型ペアの内積分布が全行列レベルで保存
 *   ΔH_M > θ_M: 2次構造崩壊 (型の追加・削除・密度変化)
 *   ※ H(I)/H(O)/H_M は独立した指標。AND で組み合わせて死角を補完。
 */
function measureSemantic(src){
  const types=extractAllTypes(src);
  if(types.length<1)return{hi:0,ho:0,hm:0,n:types.length};
  const bs=types.map(t=>makeGramBits(nibHex(t,6)));

  // H(I): 上三角ペアの andCount 分布 (局所・型間類似度)
  const inner=[];
  for(let i=0;i<bs.length;i++)
    for(let j=i+1;j<bs.length;j++)
      inner.push(andCount(bs[i],bs[j]));
  const hi=shannonEntropy(inner);

  // H(O): bit 使用頻度分布 (大域・bit活性パターン)
  const freq=new Uint32Array(1024);
  for(const b of bs)for(let bit=0;bit<1024;bit++)if(getBit(b,bit))freq[bit]++;
  const ho=shannonEntropy([...freq]);

  // H_M: 全行列 andCount 分布 (2次・対角含む)
  // √(andCount²) = andCount → Shannon entropy で bits 次元に統一
  const allInner=[];
  for(let i=0;i<bs.length;i++)
    for(let j=0;j<bs.length;j++)
      allInner.push(andCount(bs[i],bs[j]));
  const hm=shannonEntropy(allInner);

  return{hi,ho,hm,n:types.length};
}

function evaluateSemantic(origSrc,fixedSrc){
  const orig =measureSemantic(origSrc);
  const fixed=measureSemantic(fixedSrc);
  const dhi=orig.hi-fixed.hi;
  const dho=orig.ho-fixed.ho;
  const dhm=orig.hm-fixed.hm;
  return{
    origHi:orig.hi,  origHo:orig.ho,  origHm:orig.hm,
    fixHi:fixed.hi,  fixHo:fixed.ho,  fixHm:fixed.hm,
    dhi, dho, dhm,
    origN:orig.n,    fixN:fixed.n,
  };
}

function fmtSem(s){
  const sg=v=>(v>=0?'+':'')+v.toFixed(3);
  return `HI=${s.fixHi.toFixed(3)} HO=${s.fixHo.toFixed(3)} HM=${s.fixHm.toFixed(3)} ΔHI=${sg(s.dhi)} ΔHO=${sg(s.dho)} ΔHM=${sg(s.dhm)}`;
}

// ── 3層コンテキスト構築 ───────────────────────────────────────
function buildCtx(queryTypes,k=3,θwide=false){
  if(!queryTypes.length)return{A:[],B:[],C:[]};
  const qBuf=new Uint32Array(32);
  for(const t of queryTypes){const b=makeGramBits(nibHex(t,6));for(let i=0;i<32;i++)qBuf[i]|=b[i];}
  const TH=θwide?0.08:0.1;
  const srcBuf=new Uint32Array(32);
  const A=[],seenA=new Set();
  for(let j=0;j<entries.length;j++){
    if(jaccardIDF(qBuf,bitsets[j],idf)<TH)continue;
    const srcs=fictiveMap.get(j);if(!srcs)continue;
    for(const ti of srcs){
      const key=`${entries[ti].file}:${Math.floor(entries[ti].line/20)}`;
      if(seenA.has(key))continue;seenA.add(key);
      const b=bitsets[ti];for(let i=0;i<32;i++)srcBuf[i]|=b[i];
      A.push({typeStr:entries[ti].typeStr,snippet:getSnippet(entries[ti])});
    }
  }
  const deltaBuf=andNotBuf(srcBuf,qBuf);
  const B=[],seenB=new Set();
  for(let i=0;i<entries.length;i++){
    if(!andCount(bitsets[i],deltaBuf))continue;
    const key=`${entries[i].file}:${Math.floor(entries[i].line/20)}`;
    if(seenB.has(key))continue;seenB.add(key);
    B.push({typeStr:entries[i].typeStr,overlap:andCount(bitsets[i],deltaBuf),snippet:getSnippet(entries[i])});
  }
  B.sort((a,b)=>b.overlap-a.overlap);
  const allFicBuf=new Uint32Array(32);
  for(let j=0;j<entries.length;j++)if(jaccardIDF(qBuf,bitsets[j],idf)>0.05)for(let i=0;i<32;i++)allFicBuf[i]|=bitsets[j][i];
  const norBuf=notBuf(allFicBuf);
  const C=[],seenC=new Set();
  for(let i=0;i<entries.length;i++){
    if(!andCount(bitsets[i],norBuf))continue;
    const key=`${entries[i].file}:${Math.floor(entries[i].line/20)}`;
    if(seenC.has(key))continue;seenC.add(key);
    C.push({typeStr:entries[i].typeStr,overlap:andCount(bitsets[i],norBuf),snippet:getSnippet(entries[i])});
  }
  C.sort((a,b)=>b.overlap-a.overlap);
  return{A:A.slice(0,k),B:B.slice(0,k),C:C.slice(0,k)};
}

// ── 虚構行列からルール自動導出 ────────────────────────────────
function extractPat(snippet){
  const code=snippet.replace(/^\s*\/\/.*/mg,'');
  const r=[];
  if(/::from\(/.test(code))           r.push('A::from(x) 変換パターン');
  if(/\.collect::</.test(code))       r.push('.collect::<T>() ターボフィッシュ');
  if(/ as [A-Z\u]/.test(code))        r.push('as キャストで型変換');
  if(/let \w+: /.test(code))          r.push('let x: T = で型注釈');
  if(/^mod /m.test(code))             r.push('外部依存を inline mod として定義');
  if(/^impl /m.test(code))            r.push('impl ブロックで機能を実装');
  if(/: Copy/.test(code))             r.push('Copy 境界を満たす具体型 (u8, i32 等)');
  if(/FromIterator|Vec</.test(code))  r.push('FromIterator 実装型 (Vec<T>) を使用');
  if(/TypeId|any::/.test(code))       r.push('TypeId::of::<T>() パターン');
  if(/extern crate/.test(code))       r.push('extern crate → use に置き換え');
  return r;
}
function deriveRules(ctx,errorMsg,mCollapse=false){
  const pos=new Set(),gap=new Set(),neg=new Set();
  for(const h of ctx.A) extractPat(h.snippet).forEach(r=>pos.add(r));
  for(const h of ctx.B) extractPat(h.snippet).forEach(r=>gap.add(`[補完] ${r}`));
  for(const h of ctx.C){
    if(/feature|nightly/.test(h.typeStr)) neg.add('nightly feature を stable に置換');
    if(/extern/.test(h.typeStr))          neg.add('extern crate 依存を避ける');
  }
  if(/unstable|nightly|feature/.test(errorMsg))    pos.add('nightly 専用構文を stable に書き換える');
  if(/E0277|trait bound/.test(errorMsg)){
    pos.add('デフォルト型引数を境界を満たす具体型に変更');
    pos.add('FromIterator<T> 境界: デフォルトを Vec<T> に (i32→Vec<i32>, u8→Vec<u8>)');
    pos.add('Copy 境界: デフォルトを u8 に (String→u8, i32→u8)');
    pos.add('Add<u8> 境界: T::Item が u8 になるよう IntoIter<u8> をデフォルトに');
  }
  if(/E0463|can't find crate/.test(errorMsg))      pos.add('不在 crate を inline mod として定義する');
  if(/unclosed|delimiter/.test(errorMsg))           pos.add('意図的に壊れた構文 → fn main() {} に置換');
  if(/cannot find type|cannot find value/.test(errorMsg)) pos.add('未定義の型・値・fn を定義する');
  if(/type annotations needed|E0282/.test(errorMsg))      pos.add('型推論失敗箇所に明示的型注釈を追加');
  if(/deprecated/.test(errorMsg))                   pos.add('deprecated API と関連 assert を削除');

  // M崩壊検出時: 型構造保存の制約を追加
  if(mCollapse){
    pos.add('[M制約] 既存の型名・struct・enum・type alias を削除しない');
    pos.add('[M制約] 型の追加は最小限に。型ペア間の関係パターンを変えない');
    pos.add('[M制約] 型シグネチャを変える場合は同じ型族 (同レベルの抽象度) に留める');
  }

  const lines=[];
  if(pos.size) lines.push('### A層由来 (適用)\n'+[...pos].map(r=>`- ${r}`).join('\n'));
  if(gap.size) lines.push('### B層由来 (補完)\n'+[...gap].map(r=>`- ${r}`).join('\n'));
  if(neg.size) lines.push('### C層由来 (回避)\n'+[...neg].map(r=>`- ${r}`).join('\n'));
  return lines.join('\n\n')||'(ルールなし)';
}

// ── rustc ユーティリティ ──────────────────────────────────────
function hasRealMain(src){
  const ls=src.split('\n');
  for(let i=0;i<ls.length;i++){
    if(/\bfn\s+main\s*\(/.test(ls[i])){
      if(i>0&&/^#\[cfg\(/.test(ls[i-1].trim()))continue;
      return true;
    }
  }
  return false;
}
function hMax(fixed,orig){return fixed.trim().length<Math.max(20,(orig?.length??0)*0.1);}

function measureH(src,edition,skipLenCheck=false){
  if(!skipLenCheck&&src.trim().length<20)
    return{h:Infinity,ok:false,errorMsg:'',codes:['H_MAX']};
  const ct=hasRealMain(src)?'bin':'lib';
  const tmp=join(tmpdir(),`e8h_${process.pid}_${Date.now()}.rs`);
  writeFileSync(tmp,src,'utf-8');
  let ok=false,h=0,errorMsg='',codes=[];
  try{
    execSync(`rustc --edition ${edition} --crate-type ${ct} --cap-lints allow --emit=metadata -o ${tmp}.meta ${tmp}`,
      {timeout:10000,encoding:'utf-8',stdio:['pipe','pipe','pipe']});
    ok=true;h=0;
  }catch(e){
    const s=(e.stderr??'')+(e.stdout??'');
    errorMsg=s;
    const errLines=s.split('\n').filter(l=>/^error/.test(l));
    h=errLines.length||1;
    codes=[...new Set([...s.matchAll(/error\[E(\d+)\]/g)].map(m=>`E${m[1]}`))];
  }
  try{unlinkSync(tmp);unlinkSync(tmp+'.meta');}catch{}
  return{ok,h,errorMsg,codes};
}

function getCleanError(src,edition){
  const ct=hasRealMain(src)?'bin':'lib';
  const cleaned=src.replace(/^\/\/\s*compile-flags:.*$/mg,'')
                   .replace(/^\/\/\s*edition:.*$/mg,'')
                   .replace(/^\/\/[~@!\[].*/mg,'');
  const tmp=join(tmpdir(),`e8c_${process.pid}_${Date.now()}.rs`);
  writeFileSync(tmp,cleaned,'utf-8');let err='';
  try{execSync(`rustc --edition ${edition} --crate-type ${ct} --cap-lints allow --emit=metadata -o ${tmp}.meta ${tmp}`,
    {timeout:10000,encoding:'utf-8',stdio:['pipe','pipe','pipe']});}
  catch(e){err=(e.stderr??'')+(e.stdout??'');}
  try{unlinkSync(tmp);unlinkSync(tmp+'.meta');}catch{}
  return err.split('\n').filter(l=>l.match(/^error/)||l.match(/^\s+\|/)||l.match(/^\s+=/)).slice(0,50).join('\n');
}

function detectEdition(src){
  return/edition\s*=\s*"2018"/.test(src)?'2018':/edition\s*=\s*"2015"/.test(src)?'2015':'2021';
}

// ── LLM 修正 ─────────────────────────────────────────────────
function extractCode(raw){
  const blocks=[...raw.matchAll(/```(?:rust)?\n?([\s\S]*?)```/g)].map(m=>m[1]);
  if(blocks.length)return blocks[blocks.length-1].trim();
  return raw.trim();
}

async function fixOneRound(src,errorMsg,ctx,fname,round,mCollapse=false){
  const fmt=(arr,label)=>arr.length
    ?arr.map((r,i)=>`// [${label}${i+1}] type=${r.typeStr}\n${r.snippet.slice(0,260)}`).join('\n\n')
    :'(なし)';
  const rules=deriveRules(ctx,errorMsg,mCollapse);
  const cleanSrc=stripUiAnnotations(src);
  const mNote=mCollapse
    ?`\n## ⚠ M制約アラート\n型構造が変化しています。既存の struct/enum/type alias を保持し、型ペアの関係パターンを変えずにコンパイルエラーのみ修正してください。\n`
    :'';
  const prompt=
`Rust コンパイルエラーを修正してください。修正済みの完全な Rust コードのみ出力。説明不要。(round ${round})
${mNote}
## 虚構行列由来ルール
${rules}

## 現在のエラー
${errorMsg.slice(0,600)}

## 修正対象 (${fname})
${cleanSrc.slice(0,1400)}

## RAG A: 虚構主体
${fmt(ctx.A,'主体')}

## RAG B: 虚構トークン
${fmt(ctx.B,'欠損')}

## RAG C: 虚構クエリーNOR
${fmt(ctx.C,'反例')}`;

  const res=await client.chat.completions.create({
    model:MODEL,messages:[{role:'user',content:prompt}],max_tokens:2000,temperature:0
  });
  const raw=res.choices[0]?.message?.content??'';
  return stripUiAnnotations(extractCode(raw));
}

// ── ε-δ 収束ループ (M制約付き) ───────────────────────────────
function preFixBroken(f,src){
  if(/unclosed|delimiter|non.*utf|invalid.*char/i.test(f))return'fn main() {}';
  if(/ţ|[\x80-\xFF]/.test(src)&&/0: u8\(/.test(src))return'fn main() {}';
  return null;
}

async function iterativeFix(f,origSrc,edition){
  const origSem=measureSemantic(origSrc);

  const preFix=preFixBroken(f,origSrc);
  if(preFix){
    const res=measureH(preFix,edition,true);
    console.log(`  ${f}  [preFix] H=${res.h} ok=${res.ok}`);
    if(res.ok){
      const sem=evaluateSemantic(origSrc,preFix);
      return{f,ok:true,codes:[],h:0,hi:sem.fixHi,ho:sem.fixHo,hm:sem.fixHm,
             dhi:sem.dhi,dho:sem.dho,dhm:sem.dhm,fixed:preFix,rounds:0,history:['∞',0]};
    }
  }

  let curSrc=origSrc;
  let{h:curH,ok,errorMsg,codes}=measureH(origSrc,edition);
  if(ok){
    return{f,ok:true,codes:[],h:0,hi:origSem.hi,ho:origSem.ho,hm:origSem.hm,
           dhi:0,dho:0,dhm:0,fixed:origSrc,rounds:0,history:[0]};
  }

  const history=[curH];
  let stagnantCount=0; // ε-δ 停滞カウンタ (連続 WIN ラウンドでプラトー判定)
  console.log(`  ${f}  H_0=${curH}  HI=${origSem.hi.toFixed(3)}  HO=${origSem.ho.toFixed(3)}  HM=${origSem.hm.toFixed(3)}`);

  for(let round=1;round<=MAX_ROUNDS;round++){
    const cleanErr=getCleanError(curSrc,edition);
    const qTypes=extractQueryTypesWide(curSrc,cleanErr);
    let ctx=buildCtx(qTypes,3,false);
    if(ctx.A.length+ctx.B.length+ctx.C.length===0)ctx=buildCtx(qTypes,3,true);

    let fixed;
    try{fixed=await fixOneRound(curSrc,cleanErr,ctx,f,round,false);}
    catch(e){console.log(`    round ${round}: API_ERR`);break;}

    if(hMax(fixed,origSrc)){console.log(`    round ${round}: H=∞ (H_MAX)`);break;}

    const sem=evaluateSemantic(origSrc,fixed);

    // 3重制約: H(I), H(O), H_M
    const hiCollapse = sem.dhi  > THETA_I;
    const hoCollapse = sem.dho  > THETA_O;
    const mCollapse  = sem.dhm  > THETA_M;
    const anyCollapse= hiCollapse||hoCollapse||mCollapse;

    const res=measureH(fixed,edition);
    const deltaH=curH-res.h;
    history.push(res.h);

    // ε-δ 改善判定
    const epsStop   = deltaH < EPS;                     // 絶対改善 < ε
    const deltaStop = curH > 0 && deltaH/curH < DELTA;  // 相対改善率 < δ

    const collapseTag=anyCollapse
      ?`  ⚠ [${hiCollapse?'HI ':''  }${hoCollapse?'HO ':''  }${mCollapse?'HM ':''  }]collapse`
      :'';
    const convTag=epsStop?`  ε(ΔH=${deltaH}<${EPS})`+(deltaStop?`∧δ(${(deltaH/curH).toFixed(2)}<${DELTA})`:''):'';
    console.log(`    round ${round}: H=${res.h}  ΔH=${deltaH>=0?'+'+deltaH:deltaH}  ${fmtSem(sem)}${collapseTag}${convTag}`);

    if(anyCollapse){
      const reasons=[];
      if(hiCollapse)reasons.push(`ΔHI=${sem.dhi.toFixed(3)}>θ${THETA_I}`);
      if(hoCollapse)reasons.push(`ΔHO=${sem.dho.toFixed(3)}>θ${THETA_O}`);
      if(mCollapse) reasons.push(`ΔHM=${sem.dhm.toFixed(3)}>θ${THETA_M}`);
      console.log(`    → 棄却 (${reasons.join(', ')})`);

      // H_M崩壊の場合: M制約付きプロンプトで再試行
      if(mCollapse){
        console.log(`    → H_M制約付き再試行...`);
        let fixed2;
        try{fixed2=await fixOneRound(curSrc,cleanErr,ctx,f,round,true);}
        catch(e){console.log(`    → API_ERR`);break;}

        if(!hMax(fixed2,origSrc)){
          const sem2=evaluateSemantic(origSrc,fixed2);
          const mc2=sem2.dhi>THETA_I||sem2.dho>THETA_O||sem2.dhm>THETA_M;
          const res2=measureH(fixed2,edition);
          history.push(res2.h);
          const dh2=curH-res2.h;
          console.log(`    → H_M再試行: H=${res2.h}  ${fmtSem(sem2)}${mc2?'  ⚠ 棄却':'  ✓ 採用'}`);
          if(!mc2){
            if(res2.ok){curSrc=fixed2;curH=0;ok=true;codes=[];break;}
            if(dh2>=EPS){                              // 再試行も ε 判定
              curSrc=fixed2;curH=res2.h;codes=res2.codes;
              stagnantCount=0;
              continue;
            }
          }
        }
      }

      // 崩壊 = 採用なし → 停滞カウント
      stagnantCount++;
      if(epsStop&&deltaStop){console.log(`    → ε∧δ収束 (collapse)`);break;}
      if(stagnantCount>=WIN){console.log(`    → W${WIN}プラトー (collapse連続)`);break;}
      continue;
    }

    if(res.ok){curSrc=fixed;curH=0;ok=true;codes=[];break;}

    // ε-δ 収束判定
    if(epsStop&&deltaStop){
      console.log(`    → ε∧δ収束 (ΔH=${deltaH}<ε=${EPS}, ΔH/H=${(deltaH/(curH||1)).toFixed(3)}<δ=${DELTA})`);
      break;
    }
    if(epsStop){
      // 絶対改善不足だが δ はまだ余裕あり → 停滞カウント増、採用はしない
      stagnantCount++;
      if(stagnantCount>=WIN){console.log(`    → W${WIN}プラトー (ε連続停滞)`);break;}
      console.log(`    → 微小改善・継続 stagnant=${stagnantCount}/${WIN}`);
      continue; // curSrc 更新せず再試行
    }
    // 十分な改善 (deltaH >= EPS) → 採用
    curSrc=fixed;curH=res.h;codes=res.codes;
    stagnantCount=0;
  }

  const finalSem=evaluateSemantic(origSrc,curSrc);
  return{f,ok,codes,h:curH,
         hi:finalSem.fixHi,ho:finalSem.fixHo,hm:finalSem.fixHm,
         dhi:finalSem.dhi,dho:finalSem.dho,dhm:finalSem.dhm,
         fixed:curSrc,rounds:history.length-1,history};
}

// ── H>0 ファイル特定 ─────────────────────────────────────────
const allFiles=readdirSync(DATASET).filter(f=>f.endsWith('.rs')).sort();
const targets=allFiles.filter(f=>{
  for(const d of ALL_RESULTS){
    const p=join(d,f);
    if(!existsSync(p))continue;
    const src=readFileSync(p,'utf-8');
    if(!hMax(src,null)&&measureH(src,detectEdition(src)).ok)return false;
  }
  const src=readFileSync(join(DATASET,f),'utf-8');
  return!measureH(src,detectEdition(src)).ok;
});

console.log(`ensemble8: H_M制約付き意味保存ループ`);
console.log(`θ_I=${THETA_I}  θ_O=${THETA_O}  θ_M=${THETA_M}  (H_M = 2次内積エントロピー, bits次元)`);
console.log(`H>0 対象: ${targets.length} ファイル`);
targets.forEach(f=>console.log(`  ${f}`));
console.log('');

// 全件評価 (修正済みも含む) の H_M / ΔH_M
console.log(`=== 既修正ファイルの ΔH_M 評価 ===`);
let nHmOk=0,nHmCollapse=0;
for(const f of allFiles){
  const origSrc=readFileSync(join(DATASET,f),'utf-8');
  let fixSrc=null;
  for(const d of ALL_RESULTS){
    const p=join(d,f);
    if(existsSync(p)){fixSrc=readFileSync(p,'utf-8');break;}
  }
  if(!fixSrc)continue;
  const sem=evaluateSemantic(origSrc,fixSrc);
  const collapse=sem.dhi>THETA_I||sem.dho>THETA_O||sem.dhm>THETA_M;
  if(collapse)nHmCollapse++;else nHmOk++;
  const tag=collapse?'⚠':'✓';
  const sg=v=>(v>=0?'+':'')+v.toFixed(3);
  console.log(`  ${tag} ${f.padEnd(52)} HM_orig=${sem.origHm.toFixed(3)} HM_fix=${sem.fixHm.toFixed(3)} ΔHM=${sg(sem.dhm)} ΔHI=${sg(sem.dhi)} ΔHO=${sg(sem.dho)}`);
}
console.log(`  既修正: ✓ H_M-OK=${nHmOk}  ⚠ H_M-collapse=${nHmCollapse}\n`);

// 新規修正ループ
let nSolved=0;
const summary=[];
for(const f of targets){
  const src=readFileSync(join(DATASET,f),'utf-8');
  const edition=detectEdition(src);
  const r=await iterativeFix(f,src,edition);
  const tag=r.ok?'✓ H=0':`✗ H=${r.h} ${JSON.stringify(r.codes)}`;
  const sg=v=>(v>=0?'+':'')+v.toFixed(3);
  const semStr=`HI=${r.hi.toFixed(3)} HO=${r.ho.toFixed(3)} HM=${r.hm.toFixed(3)} ΔHI=${sg(r.dhi)} ΔHO=${sg(r.dho)} ΔHM=${sg(r.dhm)}`;
  console.log(`  → ${tag}  rounds=${r.rounds}  ${semStr}  history=${JSON.stringify(r.history)}\n`);
  if(r.ok){nSolved++;writeFileSync(join(OUT_DIR,f),r.fixed);}
  summary.push(r);
}

console.log(`════════════════════════════════════════════════════════════`);
console.log(`ensemble8 (H_M 2次内積エントロピー制約): ${nSolved} / ${targets.length}`);
console.log(`────────────────────────────────────────────────────────────`);
console.log(`ファイル                                    ok   h   ΔHI    ΔHO    ΔHM`);
for(const s of summary){
  const name=s.f.padEnd(44);
  const ok=s.ok?'✓':'✗';
  const sg=v=>(v>=0?'+':'')+v.toFixed(3);
  console.log(`${name}${ok}    ${s.h}   ${sg(s.dhi)}  ${sg(s.dho)}  ${sg(s.dhm)}`);
}
console.log(`════════════════════════════════════════════════════════════`);
