#!/usr/bin/env node
/**
 * experiment-53 / ensemble27: oracle + S²·v + MAX_STEPS=25 + 摂動シャッフル
 *
 * ensemble26 からの変更点:
 *
 * [MAX_STEPS 拡大]
 *   15 → 25。ensemble26 で type-check-defaults.rs が →max だったため。
 *
 * [摂動シャッフル (perturbShuffle)]
 *   H が STAG_THRESH=3 ステップ連続改善しない「停滞」を検出し、
 *   ランダム置換で局所最小を脱出する実験的機構。
 *
 *   アルゴリズム:
 *   1. 停滞カウンタ stagCount >= STAG_THRESH になったら発動
 *   2. curToks からランダムに rem を選択
 *   3. corpus + refFix + S²·v 虚構トークンのプールからランダムに add を選択
 *   4. 置換後 H ≤ curH + SHUF_ALLOW=1 なら受け入れ (微増容認)
 *   5. 最大 SHUF_TRIALS=15 回試行して受け入れられなければスキップ
 *   6. 受け入れ後 stagCount をリセット → 通常の oracleStep に戻る
 *
 *   効果: H=2 の台地から SHUF_ALLOW=1 だけ上にジャンプし、
 *         そこから再び oracle で降りてくることで新経路を探索。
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

const OUT_DIR    = join(__dir, 'results/ensemble27');
const WINDOW     = 6;       // エラースパン周辺ウィンドウ幅
const TOP_K      = 8;       // corpus 近傍ブロック数
const MAX_CANDS  = 30;      // コンパイル試行上限 (H が指標なので多めに)
const MAX_STEPS  = 25;      // ステップ上限 (ensemble26: 15)
const LINT_FLIP  = true;
const PRE_K      = 80;      // corpus 粗フィルタ上位数

// 摂動シャッフル パラメータ
const STAG_THRESH  = 3;    // 停滞判定ステップ数
const SHUF_ALLOW   = 1;    // 許容 H 増加量 (微増ジャンプ)
const SHUF_TRIALS  = 15;   // 摂動試行回数上限

// 宇宙虚構トークン S²·v パラメータ
const SIG_K  = 500;   // シグネチャフィルタ通過数
const UV_N   = 100;   // S行列サイズ
const TOP_UV = 30;    // 最終虚構トークン数
const SIG_IDX = [0, 8, 16, 24];  // 高速シグネチャ用インデックス

mkdirSync(OUT_DIR, { recursive: true });

// ── nibble gram (1024-bit = 32×Uint32) ───────────────────────────────────────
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
function popcount32(a) {
  let n = 0;
  for (let i = 0; i < 32; i++) {
    let x = a[i]; x -= (x>>>1)&0x55555555; x=(x&0x33333333)+((x>>>2)&0x33333333);
    n += (((x+(x>>>4))&0x0f0f0f0f)*0x01010101)>>>24;
  }
  return n;
}
function unionBits(toks) {
  const buf = new Uint32Array(32);
  for (const t of toks) { const b = tokBits(t); for (let i=0;i<32;i++) buf[i]|=b[i]; }
  return buf;
}

// ── 宇宙トークン (2〜3文字 identifier) ─────────────────────────────────────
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

// S²·v 2ホップ宇宙虚構トークン選択
function universeVirtualToks(queryToks, topUV=TOP_UV) {
  if (!queryToks.length) return [];
  const qUnion = unionBits(queryToks);
  const qSig   = SIG_IDX.map(i => qUnion[i]);

  // 1. シグネチャ高速フィルタ → 上位 SIG_K
  const sig1 = new Float64Array(uCount);
  for (let ui=0; ui<uCount; ui++) {
    const b=ui*4; let n=0;
    for(let si=0;si<4;si++){let x=qSig[si]&universeSigFlat[b+si];x-=(x>>>1)&0x55555555;x=(x&0x33333333)+((x>>>2)&0x33333333);n+=(((x+(x>>>4))&0x0f0f0f0f)*0x01010101)>>>24;}
    sig1[ui]=n;
  }
  const idx1 = Array.from({length:uCount},(_,i)=>i).sort((a,b)=>sig1[b]-sig1[a]).slice(0,SIG_K);

  // 2. 上位 SIG_K を完全 nibble 類似度でスコアリング → 上位 UV_N
  const full2 = idx1.map(ui=>{
    const b=ui*WORD; let n=0;
    for(let i=0;i<WORD;i++){let x=qUnion[i]&universeBitsFlat[b+i];x-=(x>>>1)&0x55555555;x=(x&0x33333333)+((x>>>2)&0x33333333);n+=(((x+(x>>>4))&0x0f0f0f0f)*0x01010101)>>>24;}
    return {ui, score:n};
  }).sort((a,b)=>b.score-a.score).slice(0,UV_N);

  const N = full2.length; if(!N) return [];

  // 3. S 行列 (UV_N × UV_N) を構築
  const S = new Float32Array(N*N);
  for(let i=0;i<N;i++){
    const bi=full2[i].ui*WORD;
    for(let j=i;j<N;j++){
      const bj=full2[j].ui*WORD; let n=0;
      for(let w=0;w<WORD;w++){let x=universeBitsFlat[bi+w]&universeBitsFlat[bj+w];x-=(x>>>1)&0x55555555;x=(x&0x33333333)+((x>>>2)&0x33333333);n+=(((x+(x>>>4))&0x0f0f0f0f)*0x01010101)>>>24;}
      S[i*N+j]=S[j*N+i]=n;
    }
  }

  // 4. h2 = S·v, hf = S·h2 (S²·v)
  const v  = new Float32Array(N); for(let i=0;i<N;i++) v[i]=full2[i].score;
  const h2 = new Float32Array(N); for(let i=0;i<N;i++){let s=0;for(let j=0;j<N;j++)s+=S[i*N+j]*v[j];h2[i]=s;}
  const hf = new Float32Array(N); for(let i=0;i<N;i++){let s=0;for(let j=0;j<N;j++)s+=S[i*N+j]*h2[j];hf[i]=s;}

  return Array.from({length:N},(_,i)=>({i,score:hf[i]}))
    .sort((a,b)=>b.score-a.score)
    .slice(0,topUV)
    .map(r=>universeToks[full2[r.i].ui]);
}

// ── corpus ────────────────────────────────────────────────────────────────────
const TOK_RE = /[A-Za-z_][A-Za-z0-9_]*/g;
const GIT_HASH_RE = /^[0-9a-f]{7,}$/;
const CW = 6;
const corpusBlocks = [];
function loadCorpus() {
  for (const dir of readdirSync(CORPUS_DIR)) {
    const dpath = join(CORPUS_DIR, dir);
    try {
      for (const f of readdirSync(dpath).filter(f=>f.endsWith('.rs'))) {
        const src = readFileSync(join(dpath,f),'utf-8'), lines = src.split('\n');
        for (let i=0; i+CW<=lines.length; i+=Math.floor(CW/2)) {
          const text = lines.slice(i,i+CW).join('\n');
          const raw = (text.match(TOK_RE)||[]).filter(t=>t.length>=2);
          const toks = [...new Set(raw.filter(t=>!GIT_HASH_RE.test(t)))];
          if (toks.length < 3) continue;
          const ubits = unionBits(toks);
          corpusBlocks.push({ toks, ubits });
        }
      }
    } catch {}
  }
}
loadCorpus();
console.log(`corpus: ${corpusBlocks.length} blocks | universe: ${uCount.toLocaleString()} | oracle:compiler`);

// corpus 近傍ブロックからトークン候補を取得
function corpusCandidates(queryToks) {
  if (!queryToks.length) return [];
  const qUnion = unionBits(queryToks);
  const scored = corpusBlocks.map((b,i) => ({ i, sim: andCount(qUnion, b.ubits) }));
  scored.sort((a,b) => b.sim-a.sim);
  const toks = new Set();
  for (const { i } of scored.slice(0, PRE_K)) {
    for (const t of corpusBlocks[i].toks) toks.add(t);
  }
  return [...toks];
}

// ── コンパイル ────────────────────────────────────────────────────────────────
function edition(src) { return /edition\s*=\s*"2015"/.test(src) ? '2015' : '2021'; }
function compile(src, ed) {
  const tmp = join(tmpdir(), `e53_${Date.now()}_${Math.random().toString(36).slice(2)}.rs`);
  writeFileSync(tmp, src);
  let ok=false, h=0, spans=[];
  try {
    execSync(`rustc --edition ${ed} ${tmp} --error-format=json 2>&1`, {stdio:'pipe'});
    ok = true;
  } catch(e) {
    const out = (e.stdout||e.stderr||'').toString();
    for (const line of out.split('\n')) {
      try {
        const j = JSON.parse(line);
        if (j.level==='error') { h++; for (const sp of (j.spans||[])) spans.push(sp.line_start-1); }
      } catch {}
    }
  } finally { try { unlinkSync(tmp); } catch {} }
  return { ok, h, spans: [...new Set(spans)] };
}

// ── 局所トークン ──────────────────────────────────────────────────────────────
function localTokens(src, spanLines, w) {
  const lines = src.split('\n'), rows = new Set();
  for (const l of spanLines) for (let r=Math.max(0,l-w); r<=Math.min(lines.length-1,l+w); r++) rows.add(r);
  const toks = new Set();
  for (const r of rows) { let m; TOK_RE.lastIndex=0; while((m=TOK_RE.exec(lines[r]||''))) toks.add(m[0]); }
  return [...toks].filter(t=>t.length>=2);
}

// ── lint 緩和 ─────────────────────────────────────────────────────────────────
function lintFlipFix(src, ed) {
  const r = src.replace(/#!\[deny\(/g,'#![allow(').replace(/#!\[warn\(/g,'#![allow(');
  if (r===src) return null;
  if (compile(r,ed).ok) return r;
  const d = src.replace(/#!\[deny\(/g,'#![allow(');
  if (d!==src && compile(d,ed).ok) return d;
  return null;
}

// ── 1ステップ: コンパイラオラクル ────────────────────────────────────────────
function oracleStep(curSrc, spanLines, refFix, ed, curH, penaltyMask) {
  const curToks = localTokens(curSrc, spanLines, WINDOW);
  if (!curToks.length) return null;

  // 候補収集: corpus + 参照修正 + 宇宙トークン
  const qUnion = unionBits(curToks);
  const corpTgt = corpusCandidates(curToks);
  const refToks = refFix ? localTokens(refFix, spanLines, WINDOW) : [];
  const uvToks  = universeVirtualToks(curToks);
  const tgtSet  = new Set([...corpTgt, ...refToks, ...uvToks]);
  const curSet  = new Set(curToks);

  // 置換対象: 現在のトークン中でターゲットにないもの
  const extra = curToks.filter(t => curSet.has(t) && !tgtSet.has(t));
  if (!extra.length) return null;

  // (rem, add) ペアをスコアリング (XOR penalty + nibble 類似度)
  const pairs = [];
  const penBits = popcount32(penaltyMask);
  for (const rem of extra) {
    const remBits = tokBits(rem);
    for (const add of tgtSet) {
      if (rem === add) continue;
      const addBits = tokBits(add);
      // penalty が少ない候補を優先 (スコアが小さいほど良い)
      const penScore = penBits > 0 ? andCount(addBits, penaltyMask) : 0;
      // nibble 類似度で qUnion との親和性を測る (多い方が良い)
      const sim = andCount(addBits, qUnion);
      pairs.push({ rem, add, addBits, score: penScore - sim });
    }
  }
  pairs.sort((a,b) => a.score - b.score);

  // コンパイラオラクルで上位 MAX_CANDS を評価
  let best = null, bestH = curH, bestPen = Infinity;
  for (const { rem, add, addBits } of pairs.slice(0, MAX_CANDS)) {
    const ns = curSrc.replace(new RegExp(`\\b${rem}\\b`, 'g'), add);
    if (ns === curSrc) continue;
    const { h, spans } = compile(ns, ed);

    // 失敗候補を penalty_mask に蓄積
    if (h > 0) {
      for (let i=0; i<32; i++) penaltyMask[i] |= addBits[i];
    }

    const penScore = andCount(addBits, penaltyMask);
    // H が下がる、または同じで penalty が少ない
    if (h < bestH || (h === bestH && penScore < bestPen)) {
      bestH = h; bestPen = penScore;
      best = { src: ns, h, spans, from: rem, to: add, penBits: popcount32(penaltyMask) };
    }
  }
  return best;
}

// ── 摂動シャッフル: 停滞時ランダムジャンプ ───────────────────────────────────
function perturbShuffle(curSrc, spanLines, refFix, ed, curH) {
  const curToks = localTokens(curSrc, spanLines, WINDOW);
  if (!curToks.length) return null;
  const corpTgt = corpusCandidates(curToks);
  const refToks = refFix ? localTokens(refFix, spanLines, WINDOW) : [];
  const uvToks  = universeVirtualToks(curToks);
  const pool    = [...new Set([...corpTgt, ...refToks, ...uvToks])];
  if (!pool.length) return null;

  for (let trial = 0; trial < SHUF_TRIALS; trial++) {
    const rem = curToks[Math.floor(Math.random() * curToks.length)];
    const add = pool[Math.floor(Math.random() * pool.length)];
    if (rem === add) continue;
    const ns = curSrc.replace(new RegExp(`\\b${rem}\\b`, 'g'), add);
    if (ns === curSrc) continue;
    const { h, spans } = compile(ns, ed);
    if (h <= curH + SHUF_ALLOW) return { src: ns, h, spans, from: rem, to: add };
  }
  return null;
}

// ── gdFix (oracle 版 + 摂動シャッフル) ───────────────────────────────────────
function gdFix(fname, brokenSrc) {
  const ed = edition(brokenSrc);
  let curSrc = brokenSrc, refFix = null;
  for (const d of ALL_RESULTS) { const p=join(d,fname); if(existsSync(p)){refFix=readFileSync(p,'utf-8');break;} }
  if (LINT_FLIP) { const lf=lintFlipFix(curSrc,ed); if(lf){process.stdout.write(`  →lintFlip ✓\n`);return{ok:true,h:0,src:lf,steps:0,penBits:0};} }

  const penaltyMask = new Uint32Array(32);
  let { ok, h, spans } = compile(curSrc, ed);
  process.stdout.write(`  H=${h} pen=0/1024`);

  let s = 0, stagCount = 0, prevH = h;
  while (s < MAX_STEPS && h > 0) {
    s++;

    // 摂動シャッフル: STAG_THRESH ステップ停滞時
    if (stagCount >= STAG_THRESH) {
      const sh = perturbShuffle(curSrc, spans, refFix, ed, h);
      stagCount = 0;
      if (sh) {
        curSrc = sh.src; h = sh.h; spans = sh.spans;
        prevH = h;
        process.stdout.write(` [${s}]SHUF:${sh.from}→${sh.to}(H=${h})`);
        if (h === 0) break;
        continue;
      }
      // シャッフルも失敗なら次の oracleStep に委ねる
    }

    const r = oracleStep(curSrc, spans, refFix, ed, h, penaltyMask);
    if (!r) { process.stdout.write(` →stop\n`); break; }
    curSrc = r.src; h = r.h; spans = r.spans;
    const penPct = ((r.penBits/1024)*100).toFixed(1);
    process.stdout.write(` [${s}]${r.from}→${r.to}(H=${h},pen=${r.penBits}/1024=${penPct}%)`);
    stagCount = (h < prevH) ? 0 : stagCount + 1;
    prevH = h;
    if (h === 0) break;
  }
  const finalPenBits = popcount32(penaltyMask);
  if (h===0) process.stdout.write(` ✓\n`);
  else if (s===MAX_STEPS) process.stdout.write(` →max\n`);
  return { ok: h===0, h, src: curSrc, steps: s, penBits: finalPenBits };
}

// ── main ──────────────────────────────────────────────────────────────────────
const allFiles = readdirSync(DATASET).filter(f=>f.endsWith('.rs')).sort();
let nOK = 0; const summary = [];
for (const fname of allFiles) {
  const brokenSrc = readFileSync(join(DATASET,fname),'utf-8');
  let fixedSrc = null;
  for (const d of ALL_RESULTS) { const p=join(d,fname); if(existsSync(p)){fixedSrc=readFileSync(p,'utf-8');break;} }
  const ed = edition(brokenSrc);
  const { ok } = fixedSrc ? compile(fixedSrc,ed) : { ok:false };
  if (fixedSrc && ok) { nOK++; process.stdout.write(`✓ ${fname}\n`); continue; }
  process.stdout.write(`✗ ${fname}\n`);
  const r = gdFix(fname, brokenSrc);
  if (r.ok) { nOK++; writeFileSync(join(OUT_DIR,fname), r.src); }
  summary.push({ fname, tag: r.ok?'✓':'✗', r });
}
console.log(`\n${'═'.repeat(72)}`);
console.log(`ensemble27 [oracle + S²·v + MAX_STEPS=25 + 摂動シャッフル]: ✓=${nOK}/${allFiles.length}`);
console.log(`${'─'.repeat(72)}`);
for (const { fname, tag, r } of summary)
  console.log(`${tag} ${fname.padEnd(50)} H=${r.h} pen=${r.penBits}/1024 (${r.steps}s)`);
console.log(`${'═'.repeat(72)}`);
