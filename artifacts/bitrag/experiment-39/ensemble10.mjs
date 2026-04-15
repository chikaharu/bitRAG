#!/usr/bin/env node
/**
 * experiment-39.10: 勾配降下法 – popcount + Shift 最適化版
 *
 * 損失関数: L = α·H(compile) + β·H(fix_types | broken_types)
 *   H(fix|broken) = H_M(fix∪broken) − H_M(broken)   [条件付きエントロピー]
 *
 * フーリエ連続化 → shift+popcount で整数近似:
 *   FourierSim(q,d) ≈ ShiftSim(q,d) = Σ_s w_s · popcount(q & shiftBuf(d, s))
 *   カーネル K(b,b') = Σ_s w_s · [b'−b ≡ s (mod B)] ≈ cos/sin 展開の窓関数近似
 *
 * 連続勾配 (precomputed, 整数):
 *   g(b) = ∂ShiftSim/∂bit_b(q) = Σ_s w_s · getBit(shift(target, −s), b)
 *        = [Σ_s w_s · shiftBuf(target, −s)][b]    ← 量子化して整数配列
 *   delta(edit) = ShiftSim(editBits, target) − ShiftSim(origBits, target)
 *              = Σ_s w_s · [andCount(editBits, shifted_s) − andCount(origBits, shifted_s)]
 *   → uint32 × 32 演算のみ (Fourier版の ~17× 高速)
 */

import { execSync } from 'child_process';
import { readFileSync, writeFileSync, readdirSync, mkdirSync, existsSync, unlinkSync } from 'fs';
import { join } from 'path';
import { tmpdir } from 'os';

// ── 定数 ──────────────────────────────────────────────────
const DATASET     = '../experiment-38/rust_ui_dataset';
const ALL_RESULTS = [
  './fixed', './fixed_llm',
  './results/fixed_llm_gpt-oss-120b', './results/fixed_llm_qwen-3-235b',
  './results/ensemble', './results/ensemble2', './results/sequential',
  './results/ensemble4', './results/ensemble5', './results/ensemble6',
  './results/ensemble7', './results/ensemble8', './results/ensemble9',
];
const OUT_DIR     = './results/ensemble10';
const ALPHA       = 10.0;
const BETA        = 1.0;
const THETA_M     = 0.5;
const MAX_STEPS   = 30;
const TOP_K       = 8;
const TOP_COMPILE = 8;
mkdirSync(OUT_DIR, { recursive: true });

// ── シフトカーネル (フーリエ窓関数近似) ──────────────────
// s: ビット位置シフト量, w: 重み (距離に反比例)
const SHIFTS  = [0, 1,-1, 2,-2, 4,-4, 8,-8, 16,-16, 32,-32, 64,-64];
const WEIGHTS = [3, 2, 2,  1.5,1.5, 1,1, 0.5,0.5, 0.25,0.25, 0.125,0.125, 0.0625,0.0625];
const B = 1024; // nibble gram ビット空間サイズ

// ── nibble gram / bitset ──────────────────────────────────
function nibHex(str, maxBytes=6){
  const bytes=[];
  for(let i=0;i<str.length&&bytes.length<maxBytes;i++){
    const c=str.charCodeAt(i);
    if(c<0x80) bytes.push(c);
    else if(c<0x800){bytes.push(0xC0|(c>>6));bytes.push(0x80|(c&0x3F));}
    else{bytes.push(0xE0|(c>>12));bytes.push(0x80|((c>>6)&0x3F));bytes.push(0x80|(c&0x3F));}
  }
  while(bytes.length<maxBytes) bytes.push(0);
  return bytes.slice(0,maxBytes).map(b=>b.toString(16).padStart(2,'0')).join('');
}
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
function andCount(a,b){
  let n=0;
  for(let i=0;i<32;i++){let x=a[i]&b[i];x-=(x>>1)&0x55555555;x=(x&0x33333333)+((x>>2)&0x33333333);n+=(((x+(x>>4))&0x0f0f0f0f)*0x01010101)>>>24;}
  return n;
}
function shannonEntropy(values){
  if(!values.length) return 0;
  const total=values.reduce((s,v)=>s+v,0);
  if(!total) return 0;
  let h=0;
  for(const v of values){if(!v)continue;const p=v/total;h-=p*Math.log2(p);}
  return h;
}

// ── 循環ビットシフト shiftBuf(buf, s) ────────────────────
// B=1024bit = 32 uint32。s>0: 左方向へ s bit シフト (循環)
function shiftBuf(buf, rawS){
  const s=((rawS%B)+B)%B;
  if(s===0) return new Uint32Array(buf);
  const wSh = (s>>5);        // word shift
  const bSh = (s&31);        // bit shift within word
  const result=new Uint32Array(32);
  if(bSh===0){
    for(let i=0;i<32;i++) result[i]=buf[(i-wSh+32)%32];
  } else {
    for(let i=0;i<32;i++){
      const lo=(i-wSh+32)%32;
      const hi=(i-wSh-1+32)%32;
      result[i]=(buf[lo]<<bSh)|(buf[hi]>>>(32-bSh));
    }
  }
  return result;
}

// ── ShiftSim: popcount+shift ベース類似度 ─────────────────
// ShiftSim(q,d) = Σ_s w_s · popcount(q & shiftBuf(d,s))
// ≈ FourierSim の窓関数近似
function shiftSim(q, d){
  let score=0;
  for(let i=0;i<SHIFTS.length;i++){
    score+=WEIGHTS[i]*andCount(q, shiftBuf(d, SHIFTS[i]));
  }
  return score;
}

// ── 事前計算: シフト済みターゲット ────────────────────────
// preShiftedTargets[i] = shiftBuf(target, SHIFTS[i])
// → gradStep 内で再利用してコンパイル前の delta 計算を高速化
function preShift(target){
  return SHIFTS.map(s=>shiftBuf(target, s));
}

// delta(editBits, origBits, shiftedTargets)
// = ShiftSim(editBits, target) − ShiftSim(origBits, target)
// = Σ_i w_i · [andCount(edit, shifted_i) − andCount(orig, shifted_i)]
function shiftDelta(editBits, origBits, shiftedTargets){
  let d=0;
  for(let i=0;i<SHIFTS.length;i++){
    d+=WEIGHTS[i]*(andCount(editBits,shiftedTargets[i])-andCount(origBits,shiftedTargets[i]));
  }
  return d;
}

// ── 文字列 → 集約ビットセット ─────────────────────────────
function strBits(str){
  const buf=new Uint32Array(32);
  for(const tok of str.split(/\s+/).filter(Boolean)){
    const b=makeGramBits(nibHex(tok,6));
    for(let i=0;i<32;i++) buf[i]|=b[i];
  }
  return buf;
}

// ── 型抽出 ───────────────────────────────────────────────
function extractAllTypes(src){
  const noComment=src.replace(/\/\/.*$/mg,'').replace(/\/\*[\s\S]*?\*\//g,'');
  const types=new Set();
  const re=/\b([A-Z][A-Za-z0-9_]*(?:<[^;{]*>)?)/g;
  let m;
  while((m=re.exec(noComment))) types.add(m[1].trim());
  const boundRe=/:\s*((?:[\w:<>(), &']+\+?\s*)+)/g;
  while((m=boundRe.exec(noComment))){const t=m[1].trim().replace(/\s*\{.*$/,'');if(t&&t.length<60)types.add(t);}
  return[...types].filter(t=>t.length>=2&&!t.includes('{')&&!t.includes('//'));
}
function gramH(types){
  if(!types.length) return 0;
  const bs=types.map(t=>makeGramBits(nibHex(t,6)));
  const vals=[];
  for(let i=0;i<bs.length;i++) for(let j=0;j<bs.length;j++) vals.push(andCount(bs[i],bs[j]));
  return shannonEntropy(vals);
}

// ── 条件付きエントロピー H(fix|broken) ───────────────────
function conditionalHM(brokenSrc, fixedSrc){
  const bt=extractAllTypes(brokenSrc);
  const ft=extractAllTypes(fixedSrc);
  const joint=[...new Set([...bt,...ft])];
  return Math.max(0, gramH(joint)-gramH(bt));
}

// ── コンパイル計測 ────────────────────────────────────────
function detectEdition(src){return/edition\s*=\s*"2015"/.test(src)?'2015':'2021';}
function compile(src, edition){
  const tmp=join(tmpdir(),`e39_${Date.now()}_${Math.random().toString(36).slice(2)}.rs`);
  writeFileSync(tmp,src);
  let ok=false, h=0, spans=[];
  try{
    execSync(`rustc --edition ${edition} ${tmp} --error-format=json 2>&1`,{stdio:'pipe'});
    ok=true;
  }catch(e){
    const out=(e.stdout||e.stderr||'').toString();
    for(const line of out.split('\n')){
      try{
        const j=JSON.parse(line);
        if(j.level==='error'){
          h++;
          for(const sp of(j.spans||[]))
            spans.push({text:sp.text?.[0]?.text??'',line:sp.line_start-1,col:sp.column_start-1});
        }
      }catch{}
    }
  }finally{try{unlinkSync(tmp)}catch{}}
  return{ok,h,spans};
}

// ── 損失関数 L = α·H(compile) + β·H(fix|broken) ─────────
function lossL(h, condH){ return ALPHA*h + BETA*condH; }

// ── 1文字編集 ────────────────────────────────────────────
const ID_CHARS='abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789_';
const OPS     ='<>()[]{}&|,;:\'"!?+-*/=. ';
const CHARS   =ID_CHARS+OPS;
function oneEdits(tok){
  const edits=new Set();
  for(let i=0;i<tok.length;i++){
    for(const c of CHARS){ edits.add(tok.slice(0,i)+c+tok.slice(i+1)); edits.add(tok.slice(0,i)+c+tok.slice(i)); }
    edits.add(tok.slice(0,i)+tok.slice(i+1));
  }
  for(const c of CHARS) edits.add(tok+c);
  edits.delete(tok);
  return [...edits];
}

function popcount32(x){
  x-=(x>>>1)&0x55555555;
  x=(x&0x33333333)+((x>>>2)&0x33333333);
  return (((x+(x>>>4))&0x0f0f0f0f)*0x01010101)>>>24;
}

function tokenBits(tok){
  return makeGramBits(nibHex(tok,6));
}

function batchTokenUpdates(tok, targetBits){
  const origBits=tokenBits(tok);
  const scored=[];
  for(const edited of oneEdits(tok)){
    if(edited.length>tok.length+4||edited.length<1) continue;
    const editBits=tokenBits(edited);
    let delta=0;
    for(let i=0;i<32;i++){
      delta+=popcount32(editBits[i]&targetBits[i])-popcount32(origBits[i]&targetBits[i]);
    }
    if(delta>0) scored.push({edited, delta});
  }
  scored.sort((a,b)=>b.delta-a.delta);
  return scored;
}

// ── 1ステップ勾配降下 (popcount+shift 最適化) ─────────────
/**
 * 1) target の preShift を計算 (各シフト済みビット列をキャッシュ)
 * 2) エラー行トークンをまとめて走査し、bit更新量を popcount で一括評価
 * 3) 上位 TOP_COMPILE のみコンパイル + L 評価
 */
function gradStep(src, errSpans, brokenSrc, edition, target){
  const lines=src.split('\n');
  const shiftedTgt=preShift(target);
  const targetBits=shiftedTgt[0];

  const lineSet=errSpans.length
    ? [...new Set(errSpans.map(sp=>sp.line).filter(l=>l>=0&&l<lines.length))]
    : [...Array(Math.min(lines.length,15)).keys()];

  const preCandidates=[];
  for(const li of lineSet){
    const tokRe=/[A-Za-z_][A-Za-z0-9_]*(?:::[A-Za-z_][A-Za-z0-9_]*)*|\S/g;
    let m;
    while((m=tokRe.exec(lines[li]))){
      const tok=m[0];
      for(const {edited, delta} of batchTokenUpdates(tok, targetBits)){
        preCandidates.push({li, col:m.index, tok, edited, delta});
      }
    }
  }

  // delta 降順ソート → 上位 TOP_COMPILE のみコンパイル
  preCandidates.sort((a,b)=>b.delta-a.delta);

  let bestSrc=null, bestL=Infinity, bestH=0, bestCondH=0, bestDesc='';
  for(const {li,col,tok,edited,delta} of preCandidates.slice(0,TOP_COMPILE)){
    const newLine=lines[li].slice(0,col)+edited+lines[li].slice(col+tok.length);
    const newSrc=[...lines.slice(0,li),newLine,...lines.slice(li+1)].join('\n');
    const {ok,h}=compile(newSrc,edition);
    const condH=conditionalHM(brokenSrc,newSrc);
    const l=lossL(h,condH);
    if(l<bestL){bestL=l;bestH=h;bestCondH=condH;bestSrc=newSrc;
      bestDesc=`${tok}→${edited}@L${li+1} δ=${delta.toFixed(1)} L=${l.toFixed(3)}`;}
  }
  return{newSrc:bestSrc, newL:bestL, bestH, bestCondH, desc:bestDesc};
}

// ── メイン修正ループ ──────────────────────────────────────
async function gdFix(fname, brokenSrc, corpus, reason){
  const edition=detectEdition(brokenSrc);

  // 出発点:
  //   condH_collapse → 既存修正 (H=0 維持; condH↓を目指す)
  //   H>0            → brokenSrc   (コンパイル修正優先)
  let curSrc=brokenSrc;
  if(reason==='condH_collapse'){
    for(const d of ALL_RESULTS){const p=join(d,fname);if(existsSync(p)){curSrc=readFileSync(p,'utf-8');break;}}
  }

  let {ok,h,spans}=compile(curSrc,edition);
  let condH=conditionalHM(brokenSrc,curSrc);
  let curL=lossL(h,condH);

  // 勾配ターゲット:
  //   condH_collapse → brokenSrc ビット (元の型空間へ)
  //   H>0            → corpus top-K ShiftSim 重心
  const qBits=strBits(curSrc);
  let target;
  if(reason==='condH_collapse'){
    target=strBits(brokenSrc);
  } else {
    const scored=corpus
      .filter(e=>e.fname!==fname)
      .map(e=>({...e, score:shiftSim(qBits,e.bits)}))
      .sort((a,b)=>b.score-a.score)
      .slice(0,TOP_K);
    // 重心: top-K ビットの OR (union)
    target=new Uint32Array(32);
    for(const e of scored) for(let i=0;i<32;i++) target[i]|=e.bits[i];
  }

  const sg=v=>(v>=0?'+':'')+v.toFixed(3);
  console.log(`  初期: H=${h} condH=${condH.toFixed(3)} L=${curL.toFixed(3)}`);

  let step=0;
  while(step<MAX_STEPS && curL>1e-9){
    step++;
    const {newSrc,newL,bestH,bestCondH,desc}=gradStep(curSrc,spans,brokenSrc,edition,target);
    if(!newSrc){
      console.log(`  step ${step}: 候補なし → 停止`);
      break;
    }
    if(newL>=curL-1e-9){
      console.log(`  step ${step}: L改善なし (${newL.toFixed(3)} >= ${curL.toFixed(3)}) → 停止`);
      break;
    }
    curSrc=newSrc; curL=newL;
    const cr=compile(curSrc,edition);
    h=cr.h; spans=cr.spans; ok=cr.ok;
    condH=conditionalHM(brokenSrc,curSrc);
    console.log(`  step ${step}: ${desc}  H=${h} condH=${condH.toFixed(3)} L=${curL.toFixed(3)}`);
    if(ok && condH<=THETA_M) break;
  }

  return{ok,h,condH,src:curSrc,steps:step};
}

// ── コーパス構築 ──────────────────────────────────────────
function buildCorpus(allFiles){
  const corpus=[];
  for(const fname of allFiles){
    for(const d of ALL_RESULTS){
      const p=join(d,fname);
      if(existsSync(p)){
        const src=readFileSync(p,'utf-8');
        corpus.push({fname,bits:strBits(src)});
        break;
      }
    }
  }
  return corpus;
}

// ── 評価 & 対象選定 ──────────────────────────────────────
const allFiles=readdirSync(DATASET).filter(f=>f.endsWith('.rs')).sort();
console.log('コーパス構築中...');
const corpus=buildCorpus(allFiles);
console.log(`  ${corpus.length}件\n`);

console.log('=== H(fix|broken) 評価 ===');
const targets=[];
for(const fname of allFiles){
  const brokenSrc=readFileSync(join(DATASET,fname),'utf-8');
  let fixedSrc=null;
  for(const d of ALL_RESULTS){const p=join(d,fname);if(existsSync(p)){fixedSrc=readFileSync(p,'utf-8');break;}}
  const edition=detectEdition(brokenSrc);
  const {ok,h}=fixedSrc?compile(fixedSrc,edition):{ok:false,h:99};
  const condH=fixedSrc?conditionalHM(brokenSrc,fixedSrc):999;
  if(!fixedSrc||!ok||condH>THETA_M){
    const tag=(!fixedSrc||!ok)?'✗':'⚠';
    console.log(`  ${tag} ${fname.padEnd(52)} H=${h} condH=${condH.toFixed(3)}`);
    targets.push({fname,brokenSrc,reason:(!fixedSrc||!ok)?'H>0':'condH_collapse'});
  } else {
    console.log(`  ✓ ${fname.padEnd(52)} H=${h} condH=${condH.toFixed(3)}`);
  }
}
console.log(`\n対象: ${targets.length}件\n`);

// ── 勾配降下修正 ──────────────────────────────────────────
let nSolved=0;
const summary=[];
for(const {fname,brokenSrc,reason} of targets){
  console.log(`────── ${fname} (${reason}) ──────`);
  const r=await gdFix(fname,brokenSrc,corpus,reason);
  const tag=(r.ok&&r.condH<=THETA_M)?'✓':'✗';
  console.log(`  → ${tag} H=${r.h} condH=${r.condH.toFixed(3)} (${r.steps}ステップ)\n`);
  if(r.ok&&r.condH<=THETA_M){nSolved++;writeFileSync(join(OUT_DIR,fname),r.src);}
  summary.push({fname,tag,r,reason});
}

console.log(`════════════════════════════════════════════════════════════`);
console.log(`ensemble10 [popcount+shift GD, L=H(fix|broken)]: ${nSolved} / ${targets.length}`);
console.log(`────────────────────────────────────────────────────────────`);
for(const {fname,tag,r,reason} of summary)
  console.log(`  ${tag} ${fname.padEnd(52)} H=${r.h} condH=${r.condH.toFixed(3)} (${r.steps}step) [${reason}]`);
console.log(`════════════════════════════════════════════════════════════`);
