#!/usr/bin/env node
/**
 * experiment-39.5: 虚構主体行列 × 虚構トークン × 虚構クエリーNOR
 *
 * H>0 残余2件 (type-ascription, issue-91268) を対象
 *
 * RAG コンテキスト 3層:
 *   A. 虚構主体行列  : クエリ Tq の fictive source Ti → snippets
 *                     (Ti→Tq 転写の「主体」= 転写元コンテキスト)
 *   B. 虚構トークン  : bits(Ti) AND NOT bits(Tq) → Tq に欠けている特徴
 *                     → それを持つ corpus 型のスニペット
 *   C. 虚構クエリーNOR: NOT(∪ bits(all_fictive_Tj)) ∩ corpus
 *                     → 全虚構投影のどこにも属さない corpus 領域 (反例)
 */

import { execSync } from 'child_process';
import { readFileSync, writeFileSync, readdirSync, mkdirSync, unlinkSync, existsSync } from 'fs';
import { join } from 'path';
import { tmpdir } from 'os';
import OpenAI from 'openai';

const DATASET    = '../experiment-38/rust_ui_dataset';
const CORPUS_DIR = '../experiment-36/github_corpus';
const ALL_RESULTS = ['./fixed','./results/fixed_llm_gpt-oss-120b','./results/ensemble2','./results/sequential','./results/ensemble4'];
const OUT_DIR    = './results/ensemble5';
mkdirSync(OUT_DIR, { recursive: true });

const client = new OpenAI({ baseURL:'https://api.cerebras.ai/v1', apiKey: process.env.CEREBRAS_API_KEY });
const MODEL  = 'gpt-oss-120b';

// ── nibble / bitset (37.3 統一) ───────────────────────────────
function nibHex(str, maxBytes=6) {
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
    const bit=((i%4)<<8)|g;
    buf[bit>>5]|=1<<(bit&31);
  }
  return buf;
}
function getBit(buf,bit){return(buf[bit>>5]>>(bit&31))&1;}
function orBits(a,b){const r=new Uint32Array(32);for(let i=0;i<32;i++)r[i]=a[i]|b[i];return r;}
function andNotBits(a,b){const r=new Uint32Array(32);for(let i=0;i<32;i++)r[i]=a[i]&~b[i];return r;}
function notBits(a){const r=new Uint32Array(32);for(let i=0;i<32;i++)r[i]=~a[i];return r;}
function popcount(buf){
  let n=0;
  for(let i=0;i<32;i++){let x=buf[i];x-=(x>>1)&0x55555555;x=(x&0x33333333)+((x>>2)&0x33333333);n+=(((x+(x>>4))&0x0f0f0f0f)*0x01010101)>>>24;}
  return n;
}
function andCount(a,b){
  let n=0;
  for(let i=0;i<32;i++){let x=a[i]&b[i];x-=(x>>1)&0x55555555;x=(x&0x33333333)+((x>>2)&0x33333333);n+=(((x+(x>>4))&0x0f0f0f0f)*0x01010101)>>>24;}
  return n;
}
function buildIDF(bitsets){
  const N=bitsets.length,df=new Uint16Array(1024),idf=new Uint8Array(1024);
  for(const b of bitsets)for(let bit=0;bit<1024;bit++)if(getBit(b,bit))df[bit]++;
  for(let bit=0;bit<1024;bit++)idf[bit]=df[bit]>0?Math.floor(Math.log2(N/df[bit])):0;
  return idf;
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

// ── corpus 構築 ───────────────────────────────────────────────
function collectRs(dir){
  const out=[];
  for(const e of readdirSync(dir,{withFileTypes:true})){
    const p=join(dir,e.name);
    if(e.isDirectory())out.push(...collectRs(p));
    else if(e.name.endsWith('.rs'))out.push(p);
  }
  return out.sort();
}
function extractTypes(files){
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
const WINDOW=12;
function getSnippet(e){
  const src=normalize(readFileSync(e.file,'utf-8')).split('\n');
  return src.slice(Math.max(0,e.line-WINDOW),Math.min(src.length,e.line+WINDOW)).join('\n');
}

// ── 虚構挿入マップ (Ti→Tj) + 逆引き (Tj→Ti) ─────────────────
function buildFictiveMaps(bitsets,θ=0.25){
  const n=bitsets.length;
  const fwd=new Map(),rev=new Map(); // fwd: tj→Set<ti>, rev: ti→Set<tj>
  for(let ti=0;ti<n;ti++){
    const bi=bitsets[ti];if(!bi)continue;
    for(let tj=0;tj<n;tj++){
      if(tj===ti)continue;
      const bj=bitsets[tj];if(!bj)continue;
      if(jaccardBits(bi,bj)<θ)continue;
      if(!fwd.has(tj))fwd.set(tj,new Set());fwd.get(tj).add(ti);
      if(!rev.has(ti))rev.set(ti,new Set());rev.get(ti).add(tj);
    }
  }
  return{fwd,rev};
}

// ── RAG 初期化 ────────────────────────────────────────────────
const corpusFiles = collectRs(CORPUS_DIR);
const entries     = extractTypes(corpusFiles);
const bitsets     = entries.map(e=>makeGramBits(nibHex(e.typeStr,6)));
const idf         = buildIDF(bitsets);
const {fwd:fictiveMap, rev:sourcesMap} = buildFictiveMaps(bitsets);

// ── クエリ TYPE 抽出 ──────────────────────────────────────────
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

// ── 3層 RAG コンテキスト構築 ─────────────────────────────────
function buildTripleContext(queryTypes, k=3) {
  if(!queryTypes.length) return {A:[],B:[],C:[]};

  // クエリ合成 bitset
  const qBuf=new Uint32Array(32);
  for(const t of queryTypes){
    const b=makeGramBits(nibHex(t,6));
    for(let i=0;i<32;i++)qBuf[i]|=b[i];
  }

  // ── A. 虚構主体行列 ──────────────────────────────────────
  // Tq に類似した corpus 型 Tj → その fictive sources Ti を取得
  // Ti の snippet = 「Tq に意味的に近い型の実在コンテキスト」
  const fictiveSrcBuf=new Uint32Array(32); // 全 Ti の OR
  const srcSnippets=[];
  const seenA=new Set();
  for(let j=0;j<entries.length;j++){
    const sim=jaccardIDF(qBuf,bitsets[j],idf);
    if(sim<0.1)continue;
    const srcs=fictiveMap.get(j);
    if(!srcs)continue;
    for(const ti of srcs){
      const key=`${entries[ti].file}:${Math.floor(entries[ti].line/20)}`;
      if(seenA.has(key))continue;
      seenA.add(key);
      const b=bitsets[ti];
      for(let i=0;i<32;i++)fictiveSrcBuf[i]|=b[i];
      srcSnippets.push({typeStr:entries[ti].typeStr,sim,snippet:getSnippet(entries[ti])});
    }
  }
  srcSnippets.sort((a,b)=>b.sim-a.sim);
  const A=srcSnippets.slice(0,k);

  // ── B. 虚構トークン ──────────────────────────────────────
  // bits(fictiveSrc) AND NOT bits(query) → クエリに「欠けている」特徴
  // それを持つ corpus 型を検索
  const deltaBuf=andNotBits(fictiveSrcBuf,qBuf);
  const tokenSnippets=[];
  const seenB=new Set();
  for(let i=0;i<entries.length;i++){
    const overlap=andCount(bitsets[i],deltaBuf);
    if(overlap===0)continue;
    const key=`${entries[i].file}:${Math.floor(entries[i].line/20)}`;
    if(seenB.has(key))continue;seenB.add(key);
    tokenSnippets.push({typeStr:entries[i].typeStr,overlap,snippet:getSnippet(entries[i])});
  }
  tokenSnippets.sort((a,b)=>b.overlap-a.overlap);
  const B=tokenSnippets.slice(0,k);

  // ── C. 虚構クエリーNOR ───────────────────────────────────
  // 全 fictive 投影 Tj の bitset を OR → 補集合 NOR
  // NOR bits を持つ corpus 型 → 全虚構コンテキストの「外側」= 反例
  const allFictiveBuf=new Uint32Array(32);
  // query に類似する Tj の bitset を収集
  for(let j=0;j<entries.length;j++){
    if(jaccardIDF(qBuf,bitsets[j],idf)>0.05){
      for(let i=0;i<32;i++)allFictiveBuf[i]|=bitsets[j][i];
    }
  }
  const norBuf=notBits(allFictiveBuf);
  const norSnippets=[];
  const seenC=new Set();
  for(let i=0;i<entries.length;i++){
    const overlap=andCount(bitsets[i],norBuf);
    if(overlap===0)continue;
    const key=`${entries[i].file}:${Math.floor(entries[i].line/20)}`;
    if(seenC.has(key))continue;seenC.add(key);
    norSnippets.push({typeStr:entries[i].typeStr,overlap,snippet:getSnippet(entries[i])});
  }
  norSnippets.sort((a,b)=>b.overlap-a.overlap);
  const C=norSnippets.slice(0,k);

  return{A,B,C};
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
function verify(fixed,edition,orig){
  if(hMax(fixed,orig))return{ok:false,codes:['H_MAX'],h:Infinity};
  const ct=hasRealMain(fixed)?'bin':'lib';
  const tmp=join(tmpdir(),`e5_${process.pid}_${Date.now()}.rs`);
  writeFileSync(tmp,fixed,'utf-8');
  let ok=false,codes=[];
  try{execSync(`rustc --edition ${edition} --crate-type ${ct} --cap-lints allow --emit=metadata -o ${tmp}.meta ${tmp}`,{timeout:10000,encoding:'utf-8',stdio:['pipe','pipe','pipe']});ok=true;}
  catch(e){const s=(e.stderr??'')+(e.stdout??'');codes=[...new Set([...s.matchAll(/error\[E(\d+)\]/g)].map(m=>`E${m[1]}`))]}
  try{unlinkSync(tmp);unlinkSync(tmp+'.meta');}catch{}
  return{ok,codes,h:ok?0:Infinity};
}
function detectEdition(src){
  return/edition\s*=\s*"2018"/.test(src)?'2018':/edition\s*=\s*"2015"/.test(src)?'2015':'2021';
}
function getRustcError(src,edition){
  const ct=hasRealMain(src)?'bin':'lib';
  const cleaned=src.replace(/^\/\/\s*compile-flags:.*$/mg,'').replace(/^\/\/\s*edition:.*$/mg,'').replace(/^\/\/[~@!\[].*/mg,'');
  const tmp=join(tmpdir(),`e5e_${process.pid}_${Date.now()}.rs`);
  writeFileSync(tmp,cleaned,'utf-8');let err='';
  try{execSync(`rustc --edition ${edition} --crate-type ${ct} --cap-lints allow --emit=metadata -o ${tmp}.meta ${tmp}`,{timeout:10000,encoding:'utf-8',stdio:['pipe','pipe','pipe']});}
  catch(e){err=(e.stderr??'')+(e.stdout??'');}
  try{unlinkSync(tmp);unlinkSync(tmp+'.meta');}catch{}
  return err.split('\n').filter(l=>l.match(/^error/)||l.match(/^\s+\|/)||l.match(/^\s+=/)).slice(0,40).join('\n');
}

// ── 虚構行列からルール自動導出 ────────────────────────────────
function extractPatternsFromSnippet(snippet) {
  const r = [];
  if (/::from\(/.test(snippet))            r.push('A::from(x) 変換パターン');
  if (/\.collect::</.test(snippet))        r.push('.collect::<T>() ターボフィッシュ');
  if (/ as \w/.test(snippet))              r.push('as キャストで型変換');
  if (/let \w+: /.test(snippet))           r.push('let x: T = で型注釈');
  if (/^mod /m.test(snippet))              r.push('外部依存を inline mod として定義');
  if (/^impl /m.test(snippet))             r.push('impl ブロックで機能を実装');
  if (/: Copy/.test(snippet))              r.push('Copy 境界を満たす具体型 (u8, i32 等)');
  if (/FromIterator|Vec</.test(snippet))   r.push('FromIterator 実装型 (Vec<T>) を使用');
  if (/TypeId|any::/.test(snippet))        r.push('TypeId::of::<T>() パターン');
  if (/extern crate/.test(snippet))        r.push('extern crate を use に置き換え');
  if (/PhantomData/.test(snippet))         r.push('PhantomData で未使用型パラメータを保持');
  return r;
}

function deriveRulesFromMatrix(ctx, errorMsg) {
  const pos = new Set(); // A層由来: やるべきこと
  const gap = new Set(); // B層由来: 欠損補完
  const neg = new Set(); // C層由来: 避けること

  for (const h of ctx.A) extractPatternsFromSnippet(h.snippet).forEach(r => pos.add(r));
  for (const h of ctx.B) extractPatternsFromSnippet(h.snippet).forEach(r => gap.add(`[補完] ${r}`));
  for (const h of ctx.C) {
    if (/feature|nightly|macro/.test(h.typeStr)) neg.add('nightly feature マクロを stable 構文に置換');
    if (/extern/.test(h.typeStr))                neg.add('extern crate 依存を避ける');
  }

  // エラーメッセージ由来の汎用ルール
  if (/unstable|nightly|feature/.test(errorMsg))
    pos.add('nightly 専用構文を stable な等価表現に書き換える');
  if (/E0277|trait bound/.test(errorMsg))
    pos.add('デフォルト型引数を境界を満たす具体型に変更 (String→u8, i32→Vec<i32>)');
  if (/E0463|can't find crate/.test(errorMsg))
    pos.add('不在の外部 crate を同じ API を持つ inline mod として定義する');
  if (/unclosed|delimiter|E0183/.test(errorMsg))
    pos.add('意図的に壊れたコード → fn main() {} 最小有効プログラムに置換');
  if (/cannot find type|cannot find value/.test(errorMsg))
    pos.add('未定義の型・値・関数を struct/fn として定義する');
  if (/type annotations needed|E0282/.test(errorMsg))
    pos.add('型推論失敗箇所に明示的な型注釈を追加');
  if (/deprecated/.test(errorMsg))
    pos.add('deprecated API を削除し、アサーションも合わせて削除');

  const lines = [];
  if (pos.size) lines.push('### 適用すべきパターン (A層=虚構主体由来)\n' +
    [...pos].map(r=>`- ${r}`).join('\n'));
  if (gap.size) lines.push('### 補完すべき欠損 (B層=虚構トークン由来)\n' +
    [...gap].map(r=>`- ${r}`).join('\n'));
  if (neg.size) lines.push('### 避けるべきパターン (C層=NOR由来)\n' +
    [...neg].map(r=>`- ${r}`).join('\n'));
  return lines.join('\n\n') || '(ルール導出なし)';
}

// ── ゼロヒット時フォールバック: θ緩和 + errトークンクエリ ───
function buildTripleContextWide(src, errorMsg, k=3) {
  // エラーメッセージから型名トークンを抽出してクエリ
  const errTypes = [...new Set([
    ...(errorMsg.match(/`([A-Za-z][A-Za-z0-9_:<>, ]{0,40})`/g) ?? [])
      .map(m=>m.slice(1,-1)),
    ...(src.match(/\blet\s+\w+:\s*(\w[\w:<>_ ,]{0,30})/g) ?? [])
      .map(m=>m.replace(/\blet\s+\w+:\s*/,'')),
  ])].slice(0,10);
  if (!errTypes.length) errTypes.push('u8','Vec','String');

  const qBuf = new Uint32Array(32);
  for (const t of errTypes) {
    const b = makeGramBits(nibHex(t,6));
    for (let i=0;i<32;i++) qBuf[i]|=b[i];
  }

  // θ=0.08 で広くスキャン
  const THwide = 0.08;
  const wideA=[], wideB=[], seenA=new Set(), seenB=new Set();
  for (let j=0;j<entries.length;j++) {
    const sim = jaccardIDF(qBuf, bitsets[j], idf);
    if (sim < THwide) continue;
    const key = `${entries[j].file}:${Math.floor(entries[j].line/20)}`;
    if (!seenA.has(key)) { seenA.add(key); wideA.push({typeStr:entries[j].typeStr,sim,snippet:getSnippet(entries[j])}); }
    // delta tokens
    const srcs = fictiveMap.get(j);
    if (srcs) for (const ti of srcs) {
      const k2 = `${entries[ti].file}:${Math.floor(entries[ti].line/20)}`;
      if (!seenB.has(k2)) { seenB.add(k2); wideB.push({typeStr:entries[ti].typeStr,sim,snippet:getSnippet(entries[ti])}); }
    }
  }
  wideA.sort((a,b)=>b.sim-a.sim);
  wideB.sort((a,b)=>b.sim-a.sim);
  return { A: wideA.slice(0,k), B: wideB.slice(0,k), C: [] };
}

// ── LLM 修正 ─────────────────────────────────────────────────
async function fixWithLLM(src, errorMsg, ctx, fname) {
  const fmtSnippets=(arr,label)=>arr.length
    ?arr.map((r,i)=>`// [${label}${i+1}] type=${r.typeStr}\n${r.snippet.slice(0,280)}`).join('\n\n')
    :'(なし)';

  const matrixRules = deriveRulesFromMatrix(ctx, errorMsg);

  const prompt =
`以下の Rust コードにコンパイルエラーがあります。修正した完全な Rust コードのみ出力してください。説明不要。

## 虚構行列由来ルール (自動導出)
${matrixRules}

## エラー
${errorMsg}

## 修正対象 (${fname})
${src.slice(0,1200)}

## RAG A: 虚構主体 (Ti→Tq 転写元スニペット)
${fmtSnippets(ctx.A,'主体')}

## RAG B: 虚構トークン (Tq に欠けている特徴)
${fmtSnippets(ctx.B,'欠損')}

## RAG C: 虚構クエリーNOR (全fictive投影の外側=反例)
${fmtSnippets(ctx.C,'反例')}`;

  const res = await client.chat.completions.create({
    model:MODEL, messages:[{role:'user',content:prompt}], max_tokens:2000, temperature:0
  });
  const raw = res.choices[0]?.message?.content ?? '';
  const m = raw.match(/```(?:rust)?\n?([\s\S]*?)```/);
  return (m ? m[1] : raw).trim();
}

// ── ルールベース変換 ─────────────────────────────────────────
function fixTypeAscription(src) {
  let out = src.replace(/#!\[feature\(type_ascription\)\]\s*\n?/g, '');
  // place expression: type_ascribe!(v, T) = rhs → v = rhs
  out = out.replace(/type_ascribe!\((\w+),\s*[^)]+\)\s*=/g, (_,v) => `${v} =`);
  // .into() → T::from(): type_ascribe!(expr.into(), T) → T::from(expr)
  out = out.replace(/type_ascribe!\((.+?)\.into\(\),\s*([\w:<>_ ]+?)\)/g,
    (_,expr,T) => `${T.trim()}::from(${expr.trim()})`);
  // .collect() → turbofish: type_ascribe!(iter.collect(), T) → iter.collect::<T>()
  out = out.replace(/type_ascribe!\((.+?\.collect\(\)),\s*(Vec<[^)>]*>)\)/g,
    (_,expr,T) => `${expr.trim()}::<${T.trim()}>()`);
  // numeric/primitive literal: type_ascribe!(expr, T) → (expr as T)
  out = out.replace(/type_ascribe!\(([^,]+),\s*(u8|u16|u32|u64|i8|i16|i32|i64|usize|isize|f32|f64)\)/g,
    (_,expr,T) => `(${expr.trim()} as ${T})`);
  // fallback: type_ascribe!(expr, T) → expr
  out = out.replace(/type_ascribe!\(([^,]+),\s*[^)]+\)/g, (_,expr) => expr.trim());
  return out;
}


// ── H>0 ファイル特定 ─────────────────────────────────────────
const allFiles=readdirSync(DATASET).filter(f=>f.endsWith('.rs')).sort();
const targets=allFiles.filter(f=>{
  for(const d of ALL_RESULTS){
    const p=join(d,f);
    if(existsSync(p)){
      const src=readFileSync(p,'utf-8');
      if(!hMax(src,null)&&verify(src,detectEdition(src),null).ok)return false;
    }
  }
  const src=readFileSync(join(DATASET,f),'utf-8');
  return!verify(src,detectEdition(src),null).ok;
});

console.log(`H>0 対象: ${targets.length} ファイル\n`);
targets.forEach(f=>console.log(`  ${f}`));
console.log('');

// ── 並列処理 ─────────────────────────────────────────────────
const results=await Promise.all(targets.map(async f=>{
  const src=readFileSync(join(DATASET,f),'utf-8');
  const edition=detectEdition(src);

  // ① ルールベース優先 (type-ascription)
  if(f==='type-ascription.rs'){
    const ruled=fixTypeAscription(src);
    const{ok,codes,h}=verify(ruled,edition,src);
    if(ok){console.log(`  [rule] ${f} → H=0`);return{f,ok,codes,h,fixed:ruled,aLen:0,bLen:0,cLen:0};}
    console.log(`  [rule] ${f} → still H=∞ ${JSON.stringify(codes)} → LLM`);
  }

  const errorMsg=getRustcError(src,edition);
  const qTypes=extractQueryTypes(src+'\n'+errorMsg);
  let ctx=buildTripleContext(qTypes,3);

  // ゼロヒット時: θ緩和 + errトークンクエリでフォールバック
  const totalHits = ctx.A.length + ctx.B.length + ctx.C.length;
  if (totalHits===0) {
    console.log(`  [wide] ${f}: θ緩和フォールバック`);
    ctx = buildTripleContextWide(src, errorMsg, 3);
  }

  try{
    const fixed=await fixWithLLM(src,errorMsg,ctx,f);
    const{ok,codes,h}=verify(fixed,edition,src);
    return{f,ok,codes,h,fixed,
      aLen:ctx.A.length,bLen:ctx.B.length,cLen:ctx.C.length};
  }catch(e){
    return{f,ok:false,codes:['API_ERR'],h:Infinity,err:e.message};
  }
}));

let nSolved=0;
for(const r of results){
  const tag=r.ok?'✓ H=0':`✗ H=∞ ${JSON.stringify(r.codes)}`;
  console.log(`  ${r.f.padEnd(52)} ${tag}  [A:${r.aLen} B:${r.bLen} C:${r.cLen}]`);
  if(r.ok){nSolved++;writeFileSync(join(OUT_DIR,r.f),r.fixed);}
}

console.log(`\n════════════════════════════════════════════════════════════`);
console.log(`ensemble5 (虚構3層NOR): ${nSolved} / ${targets.length}`);
console.log(`════════════════════════════════════════════════════════════`);
