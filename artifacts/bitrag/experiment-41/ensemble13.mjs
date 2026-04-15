#!/usr/bin/env node
/**
 * experiment-41 / ensemble13: GF(2) ガウス消去法による bit フリップ型修正
 *
 * 損失関数: L = α·H(compile) + β·H(fix|broken)
 *
 * アルゴリズム:
 *   flip_1 = bits(fix) & ~bits(broken)   ← fix の余剰 1-bit (フリップして 0 へ)
 *   flip_0 = bits(broken) & ~bits(fix)   ← fix の欠損 0-bit (フリップして 1 へ)
 *
 *   GF(2) ガウス消去:
 *     basis = corpus の型トークン bit ベクトル群
 *     Gauss(flip_1, basis) → fix から除去すべき型トークンを選択
 *     Gauss(flip_0, basis) → fix へ追加すべき型トークンを選択
 *   → 除去型 → 追加型 の置換ペアとして type-subst ステップに渡す
 *
 *   H>0 case: refFix を target にして flip を計算
 *   condH case: brokenSrc を target にして flip を計算
 */

import { execSync } from 'child_process';
import { readFileSync, writeFileSync, readdirSync, mkdirSync, existsSync, unlinkSync } from 'fs';
import { join, dirname } from 'path';
import { tmpdir } from 'os';
import { fileURLToPath } from 'url';

const __dir   = dirname(fileURLToPath(import.meta.url));
const E39     = join(__dir, '../experiment-39');
const DATASET = join(__dir, '../experiment-38/rust_ui_dataset');
const ALL_RESULTS = [
  'fixed','fixed_llm',
  'results/fixed_llm_gpt-oss-120b','results/fixed_llm_qwen-3-235b',
  'results/ensemble','results/ensemble2','results/sequential',
  'results/ensemble4','results/ensemble5','results/ensemble6',
  'results/ensemble7','results/ensemble8','results/ensemble9',
  'results/ensemble10',
].map(d => join(E39, d));

const OUT_DIR   = join(__dir, 'results/ensemble13');
const ALPHA     = 10.0;
const BETA      = 1.0;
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
function p32(x) {
  x -= (x>>>1)&0x55555555; x=(x&0x33333333)+((x>>>2)&0x33333333);
  return (((x+(x>>>4))&0x0f0f0f0f)*0x01010101)>>>24;
}
function popcount(buf) { let n=0; for(let i=0;i<32;i++) n+=p32(buf[i]); return n; }

// union bits of all tokens in a source string
function srcBits(src) {
  const buf = new Uint32Array(32);
  for (const tok of src.split(/\s+/).filter(Boolean)) {
    const b = tokBits(tok); for (let i=0;i<32;i++) buf[i]|=b[i];
  }
  return buf;
}

// ── GF(2) ガウス消去法 ───────────────────────────────────────────────────────
/**
 * target (Uint32Array 32): フリップしたいビット列
 * basis:  [{token:string, bits:Uint32Array}]
 *
 * 返り値: { selected: string[], residual: Uint32Array }
 *   selected  = target を最大カバーするために選んだトークン列
 *   residual  = カバーできなかった残余 (all-zero なら完全分解)
 *
 * 計算量: O(1024 × |basis|) — 1024 bit, 各 basis で行消去
 */
function gaussGF2(target, basis) {
  const tgt  = Uint32Array.from(target);
  // rows: 各 basis のコピー + 選択フラグ
  const rows = basis.map(({token, bits}) => ({
    token,
    bits: Uint32Array.from(bits),
  }));

  const selected = [];
  // pivot: bit 0..1023 を列とした行階段形
  const used = new Uint8Array(1024); // pivot 済み列

  for (let col = 0; col < 1024; col++) {
    const word = col>>5, mask = 1<<(col&31);
    // この列が立っている行を探す
    const pi = rows.findIndex(r => (r.bits[word] & mask) !== 0);
    if (pi < 0) continue;

    const pivot = rows.splice(pi, 1)[0];
    used[col] = 1;

    // target にこの列が立っていれば pivot を XOR 合算 → 選択
    if (tgt[word] & mask) {
      for (let i=0;i<32;i++) tgt[i] ^= pivot.bits[i];
      selected.push(pivot.token);
    }

    // 他の行からこの列を消去
    for (const r of rows) {
      if (r.bits[word] & mask) {
        for (let i=0;i<32;i++) r.bits[i] ^= pivot.bits[i];
      }
    }
  }

  return { selected, residual: tgt };
}

// ── 型抽出 / エントロピー ─────────────────────────────────────────────────────
function extractTypeMap(src) {
  const nc = src.replace(/\/\/.*$/mg,'').replace(/\/\*[\s\S]*?\*\//g,'');
  const m = new Map(); let r;
  const re = /\b([A-Z][A-Za-z0-9_]{1,40})\b/g;
  while ((r=re.exec(nc))) m.set(r[1],(m.get(r[1])||0)+1);
  return m;
}
function shannonH(vals) {
  const tot=vals.reduce((s,v)=>s+v,0); if(!tot) return 0;
  let h=0; for(const v of vals){if(!v)continue;const p=v/tot;h-=p*Math.log2(p);}return h;
}
function andCount(a,b){let n=0;for(let i=0;i<32;i++){let x=a[i]&b[i];x-=(x>>>1)&0x55555555;x=(x&0x33333333)+((x>>>2)&0x33333333);n+=(((x+(x>>>4))&0x0f0f0f0f)*0x01010101)>>>24;}return n;}
function gramH(types){
  if(!types.length)return 0;
  const bs=types.map(t=>tokBits(t));
  const v=[];for(let i=0;i<bs.length;i++)for(let j=0;j<bs.length;j++)v.push(andCount(bs[i],bs[j]));
  return shannonH(v);
}
function condH(brokenSrc, fixedSrc) {
  const bt=[...extractTypeMap(brokenSrc).keys()];
  const ft=[...extractTypeMap(fixedSrc).keys()];
  const joint=[...new Set([...bt,...ft])];
  return Math.max(0,gramH(joint)-gramH(bt));
}
function Lfn(h,ch){return ALPHA*h+BETA*ch;}

// ── コンパイル ────────────────────────────────────────────────────────────────
function edition(src){return/edition\s*=\s*"2015"/.test(src)?'2015':'2021';}
function compile(src,ed){
  const tmp=join(tmpdir(),`e41g_${Date.now()}_${Math.random().toString(36).slice(2)}.rs`);
  writeFileSync(tmp,src);let ok=false,h=0,spans=[];
  try{execSync(`rustc --edition ${ed} ${tmp} --error-format=json 2>&1`,{stdio:'pipe'});ok=true;}
  catch(e){
    const out=(e.stdout||e.stderr||'').toString();
    for(const line of out.split('\n')){
      try{const j=JSON.parse(line);if(j.level==='error'){h++;for(const sp of(j.spans||[]))spans.push({line:sp.line_start-1});}}catch{}
    }
  }finally{try{unlinkSync(tmp);}catch{}}
  return{ok,h,spans};
}

// ── Gauss-driven 型置換ステップ ──────────────────────────────────────────────
/**
 * curSrc  : 現在のソース
 * tgtSrc  : 目標ソース (refFix or brokenSrc)
 * corpus  : [{token,bits}] — 候補 basis
 *
 * 手順:
 *   1. flip_1 = srcBits(cur) & ~srcBits(tgt)  ← cur の余剰 1-bit
 *   2. flip_0 = srcBits(tgt) & ~srcBits(cur)  ← cur の欠損 0-bit
 *   3. Gauss(flip_1, cur_type_basis) → 除去すべき cur 型
 *   4. Gauss(flip_0, tgt_type_basis) → 追加すべき tgt 型
 *   5. ペアリング → 置換候補 (remove→add) をコンパイル評価
 */
function gaussStep(curSrc, tgtSrc, ed, corpus, curL) {
  const fixBits    = srcBits(curSrc);
  const brokenBits = srcBits(tgtSrc);

  // 1/0 フリップマスク
  const flip1 = new Uint32Array(32); for(let i=0;i<32;i++) flip1[i]=fixBits[i]&~brokenBits[i];
  const flip0 = new Uint32Array(32); for(let i=0;i<32;i++) flip0[i]=brokenBits[i]&~fixBits[i];

  const pc1=popcount(flip1), pc0=popcount(flip0);
  if(pc1+pc0===0) return null;

  // basis: cur の型と target の型 + corpus
  const curTypes = [...extractTypeMap(curSrc).keys()].map(t=>({token:t,bits:tokBits(t)}));
  const tgtTypes = [...extractTypeMap(tgtSrc).keys()].map(t=>({token:t,bits:tokBits(t)}));
  const allBasis = [...tgtTypes, ...corpus];

  // Gauss で各フリップ方向を分解
  const g1 = gaussGF2(flip1, curTypes);   // cur から除去する型
  const g0 = gaussGF2(flip0, allBasis);   // tgt/corpus から追加する型

  // 置換ペアを生成: 除去型 → 追加型 の全組み合わせを試す
  const removeCands = g1.selected.length ? g1.selected : [null];
  const addCands    = g0.selected.length ? g0.selected : [null];

  let best=null, bestL=curL;
  const tried=new Set();

  for(const rem of removeCands) {
    for(const add of addCands) {
      if(rem===add) continue;
      const key=`${rem}→${add}`;
      if(tried.has(key)) continue; tried.add(key);

      let ns = curSrc;
      if(rem) ns = ns.replace(new RegExp(`\\b${rem}\\b`,'g'), add||'');
      else if(add) ns = ns; // add only: skip if can't locate
      if(ns===curSrc&&!add) continue;

      const {ok,h,spans}=compile(ns,ed);
      const ch=condH(tgtSrc,ns);
      const l=Lfn(h,ch);
      if(l<bestL){bestL=l;best={src:ns,h,spans,ch,l,from:rem||'?',to:add||'(del)'};}
    }
  }

  // Gauss で選ばれなかった場合: 残余ビットが最小の単体置換もフォールバックで試す
  if(!best){
    const sorted = curTypes
      .map(({token,bits})=>({token,overlap:andCount(bits,flip1)}))
      .sort((a,b)=>b.overlap-a.overlap)
      .slice(0,3);
    for(const {token:rem} of sorted){
      for(const {token:add} of tgtTypes.slice(0,3)){
        if(rem===add) continue;
        const ns=curSrc.replace(new RegExp(`\\b${rem}\\b`,'g'),add);
        if(ns===curSrc) continue;
        const {ok,h,spans}=compile(ns,ed);
        const ch=condH(tgtSrc,ns);
        const l=Lfn(h,ch);
        if(l<bestL){bestL=l;best={src:ns,h,spans,ch,l,from:rem,to:add};}
      }
    }
  }

  return best;
}

// ── gdFix ─────────────────────────────────────────────────────────────────────
function gdFix(fname, brokenSrc) {
  const ed = edition(brokenSrc);
  let curSrc = brokenSrc;
  let refFix = null;
  for(const d of ALL_RESULTS){const p=join(d,fname);if(existsSync(p)){refFix=readFileSync(p,'utf-8');break;}}
  // tgtSrc: refFix があればそちら、なければ brokenSrc
  const tgtSrc = refFix || brokenSrc;

  let {ok,h,spans}=compile(curSrc,ed);
  let ch=condH(tgtSrc,curSrc);
  let curL=Lfn(h,ch);

  // corpus: tgtSrc の型 basis
  const corpus=[...extractTypeMap(tgtSrc).keys()].map(t=>({token:t,bits:tokBits(t)}));

  process.stdout.write(`  H=${h} ch=${ch.toFixed(2)} L=${curL.toFixed(1)} flip1=${popcount((()=>{const f=srcBits(curSrc),t=srcBits(tgtSrc);const r=new Uint32Array(32);for(let i=0;i<32;i++)r[i]=f[i]&~t[i];return r;})())} flip0=${popcount((()=>{const f=srcBits(curSrc),t=srcBits(tgtSrc);const r=new Uint32Array(32);for(let i=0;i<32;i++)r[i]=t[i]&~f[i];return r;})())}`);

  let s=0;
  while(s<MAX_STEPS && curL>1e-9){
    s++;
    const r=gaussStep(curSrc, tgtSrc, ed, corpus, curL);
    if(!r){process.stdout.write(` →stop\n`);break;}
    curSrc=r.src; curL=r.l; h=r.h; spans=r.spans; ch=r.ch;
    process.stdout.write(` [${s}]${r.from}→${r.to}(L=${r.l.toFixed(1)})`);
    if(h===0) break;
  }
  if(h===0) process.stdout.write(` ✓\n`);
  else if(s===MAX_STEPS) process.stdout.write(` →max\n`);
  return {ok:h===0,h,ch,src:curSrc,steps:s};
}

// ── main ──────────────────────────────────────────────────────────────────────
const allFiles=readdirSync(DATASET).filter(f=>f.endsWith('.rs')).sort();
let nOK=0; const summary=[];

for(const fname of allFiles){
  const brokenSrc=readFileSync(join(DATASET,fname),'utf-8');
  let fixedSrc=null;
  for(const d of ALL_RESULTS){const p=join(d,fname);if(existsSync(p)){fixedSrc=readFileSync(p,'utf-8');break;}}
  const ed=edition(brokenSrc);
  const {ok}=fixedSrc?compile(fixedSrc,ed):{ok:false};

  if(fixedSrc&&ok){nOK++;process.stdout.write(`✓ ${fname}\n`);continue;}

  process.stdout.write(`✗ ${fname}\n`);
  const r=gdFix(fname,brokenSrc);
  if(r.ok){nOK++;writeFileSync(join(OUT_DIR,fname),r.src);}
  summary.push({fname,tag:r.ok?'✓':'✗',r});
}

console.log(`\n${'═'.repeat(64)}`);
console.log(`ensemble13 [GF(2) Gauss 1-flip/0-flip]: ✓=${nOK}/${allFiles.length}`);
console.log(`${'─'.repeat(64)}`);
for(const {fname,tag,r} of summary)
  console.log(`${tag} ${fname.padEnd(50)} H=${r.h} ch=${r.ch.toFixed(2)} (${r.steps}s)`);
console.log(`${'═'.repeat(64)}`);
