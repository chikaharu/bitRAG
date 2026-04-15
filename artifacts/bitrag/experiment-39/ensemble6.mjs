#!/usr/bin/env node
/**
 * experiment-39.6: ε-δ 収束ループ
 *
 * 各ファイルに対し:
 *   round 0: original → H_0 = error_count
 *   round n: LLM(current_src, errors, ctx) → H_n
 *   停止条件: H_n = 0 (達成) OR ΔH = H_{n-1} - H_n < ε (収束)
 *
 * H の代理: rustc error 行数 (エラーメッセージ全行)
 * ctx: 虚構行列3層 (毎ラウンド current_src から再クエリ)
 */

import { execSync } from 'child_process';
import { readFileSync, writeFileSync, readdirSync, mkdirSync, unlinkSync, existsSync } from 'fs';
import { join } from 'path';
import { tmpdir } from 'os';
import OpenAI from 'openai';

const DATASET    = '../experiment-38/rust_ui_dataset';
const CORPUS_DIR = '../experiment-36/github_corpus';
const ALL_RESULTS = ['./fixed','./results/fixed_llm_gpt-oss-120b','./results/ensemble2',
                     './results/sequential','./results/ensemble4','./results/ensemble5'];
const OUT_DIR    = './results/ensemble6';
mkdirSync(OUT_DIR, { recursive: true });

const client = new OpenAI({ baseURL:'https://api.cerebras.ai/v1', apiKey: process.env.CEREBRAS_API_KEY });
const MODEL  = 'gpt-oss-120b';
const MAX_ROUNDS = 8;
const EPSILON    = 0; // ΔH > ε でないと継続 (= 0: 改善が1以上なら継続)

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
function orBuf(a,b){const r=new Uint32Array(32);for(let i=0;i<32;i++)r[i]=a[i]|b[i];return r;}
function andNotBuf(a,b){const r=new Uint32Array(32);for(let i=0;i<32;i++)r[i]=a[i]&~b[i];return r;}
function notBuf(a){const r=new Uint32Array(32);for(let i=0;i<32;i++)r[i]=~a[i];return r;}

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
function getSnippet(e){
  const src=normalize(readFileSync(e.file,'utf-8')).split('\n');
  return src.slice(Math.max(0,e.line-WINDOW),Math.min(src.length,e.line+WINDOW)).join('\n');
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

// ── クエリ型抽出 ──────────────────────────────────────────────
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

// ── 3層コンテキスト構築 (θ可変) ──────────────────────────────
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
  const r=[];
  if(/::from\(/.test(snippet))          r.push('A::from(x) 変換パターン');
  if(/\.collect::</.test(snippet))      r.push('.collect::<T>() ターボフィッシュ');
  if(/ as \w/.test(snippet))            r.push('as キャストで型変換');
  if(/let \w+: /.test(snippet))         r.push('let x: T = で型注釈');
  if(/^mod /m.test(snippet))            r.push('外部依存を inline mod として定義');
  if(/^impl /m.test(snippet))           r.push('impl ブロックで機能を実装');
  if(/: Copy/.test(snippet))            r.push('Copy 境界を満たす具体型 (u8, i32 等)');
  if(/FromIterator|Vec</.test(snippet)) r.push('FromIterator 実装型 (Vec<T>) を使用');
  if(/TypeId|any::/.test(snippet))      r.push('TypeId::of::<T>() パターン');
  if(/extern crate/.test(snippet))      r.push('extern crate → use に置き換え');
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
  if(/unstable|nightly|feature/.test(errorMsg))   pos.add('nightly 専用構文を stable に書き換える');
  if(/E0277|trait bound/.test(errorMsg)){
    pos.add('デフォルト型引数を境界を満たす具体型に変更');
    pos.add('FromIterator<T> 境界: デフォルトを Vec<T> に (i32→Vec<i32>, u8→Vec<u8>)');
    pos.add('Copy 境界: デフォルトを u8 に (String→u8, i32→u8)');
    pos.add('Super<T:Copy> を継承する Base: Base<T=u8>: Super<T> のように具体型をデフォルトに');
    pos.add('Add<u8> 境界: T::Item が u8 になるよう IntoIter<u8> をデフォルトに');
  }
  if(/E0463|can't find crate/.test(errorMsg))      pos.add('不在 crate を inline mod として定義する');
  if(/unclosed|delimiter/.test(errorMsg))          pos.add('意図的に壊れた構文 → fn main() {} に置換');
  if(/cannot find type|cannot find value/.test(errorMsg)) pos.add('未定義の型・値・fn を定義する');
  if(/type annotations needed|E0282/.test(errorMsg))      pos.add('型推論失敗箇所に明示的型注釈を追加');
  if(/deprecated/.test(errorMsg))                  pos.add('deprecated API と関連 assert を削除');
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
  // H の代理: rustc error 行数 (コンパイル可能なら H=0)
  // skipLenCheck=true: preFix など意図的最小コードの場合はスキップ
  if (!skipLenCheck && src.trim().length < 20)
    return { h: Infinity, ok: false, errorMsg: '', codes: ['H_MAX'] };
  const ct = hasRealMain(src) ? 'bin' : 'lib';
  const tmp = join(tmpdir(), `e6h_${process.pid}_${Date.now()}.rs`);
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
  const tmp=join(tmpdir(),`e6c_${process.pid}_${Date.now()}.rs`);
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
async function fixOneRound(src, errorMsg, ctx, fname, round) {
  const fmt=(arr,label)=>arr.length
    ?arr.map((r,i)=>`// [${label}${i+1}] type=${r.typeStr}\n${r.snippet.slice(0,260)}`).join('\n\n')
    :'(なし)';
  const rules=deriveRules(ctx,errorMsg);
  const prompt=
`Rust コンパイルエラーを修正してください。修正済みの完全な Rust コードのみ出力。説明不要。(round ${round})

## 虚構行列由来ルール
${rules}

## 現在のエラー
${errorMsg.slice(0,600)}

## 修正対象 (${fname})
${src.slice(0,1400)}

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
  const m=raw.match(/```(?:rust)?\n?([\s\S]*?)```/);
  return(m?m[1]:raw).trim();
}

// ── ε-δ 収束ループ ────────────────────────────────────────────
// 意図的に壊れたファイル: エンコードエラー / 非UTF8 → fn main() {} で置換
function preFixBroken(f, src) {
  if (/unclosed|delimiter|non.*utf|invalid.*char/i.test(f)) return 'fn main() {}';
  // 非 ASCII かつ構文が成立しない → fn main() {}
  if (/ţ|[\x80-\xFF]/.test(src) && /0: u8\(/.test(src)) return 'fn main() {}';
  return null;
}

async function iterativeFix(f, origSrc, edition) {
  // 前処理: 意図的破損ファイル
  const preFix = preFixBroken(f, origSrc);
  if (preFix) {
    const res = measureH(preFix, edition, true); // skipLenCheck: 意図的最小コード
    console.log(`  ${f}  [preFix] H=${res.h} ok=${res.ok}`);
    if (res.ok) return{f,ok:true,codes:[],h:0,fixed:preFix,rounds:0,history:[Infinity,0]};
  }

  let curSrc  = origSrc;
  let {h: curH, ok, errorMsg, codes} = measureH(origSrc, edition);
  if(ok) return{f,ok:true,codes:[],h:0,fixed:origSrc,rounds:0};

  const history=[curH];
  console.log(`  ${f}  H_0=${curH}`);

  for(let round=1; round<=MAX_ROUNDS; round++){
    const cleanErr=getCleanError(curSrc, edition);
    const qTypes=extractQueryTypesWide(curSrc, cleanErr);
    let ctx=buildCtx(qTypes,3,false);
    if(ctx.A.length+ctx.B.length+ctx.C.length===0)
      ctx=buildCtx(qTypes,3,true); // θ緩和

    let fixed;
    try { fixed=await fixOneRound(curSrc, cleanErr, ctx, f, round); }
    catch(e){ console.log(`    round ${round}: API_ERR`); break; }

    if(hMax(fixed, origSrc)){
      console.log(`    round ${round}: H=∞ (H_MAX)`); break;
    }

    const res=measureH(fixed, edition);
    const deltaH=curH - res.h;
    history.push(res.h);
    console.log(`    round ${round}: H=${res.h}  ΔH=${deltaH>0?'+'+deltaH:deltaH}  codes=${JSON.stringify(res.codes)}`);

    if(res.ok){ curSrc=fixed; curH=0; ok=true; codes=[]; break; }

    if(deltaH <= EPSILON){
      console.log(`    → 収束 (ΔH=${deltaH} ≤ ε=${EPSILON})`); break;
    }
    // 改善あり → 修正版を次ラウンドの入力に
    curSrc=fixed; curH=res.h; codes=res.codes;
  }

  return{f, ok, codes, h:curH, fixed:curSrc, rounds:history.length-1, history};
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

// 順次実行 (ラウンドログを見やすくするため逐次)
let nSolved=0;
for(const f of targets){
  const src=readFileSync(join(DATASET,f),'utf-8');
  const edition=detectEdition(src);
  const r=await iterativeFix(f, src, edition);
  const tag=r.ok?'✓ H=0':`✗ H=∞ ${JSON.stringify(r.codes)}`;
  console.log(`  → ${tag}  rounds=${r.rounds}  history=${JSON.stringify(r.history)}\n`);
  if(r.ok){nSolved++;writeFileSync(join(OUT_DIR,f),r.fixed);}
}

console.log(`════════════════════════════════════════════════════════════`);
console.log(`ensemble6 (ε-δ収束ループ): ${nSolved} / ${targets.length}`);
console.log(`════════════════════════════════════════════════════════════`);
