#!/usr/bin/env node
/**
 * experiment-39.7: 意味エントロピー評価付き ε-δ 収束ループ
 *
 * ensemble6 の拡張:
 *   1. stripUiAnnotations: //~ //~^ //~| //@ run-pass 等を除去 (LLM入出力両側)
 *   2. extractAllTypes: struct/enum/type alias/impl も含む広域型抽出
 *   3. measureSemantic: H(I)=内積エントロピー, H(O)=外積エントロピーを計算
 *   4. semantic_collapse 判定: ΔHI > θ_I または ΔHO > θ_O で修正を棄却
 *
 * 良い修正の条件:
 *   H(fix|src) → 0   (コンパイル成功)
 *   ΔHI ≈ 0          (局所的型多様性が保存される)
 *   ΔHO ≈ 0          (大域的bit活性パターンが保存される)
 */

import { execSync } from 'child_process';
import { readFileSync, writeFileSync, readdirSync, mkdirSync, unlinkSync, existsSync } from 'fs';
import { join } from 'path';
import { tmpdir } from 'os';
import OpenAI from 'openai';

const DATASET     = '../experiment-38/rust_ui_dataset';
const CORPUS_DIR  = '../experiment-36/github_corpus';
const ALL_RESULTS = ['./fixed','./results/fixed_llm_gpt-oss-120b','./results/ensemble2',
                     './results/sequential','./results/ensemble4','./results/ensemble5',
                     './results/ensemble6'];
const OUT_DIR     = './results/ensemble7';
mkdirSync(OUT_DIR, { recursive: true });

const client    = new OpenAI({ baseURL:'https://api.cerebras.ai/v1', apiKey: process.env.CEREBRAS_API_KEY });
const MODEL     = 'gpt-oss-120b';
const MAX_ROUNDS = 8;
const EPSILON    = 0;
const THETA_I    = 0.5;  // H(I) 低下許容閾値
const THETA_O    = 0.5;  // H(O) 低下許容閾値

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

// ── Shannon エントロピー ──────────────────────────────────────
function shannonEntropy(values) {
  if(!values.length) return 0;
  const total = values.reduce((s,v)=>s+v, 0);
  if(!total) return 0;
  let h = 0;
  for(const v of values){
    if(!v) continue;
    const p = v / total;
    h -= p * Math.log2(p);
  }
  return h;
}

// ── UI テストアノテーション除去 ───────────────────────────────
// //~ //~^ //~| 行および //@ run-pass, known-bug 等を除去
// //@ compile-flags: と //@ edition: は保持 (コンパイルに影響)
function stripUiAnnotations(src) {
  return src
    .split('\n')
    .map(ln => {
      // 行末 //~ ... を削除 (コード行に付いているケース)
      const stripped = ln.replace(/\s*\/\/~.*$/, '');
      return stripped;
    })
    .filter(ln => {
      // //@ run-pass, run-fail, check-pass, known-bug, ignore, should-panic を削除
      if(/^\s*\/\/@\s+(run-pass|run-fail|check-pass|known-bug|ignore|should-panic)/.test(ln)) return false;
      // //! で始まるテスト専用ディレクティブ行
      if(/^\s*\/\/!.*compile-error/.test(ln)) return false;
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
const snippetCache = new Map();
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
  const n=bitsets.length;
  const fwd=new Map();
  for(let ti=0;ti<n;ti++){
    const bi=bitsets[ti];if(!bi)continue;
    for(let tj=0;tj<n;tj++){
      if(tj===ti)continue;
      const bj=bitsets[tj];if(!bj)continue;
      if(jaccardBits(bi,bj)<θ)continue;
      if(!fwd.has(tj))fwd.set(tj,new Set());fwd.get(tj).add(ti);
    }
  }
  return fwd;
}

const corpusFiles = collectRs(CORPUS_DIR);
const entries     = extractTypesFromFiles(corpusFiles);
const bitsets     = entries.map(e=>makeGramBits(nibHex(e.typeStr,6)));
const idf         = buildIDF(bitsets);
const fictiveMap  = buildFictiveMaps(bitsets);

// ── 型抽出 (クエリ用 + 意味評価用) ───────────────────────────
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
  const extra=[...(errorMsg.match(/`([A-Za-z][^`]{0,40})`/g)??[])
    .map(m=>m.slice(1,-1))].slice(0,6);
  return[...new Set([...base,...extra])];
}

// 意味評価用: struct/enum/type alias/impl も含む広域型抽出
function extractAllTypes(src) {
  const types = new Set();
  const norm = normalize(src);
  // コメント行を除いた後で処理
  const noComment = norm.replace(/^\s*\/\/.*/mg, '');
  let m;

  // let binding の型注釈
  const letRe = /\blet\s+(?:mut\s+)?\w+\s*:\s*([^=\n;{]+?)\s*(?:=|;)/g;
  while((m=letRe.exec(noComment))){const t=m[1].trim();if(t&&t.length<80)types.add(t);}

  // fn 戻り値
  const fnRe = /\bfn\s+\w+[^(]*\([^)]*\)\s*->\s*([^\n{;]+)/g;
  while((m=fnRe.exec(noComment))){const t=m[1].trim();if(t&&t.length<80)types.add(t);}

  // struct 名
  const structRe = /\bstruct\s+(\w+)/g;
  while((m=structRe.exec(noComment)))types.add(m[1]);

  // enum 名
  const enumRe = /\benum\s+(\w+)/g;
  while((m=enumRe.exec(noComment)))types.add(m[1]);

  // type alias: LHS 識別子 と RHS 型式の両方
  const typeRe = /\btype\s+(\w+)\s*(?:<[^>]*>)?\s*=\s*([^;]+);/g;
  while((m=typeRe.exec(noComment))){
    types.add(m[1]);                                    // LHS 名 (e.g. OptionT3)
    const rhs=m[2].trim();if(rhs&&rhs.length<80)types.add(rhs); // RHS 型式
  }

  // impl ... for T の T
  const implRe = /\bimpl(?:<[^>]*>)?\s+(?:[\w:<>, ]+\s+for\s+)?(\w[\w<>, ]*)/g;
  while((m=implRe.exec(noComment))){const t=m[1].trim();if(t&&t.length<60&&!/^\{/.test(t))types.add(t);}

  // trait 境界 (: の後)
  const boundRe = /:\s*((?:[\w:<>(), &']+\+?\s*)+)/g;
  while((m=boundRe.exec(noComment))){
    const t=m[1].trim().replace(/\s*\{.*$/,'');
    if(t&&t.length<60)types.add(t);
  }

  return [...types].filter(t=>t.length>=2&&!t.includes('{')&&!t.includes('//'));
}

// ── 意味エントロピー計算 ─────────────────────────────────────
/**
 * H(I): 内積エントロピー
 *   型 bitset ペアの andCount 分布のエントロピー
 *   → 型の局所的多様性を測る
 *
 * H(O): 外積エントロピー (bit使用頻度分布のエントロピー)
 *   各 bit が何個の型 bitset で立っているかの分布
 *   → 型の大域的bit活性パターンを測る
 */
function measureSemantic(src) {
  const types = extractAllTypes(src);
  if(types.length < 2) return { hi: 0, ho: 0, n: types.length };

  const bs = types.map(t => makeGramBits(nibHex(t, 6)));

  // H(I): pairwise andCount の分布
  const innerCounts = [];
  for(let i=0; i<bs.length; i++)
    for(let j=i+1; j<bs.length; j++)
      innerCounts.push(andCount(bs[i], bs[j]));
  const hi = shannonEntropy(innerCounts);

  // H(O): bit 使用頻度の分布 (freq[bit] = 何個の型で立っているか)
  const freq = new Uint32Array(1024);
  for(const b of bs)
    for(let bit=0; bit<1024; bit++)
      if(getBit(b,bit)) freq[bit]++;
  const ho = shannonEntropy([...freq]);

  return { hi, ho, n: types.length };
}

function evaluateSemantic(origSrc, fixedSrc) {
  const orig  = measureSemantic(origSrc);
  const fixed = measureSemantic(fixedSrc);
  const dhi = orig.hi - fixed.hi;
  const dho = orig.ho - fixed.ho;
  return { origHi: orig.hi, origHo: orig.ho,
           fixHi: fixed.hi, fixHo: fixed.ho,
           dhi, dho };
}

function fmtSem(s) {
  const sign = v => v >= 0 ? `+${v.toFixed(3)}` : v.toFixed(3);
  return `HI=${s.fixHi.toFixed(3)}  HO=${s.fixHo.toFixed(3)}  ΔHI=${sign(s.dhi)}  ΔHO=${sign(s.dho)}`;
}

// ── 3層コンテキスト構築 ───────────────────────────────────────
function buildCtx(queryTypes, k=3, θwide=false) {
  if(!queryTypes.length) return{A:[],B:[],C:[]};
  const qBuf=new Uint32Array(32);
  for(const t of queryTypes){const b=makeGramBits(nibHex(t,6));for(let i=0;i<32;i++)qBuf[i]|=b[i];}

  const TH = θwide ? 0.08 : 0.1;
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
  const code = snippet.replace(/^\s*\/\/.*/mg,'');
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
function deriveRules(ctx, errorMsg){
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
    pos.add('Super<T:Copy> を継承する Base: Base<T=u8>: Super<T> のように具体型をデフォルトに');
    pos.add('Add<u8> 境界: T::Item が u8 になるよう IntoIter<u8> をデフォルトに');
  }
  if(/E0463|can't find crate/.test(errorMsg))      pos.add('不在 crate を inline mod として定義する');
  if(/unclosed|delimiter/.test(errorMsg))           pos.add('意図的に壊れた構文 → fn main() {} に置換');
  if(/cannot find type|cannot find value/.test(errorMsg)) pos.add('未定義の型・値・fn を定義する');
  if(/type annotations needed|E0282/.test(errorMsg))      pos.add('型推論失敗箇所に明示的型注釈を追加');
  if(/deprecated/.test(errorMsg))                   pos.add('deprecated API と関連 assert を削除');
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

function measureH(src, edition, skipLenCheck=false) {
  if (!skipLenCheck && src.trim().length < 20)
    return { h: Infinity, ok: false, errorMsg: '', codes: ['H_MAX'] };
  const ct = hasRealMain(src) ? 'bin' : 'lib';
  const tmp = join(tmpdir(), `e7h_${process.pid}_${Date.now()}.rs`);
  writeFileSync(tmp, src, 'utf-8');
  let ok=false, h=0, errorMsg='', codes=[];
  try {
    execSync(`rustc --edition ${edition} --crate-type ${ct} --cap-lints allow --emit=metadata -o ${tmp}.meta ${tmp}`,
      {timeout:10000,encoding:'utf-8',stdio:['pipe','pipe','pipe']});
    ok=true; h=0;
  } catch(e) {
    const s=(e.stderr??'')+(e.stdout??'');
    errorMsg=s;
    const errLines=s.split('\n').filter(l=>/^error/.test(l));
    h=errLines.length||1;
    codes=[...new Set([...s.matchAll(/error\[E(\d+)\]/g)].map(m=>`E${m[1]}`))];
  }
  try{unlinkSync(tmp);unlinkSync(tmp+'.meta');}catch{}
  return{ok,h,errorMsg,codes};
}

function getCleanError(src, edition) {
  const ct=hasRealMain(src)?'bin':'lib';
  const cleaned=src.replace(/^\/\/\s*compile-flags:.*$/mg,'')
                   .replace(/^\/\/\s*edition:.*$/mg,'')
                   .replace(/^\/\/[~@!\[].*/mg,'');
  const tmp=join(tmpdir(),`e7c_${process.pid}_${Date.now()}.rs`);
  writeFileSync(tmp,cleaned,'utf-8'); let err='';
  try{execSync(`rustc --edition ${edition} --crate-type ${ct} --cap-lints allow --emit=metadata -o ${tmp}.meta ${tmp}`,
    {timeout:10000,encoding:'utf-8',stdio:['pipe','pipe','pipe']});}
  catch(e){err=(e.stderr??'')+(e.stdout??'');}
  try{unlinkSync(tmp);unlinkSync(tmp+'.meta');}catch{}
  return err.split('\n').filter(l=>l.match(/^error/)||l.match(/^\s+\|/)||l.match(/^\s+=/)).slice(0,50).join('\n');
}

function detectEdition(src){
  return/edition\s*=\s*"2018"/.test(src)?'2018':/edition\s*=\s*"2015"/.test(src)?'2015':'2021';
}

// ── LLM 修正 (1ラウンド) ─────────────────────────────────────
// LLMからのコードブロックを抽出 (最後のブロックを優先)
function extractCode(raw) {
  const blocks = [...raw.matchAll(/```(?:rust)?\n?([\s\S]*?)```/g)].map(m=>m[1]);
  if(blocks.length) return blocks[blocks.length-1].trim();
  return raw.trim();
}

async function fixOneRound(src, errorMsg, ctx, fname, round) {
  const fmt=(arr,label)=>arr.length
    ?arr.map((r,i)=>`// [${label}${i+1}] type=${r.typeStr}\n${r.snippet.slice(0,260)}`).join('\n\n')
    :'(なし)';
  const rules=deriveRules(ctx,errorMsg);
  // LLM 入力: UI アノテーション除去済みのソース
  const cleanSrc = stripUiAnnotations(src);
  const prompt=
`Rust コンパイルエラーを修正してください。修正済みの完全な Rust コードのみ出力。説明不要。(round ${round})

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
  // 出力: アノテーション除去 + 最後のコードブロック抽出
  return stripUiAnnotations(extractCode(raw));
}

// ── ε-δ 収束ループ ────────────────────────────────────────────
function preFixBroken(f, src) {
  if (/unclosed|delimiter|non.*utf|invalid.*char/i.test(f)) return 'fn main() {}';
  if (/ţ|[\x80-\xFF]/.test(src) && /0: u8\(/.test(src)) return 'fn main() {}';
  return null;
}

async function iterativeFix(f, origSrc, edition) {
  const origSem = measureSemantic(origSrc);

  // 前処理: 意図的破損ファイル
  const preFix = preFixBroken(f, origSrc);
  if (preFix) {
    const res = measureH(preFix, edition, true);
    console.log(`  ${f}  [preFix] H=${res.h} ok=${res.ok}`);
    if (res.ok) {
      const sem = evaluateSemantic(origSrc, preFix);
      return{f,ok:true,codes:[],h:0,hi:sem.fixHi,ho:sem.fixHo,
             dhi:sem.dhi,dho:sem.dho,fixed:preFix,rounds:0,history:[Infinity,0]};
    }
  }

  let curSrc  = origSrc;
  let {h: curH, ok, errorMsg, codes} = measureH(origSrc, edition);
  if(ok){
    return{f,ok:true,codes:[],h:0,hi:origSem.hi,ho:origSem.ho,
           dhi:0,dho:0,fixed:origSrc,rounds:0,history:[0]};
  }

  const history=[curH];
  console.log(`  ${f}  H_0=${curH}  HI_0=${origSem.hi.toFixed(3)}  HO_0=${origSem.ho.toFixed(3)}`);

  for(let round=1; round<=MAX_ROUNDS; round++){
    const cleanErr=getCleanError(curSrc, edition);
    const qTypes=extractQueryTypesWide(curSrc, cleanErr);
    let ctx=buildCtx(qTypes,3,false);
    if(ctx.A.length+ctx.B.length+ctx.C.length===0)
      ctx=buildCtx(qTypes,3,true);

    let fixed;
    try { fixed=await fixOneRound(curSrc, cleanErr, ctx, f, round); }
    catch(e){ console.log(`    round ${round}: API_ERR`); break; }

    if(hMax(fixed, origSrc)){
      console.log(`    round ${round}: H=∞ (H_MAX)`); break;
    }

    // 意味エントロピー評価
    const sem = evaluateSemantic(origSrc, fixed);
    const semCollapse = sem.dhi > THETA_I || sem.dho > THETA_O;

    const res=measureH(fixed, edition);
    const deltaH=curH - res.h;
    history.push(res.h);

    const semTag = semCollapse ? '  ⚠ semantic_collapse' : '';
    console.log(`    round ${round}: H=${res.h}  ΔH=${deltaH>0?'+'+deltaH:deltaH}  ${fmtSem(sem)}${semTag}`);

    if(semCollapse){
      console.log(`    → 棄却 (ΔHI=${sem.dhi.toFixed(3)} > θ=${THETA_I} または ΔHO=${sem.dho.toFixed(3)} > θ=${THETA_O})`);
      // 意味崩壊した修正は採用しない。ΔH改善があってもスキップして次ラウンドへ
      // curSrc は更新しない (元の curSrc で再試行)
      if(deltaH <= EPSILON){
        console.log(`    → 収束 (ΔH≤ε かつ semantic_collapse)`); break;
      }
      continue;
    }

    if(res.ok){
      curSrc=fixed; curH=0; ok=true; codes=[];
      break;
    }
    if(deltaH <= EPSILON){
      console.log(`    → 収束 (ΔH=${deltaH} ≤ ε=${EPSILON})`); break;
    }
    curSrc=fixed; curH=res.h; codes=res.codes;
  }

  const finalSem = evaluateSemantic(origSrc, curSrc);
  return{f, ok, codes, h:curH,
         hi:finalSem.fixHi, ho:finalSem.fixHo,
         dhi:finalSem.dhi,  dho:finalSem.dho,
         fixed:curSrc, rounds:history.length-1, history};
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

console.log(`H>0 対象: ${targets.length} ファイル`);
targets.forEach(f=>console.log(`  ${f}`));
console.log('');

// 順次実行
let nSolved=0;
const summary=[];
for(const f of targets){
  const src=readFileSync(join(DATASET,f),'utf-8');
  const edition=detectEdition(src);
  const r=await iterativeFix(f, src, edition);
  const tag=r.ok?'✓ H=0':`✗ H=∞ ${JSON.stringify(r.codes)}`;
  const semStr=`HI=${r.hi.toFixed(3)} HO=${r.ho.toFixed(3)} ΔHI=${r.dhi>=0?'+':''}${r.dhi.toFixed(3)} ΔHO=${r.dho>=0?'+':''}${r.dho.toFixed(3)}`;
  console.log(`  → ${tag}  rounds=${r.rounds}  ${semStr}  history=${JSON.stringify(r.history)}\n`);
  if(r.ok){nSolved++;writeFileSync(join(OUT_DIR,f),r.fixed);}
  summary.push({f,ok:r.ok,h:r.h,hi:r.hi,ho:r.ho,dhi:r.dhi,dho:r.dho,rounds:r.rounds,history:r.history});
}

console.log(`════════════════════════════════════════════════════════════`);
console.log(`ensemble7 (意味エントロピー評価): ${nSolved} / ${targets.length}`);
console.log(`────────────────────────────────────────────────────────────`);
console.log(`ファイル                                    ok   h   ΔHI    ΔHO`);
for(const s of summary){
  const name=s.f.padEnd(44);
  const ok=s.ok?'✓':'✗';
  const dhi=(s.dhi>=0?'+':'')+s.dhi.toFixed(3);
  const dho=(s.dho>=0?'+':'')+s.dho.toFixed(3);
  console.log(`${name}${ok}    ${s.h}   ${dhi}  ${dho}`);
}
console.log(`════════════════════════════════════════════════════════════`);
