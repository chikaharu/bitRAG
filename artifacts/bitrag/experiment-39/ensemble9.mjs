#!/usr/bin/env node
/**
 * experiment-39.9: bitRAG 最近傍修正 (LLMなし)
 *
 * 虚構行列 (Gram 行列 M_ij = andCount(v_i,v_j)) が誤った行を特定し、
 * top-k 最近傍 + 前後±2^k 冪 bit スイープで修正内容を検索する。
 *
 * アルゴリズム:
 *   1. コーパス構築: (broken_ctx_bits, fixed_lines, fname, lineNo)
 *      DATASET vs ALL_RESULTS の行ごとの差分から生成
 *   2. 対象ファイルのエラー行を rustc で特定
 *   3. エラー行の前後コンテキストを nibble gram ビットセット化
 *   4. ±2^k 冪 bit スイープ類似度スコアで top-k 取得
 *   5. top-k の fixed_lines でエラー行を置換候補を生成
 *   6. コンパイル (H=0) + H_M 制約チェック → 採用
 */

import { execSync } from 'child_process';
import { readFileSync, writeFileSync, readdirSync, mkdirSync, existsSync } from 'fs';
import { join } from 'path';
import { tmpdir } from 'os';

const DATASET     = '../experiment-38/rust_ui_dataset';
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
  './results/ensemble9',
];
const OUT_DIR  = './results/ensemble9';
const TOP_K    = 5;
const SWEEP_K  = 2;   // ±2^0, ±2^1, ±2^2 = ±1, ±2, ±4
const CTX_HALF = 2;   // 前後±2行コンテキスト
const THETA_I  = 0.5;
const THETA_O  = 0.5;
const THETA_M  = 0.5;
mkdirSync(OUT_DIR, { recursive: true });

// ── nibble / bitset (ensemble8 と共通) ─────────────────────
function nibHex(str, maxBytes=6){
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
function makeGramBits(hex){
  const buf=new Uint32Array(32);
  for(let i=0;i+1<hex.length;i++){
    const g=(parseInt(hex[i],16)<<4)|parseInt(hex[i+1],16);
    const bit=((i%4)<<8)|g; buf[bit>>5]|=1<<(bit&31);
  }
  return buf;
}
function getBit(buf,bit){return(buf[bit>>5]>>(bit&31))&1;}
function andCount(a,b){
  let n=0;
  for(let i=0;i<32;i++){let x=a[i]&b[i];x-=(x>>1)&0x55555555;x=(x&0x33333333)+((x>>2)&0x33333333);n+=(((x+(x>>4))&0x0f0f0f0f)*0x01010101)>>>24;}
  return n;
}
function shannonEntropy(values){
  if(!values.length)return 0;
  const total=values.reduce((s,v)=>s+v,0);
  if(!total)return 0;
  let h=0;
  for(const v of values){if(!v)continue;const p=v/total;h-=p*Math.log2(p);}
  return h;
}

// ── 文字列 → 集約ビットセット ──────────────────────────────
// トークン (空白区切り) の nibble gram を union
function strBits(str){
  const buf=new Uint32Array(32);
  for(const tok of str.split(/\s+/).filter(Boolean)){
    const b=makeGramBits(nibHex(tok,6));
    for(let i=0;i<32;i++) buf[i]|=b[i];
  }
  return buf;
}

// ── ±2^k 冪 bit スイープ類似度スコア ───────────────────────
/**
 * query (broken コンテキスト) の各 set bit について、
 * doc (corpus エントリ) の ±2^k 位置の bit を加算。
 * 重み: 2^(-k) で距離に応じて減衰。
 */
function powerSweepScore(query, doc){
  let score=0;
  for(let b=0;b<1024;b++){
    if(!getBit(query,b)) continue;
    for(let k=0;k<=SWEEP_K;k++){
      const d=1<<k;         // 2^k = 1,2,4
      const w=1/(k+1);      // 重み: 1, 0.5, 0.33
      if(b+d<1024) score+=getBit(doc,b+d)*w;
      if(b-d>=0)   score+=getBit(doc,b-d)*w;
    }
  }
  return score;
}

// ── H(I), H(O), H_M 計算 (ensemble8 と共通) ──────────────
function extractAllTypes(src){
  const noComment=src.replace(/\/\/.*$/mg,'').replace(/\/\*[\s\S]*?\*\//g,'');
  const types=new Set();
  const simple=/\b([A-Z][A-Za-z0-9_]*(?:<[^;{]*>)?)/g;
  let m;
  while((m=simple.exec(noComment)))types.add(m[1].trim());
  const boundRe=/:\s*((?:[\w:<>(), &']+\+?\s*)+)/g;
  while((m=boundRe.exec(noComment))){const t=m[1].trim().replace(/\s*\{.*$/,'');if(t&&t.length<60)types.add(t);}
  return[...types].filter(t=>t.length>=2&&!t.includes('{')&&!t.includes('//'));
}
function measureSemantic(src){
  const types=extractAllTypes(src);
  if(types.length<1)return{hi:0,ho:0,hm:0,n:types.length};
  const bs=types.map(t=>makeGramBits(nibHex(t,6)));
  const inner=[];
  for(let i=0;i<bs.length;i++)
    for(let j=i+1;j<bs.length;j++)
      inner.push(andCount(bs[i],bs[j]));
  const hi=shannonEntropy(inner);
  const freq=new Uint32Array(1024);
  for(const b of bs)for(let bit=0;bit<1024;bit++)if(getBit(b,bit))freq[bit]++;
  const ho=shannonEntropy([...freq]);
  const allInner=[];
  for(let i=0;i<bs.length;i++)
    for(let j=0;j<bs.length;j++)
      allInner.push(andCount(bs[i],bs[j]));
  const hm=shannonEntropy(allInner);
  return{hi,ho,hm,n:types.length};
}
function evaluateSemantic(origSrc,fixedSrc){
  const orig=measureSemantic(origSrc);
  const fixed=measureSemantic(fixedSrc);
  return{
    origHi:orig.hi, origHo:orig.ho, origHm:orig.hm,
    fixHi:fixed.hi, fixHo:fixed.ho, fixHm:fixed.hm,
    dhi:orig.hi-fixed.hi, dho:orig.ho-fixed.ho, dhm:orig.hm-fixed.hm,
  };
}

// ── rustc 計測 ────────────────────────────────────────────
function detectEdition(src){return/edition\s*=\s*"2015"/.test(src)?'2015':'2021';}
function measureH(src,edition){
  const tmp=join(tmpdir(),`e39_${Date.now()}_${Math.random().toString(36).slice(2)}.rs`);
  writeFileSync(tmp,src);
  try{
    execSync(`rustc --edition ${edition} ${tmp} --error-format=json 2>&1`,{stdio:'pipe'});
    return{h:0,ok:true,errorMsg:'',codes:[]};
  }catch(e){
    const out=(e.stdout||e.stderr||'').toString();
    const codes=[...new Set(out.split('\n').map(l=>{try{return JSON.parse(l).code?.code}catch{return null}}).filter(Boolean))];
    const lines=out.split('\n').filter(l=>l.startsWith('error'));
    return{h:lines.length,ok:false,errorMsg:lines.slice(0,5).join('\n'),codes};
  }finally{try{unlinkSync(tmp)}catch{}}
}

// ── エラー行特定 ──────────────────────────────────────────
function getErrorLines(src, edition){
  const tmp=join(tmpdir(),`e39_${Date.now()}.rs`);
  writeFileSync(tmp,src);
  let out='';
  try{
    execSync(`rustc --edition ${edition} ${tmp} --error-format=json 2>&1`,{stdio:'pipe'});
  }catch(e){ out=(e.stdout||e.stderr||'').toString(); }
  try{ unlinkSync(tmp); }catch{}

  const lineNos=new Set();
  for(const line of out.split('\n')){
    try{
      const j=JSON.parse(line);
      if(j.level==='error')
        for(const sp of(j.spans||[]))
          lineNos.add(sp.line_start-1); // 0-indexed
    }catch{}
  }
  return [...lineNos].sort((a,b)=>a-b);
}

// ── コーパス構築 ──────────────────────────────────────────
/**
 * 各 (broken, fixed) ペアの行差分から
 * { brokenBits, fixedLines, brokenCtx, fname, lineNo } を生成
 */
function buildCorpus(allFiles){
  const corpus=[];
  for(const fname of allFiles){
    const bPath=join(DATASET,fname);
    if(!existsSync(bPath)) continue;
    const brokenSrc=readFileSync(bPath,'utf-8');
    const bLines=brokenSrc.split('\n');

    let fixedSrc=null;
    for(const d of ALL_RESULTS){
      const p=join(d,fname);
      if(existsSync(p)){fixedSrc=readFileSync(p,'utf-8');break;}
    }
    if(!fixedSrc) continue;
    const fLines=fixedSrc.split('\n');

    // 変更行を検出
    const maxLen=Math.max(bLines.length,fLines.length);
    let i=0;
    while(i<maxLen){
      if(bLines[i]!==fLines[i]){
        // 変更ブロックの範囲を拡張
        let j=i+1;
        while(j<maxLen&&bLines[j]!==fLines[j]) j++;

        // コンテキスト: 前後 CTX_HALF 行
        const ctxStart=Math.max(0,i-CTX_HALF);
        const ctxEnd  =Math.min(bLines.length-1,j-1+CTX_HALF);
        const brokenCtx=bLines.slice(ctxStart,ctxEnd+1).join('\n');
        const fixedBlock=fLines.slice(i,j);
        const brokenBits=strBits(brokenCtx);

        corpus.push({fname,lineStart:i,lineEnd:j-1,brokenCtx,fixedBlock,brokenBits});
        i=j;
      } else { i++; }
    }
  }
  return corpus;
}

// ── top-k 検索 ────────────────────────────────────────────
function topKSearch(queryBits, corpus, k, excludeFname){
  const scored=corpus
    .filter(e=>e.fname!==excludeFname)
    .map(e=>({...e, score:powerSweepScore(queryBits,e.brokenBits)}));
  scored.sort((a,b)=>b.score-a.score);
  return scored.slice(0,k);
}

// ── パッチ適用 ────────────────────────────────────────────
// 対象ファイルの [lineStart, lineEnd] を fixedBlock で置換
function applyPatch(src, lineStart, lineEnd, fixedBlock){
  const lines=src.split('\n');
  return[...lines.slice(0,lineStart),...fixedBlock,...lines.slice(lineEnd+1)].join('\n');
}

// ── bitRAG 修正 ───────────────────────────────────────────
function bitRagFix(fname, brokenSrc, edition, corpus){
  const errorLineNos=getErrorLines(brokenSrc,edition);
  if(!errorLineNos.length) return{ok:false,reason:'no_error_lines'};

  const bLines=brokenSrc.split('\n');
  const results=[];

  for(const errLine of errorLineNos){
    const ctxStart=Math.max(0,errLine-CTX_HALF);
    const ctxEnd  =Math.min(bLines.length-1,errLine+CTX_HALF);
    const ctx=bLines.slice(ctxStart,ctxEnd+1).join('\n');
    const qBits=strBits(ctx);

    const topK=topKSearch(qBits,corpus,TOP_K,fname);
    console.log(`    errLine=${errLine+1}  top-${TOP_K} scores: ${topK.map(e=>`${e.fname}:${e.lineStart+1}(${e.score.toFixed(1)})`).join(', ')}`);

    for(const cand of topK){
      // errLine を fixedBlock で置換
      const candidate=applyPatch(brokenSrc,errLine,errLine,cand.fixedBlock);
      const res=measureH(candidate,edition);
      const sem=evaluateSemantic(brokenSrc,candidate);
      const collapse=sem.dhi>THETA_I||sem.dho>THETA_O||sem.dhm>THETA_M;
      const sg=v=>(v>=0?'+':'')+v.toFixed(3);
      console.log(`      cand ${cand.fname}:${cand.lineStart+1} H=${res.h} ok=${res.ok} collapse=${collapse} ΔHI=${sg(sem.dhi)} ΔHO=${sg(sem.dho)} ΔHM=${sg(sem.dhm)}`);
      if(res.ok&&!collapse){
        return{ok:true,fixed:candidate,sem,patch:{errLine,cand}};
      }
      results.push({candidate,res,sem,collapse,cand,errLine,score:cand.score});
    }
  }

  // H=0 は達成できなかったが最もHが小さい候補を返す
  const best=results.filter(r=>!r.collapse).sort((a,b)=>a.res.h-b.res.h)[0];
  if(best) return{ok:false,fixed:best.candidate,res:best.res,sem:best.sem};
  return{ok:false,reason:'all_collapse'};
}

// ── メイン ───────────────────────────────────────────────
const allFiles=readdirSync(DATASET).filter(f=>f.endsWith('.rs')).sort();

// コーパス構築
console.log('コーパス構築中...');
const corpus=buildCorpus(allFiles);
console.log(`  エントリ数: ${corpus.length}`);
console.log('');

// 対象ファイル: H_M-collapse かつ H=0 のもの (全修正済みファイルを評価)
console.log('=== H_M 再評価 ===');
const targets=[];
for(const fname of allFiles){
  const brokenSrc=readFileSync(join(DATASET,fname),'utf-8');
  let fixedSrc=null;
  for(const d of ALL_RESULTS){
    const p=join(d,fname);
    if(existsSync(p)){fixedSrc=readFileSync(p,'utf-8');break;}
  }
  if(!fixedSrc){ targets.push({fname,reason:'unfixed'}); continue; }

  const edition=detectEdition(brokenSrc);
  const res=measureH(fixedSrc,edition);
  if(!res.ok){ targets.push({fname,reason:`H=${res.h}`}); continue; }

  const sem=evaluateSemantic(brokenSrc,fixedSrc);
  const collapse=sem.dhi>THETA_I||sem.dho>THETA_O||sem.dhm>THETA_M;
  const sg=v=>(v>=0?'+':'')+v.toFixed(3);
  const tag=collapse?'⚠':'✓';
  console.log(`  ${tag} ${fname.padEnd(52)} ΔHI=${sg(sem.dhi)} ΔHO=${sg(sem.dho)} ΔHM=${sg(sem.dhm)}`);
  if(collapse) targets.push({fname,reason:'hm_collapse',brokenSrc,fixedSrc,sem});
}
console.log('');

const collapseTargets=targets.filter(t=>t.reason==='hm_collapse');
const unfixedTargets =targets.filter(t=>t.reason!=='hm_collapse');
console.log(`H_M-collapse 対象: ${collapseTargets.length} ファイル`);
if(unfixedTargets.length) console.log(`未修正/H>0: ${unfixedTargets.length} ファイル`);
console.log('');

// bitRAG 修正ループ
let nSolved=0;
const summary=[];
for(const {fname,brokenSrc} of collapseTargets){
  const edition=detectEdition(brokenSrc);
  console.log(`${fname}  (H_M-collapse → bitRAG修正)`);
  const r=bitRagFix(fname,brokenSrc,edition,corpus);
  const tag=r.ok?'✓ H=0':'✗';
  const sg=v=>(v>=0?'+':'')+v.toFixed(3);
  if(r.sem){
    const semStr=`ΔHI=${sg(r.sem.dhi)} ΔHO=${sg(r.sem.dho)} ΔHM=${sg(r.sem.dhm)}`;
    console.log(`  → ${tag}  ${semStr}`);
  } else {
    console.log(`  → ${tag}  ${r.reason||''}`);
  }
  console.log('');
  if(r.ok){nSolved++;writeFileSync(join(OUT_DIR,fname),r.fixed);}
  summary.push({fname,...r});
}

console.log(`════════════════════════════════════════════════════════════`);
console.log(`ensemble9 (bitRAG top-${TOP_K}, sweep±2^k k≤${SWEEP_K}): ${nSolved} / ${collapseTargets.length}`);
console.log(`────────────────────────────────────────────────────────────`);
for(const s of summary){
  const ok=s.ok?'✓':'✗';
  const sg=v=>(v>=0?'+':'')+v.toFixed(3);
  const semStr=s.sem?`ΔHI=${sg(s.sem.dhi)} ΔHO=${sg(s.sem.dho)} ΔHM=${sg(s.sem.dhm)}`:'—';
  console.log(`  ${ok} ${s.fname.padEnd(52)} ${semStr}`);
}
console.log(`════════════════════════════════════════════════════════════`);
