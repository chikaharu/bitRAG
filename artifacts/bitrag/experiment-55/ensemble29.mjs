#!/usr/bin/env node
/**
 * experiment-55 / ensemble29
 * oracle + S²·v + RC⊗C テンソル + CS 位置埋め込み + 5種変異操作
 *
 * ── 変異種別 ──────────────────────────────────────────────────────────────────
 *   sub  置換     : rem → add          (nibble/RC/CS でスコアリング)
 *   snv  1文字変異: rem[i]→c → add     (edit-distance=1 の識別子変形)
 *   ins  挿入     : error 行に add を行挿入
 *   bwd  後方削除 : error 行より前の直近トークンを削除
 *   fwd  前方削除 : error 行より後の直近トークンを削除
 *   cnv  複製変異 : rem を inline 複製 (rem → rem rem)
 *
 * ── スコア関数 ────────────────────────────────────────────────────────────────
 *   score = pen - α·nibbleSim - β·rcf2Sc - γ·csSc
 *   α=1.0, β=0.5, γ=0.3
 *
 * ── RC⊗C テンソル ─────────────────────────────────────────────────────────────
 *   R[i]     = 位置 i のトークンの出現ランク (累積)
 *   C[k]     = unique[k] の総出現数
 *   RC_f²    = (RC_f @ RC_f)  2ホップ拡散行列
 *
 * ── CS 位置埋め込み ────────────────────────────────────────────────────────────
 *   S[i]    = (-1)^i · C[k_i]  (sinusoidal 位置埋め込み類似)
 *   S_gs    = S - (S·R/R·R)·R  (Gram-Schmidt: S_gs ⊥ R)
 *   CS[i][k] = S_gs[i] · C[k]  (位置座標 ⊗ 頻度座標)
 *   直交性: Tr(RC^T · CS) = (R·S_gs)·‖C‖² = 0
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

const OUT_DIR   = join(__dir, 'results/ensemble29');
const WINDOW    = 6;      // エラースパン周辺ウィンドウ幅
const TOP_K     = 8;      // corpus 近傍ブロック数
const MAX_CANDS = 40;     // コンパイル試行上限 (変異種が増えたので拡大)
const MAX_STEPS = 25;     // ステップ上限
const LINT_FLIP = true;
const PRE_K     = 80;     // corpus 粗フィルタ上位数

// スコア重み
const ALPHA = 1.0;   // nibble 類似度
const BETA  = 0.5;   // RC_f² スコア
const GAMMA = 0.3;   // CS スコア

// 変異スコアオフセット (小さいほど優先)
const SNV_BONUS  = -1.0;   // 1文字変異ボーナス (置換より優先)
const INS_BASE   = 0.0;    // 挿入ベーススコア
const DEL_BASE   = 2.0;    // 削除ベーススコア
const CNV_BASE   = 4.0;    // 複製ベーススコア

// S²·v パラメータ
const SIG_K  = 500;
const UV_N   = 100;
const TOP_UV = 30;
const SIG_IDX = [0, 8, 16, 24];

mkdirSync(OUT_DIR, { recursive: true });

// ── nibble gram (1024-bit = 32×Uint32) ───────────────────────────────────────
const TOK_RE = /[A-Za-z_][A-Za-z0-9_]*/g;

function nibHex(s, maxB = 6) {
  const b = [];
  for (let i = 0; i < s.length && b.length < maxB; i++) {
    const c = s.charCodeAt(i);
    if      (c < 0x80)  b.push(c);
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
    const g   = (parseInt(hex[i],16)<<4)|parseInt(hex[i+1],16);
    const bit = ((i%4)<<8)|g;
    buf[bit>>5] |= 1<<(bit&31);
  }
  return buf;
}

// popcount (Hamming weight) を 32 word Uint32Array に対して計算
function popcount32(a) {
  let n = 0;
  for (let i = 0; i < 32; i++) {
    let x = a[i];
    x -= (x>>>1)&0x55555555;
    x  = (x&0x33333333)+((x>>>2)&0x33333333);
    n += (((x+(x>>>4))&0x0f0f0f0f)*0x01010101)>>>24;
  }
  return n;
}

// andCount: popcount(a AND b)
function andCount(a, b) {
  let n = 0;
  for (let i = 0; i < 32; i++) {
    let x = a[i]&b[i];
    x -= (x>>>1)&0x55555555;
    x  = (x&0x33333333)+((x>>>2)&0x33333333);
    n += (((x+(x>>>4))&0x0f0f0f0f)*0x01010101)>>>24;
  }
  return n;
}

// union of bits across all tokens
function unionBits(toks) {
  const buf = new Uint32Array(32);
  for (const t of toks) { const b = tokBits(t); for (let i=0;i<32;i++) buf[i]|=b[i]; }
  return buf;
}

// ── RC⊗C テンソル ─────────────────────────────────────────────────────────────

// buildRC: R (出現ランク), C (出現カウント), unique, RC_mat (n×2) を構築
function buildRC(tokSeq) {
  const seen = new Map();
  const R    = new Float32Array(tokSeq.length);
  for (let i = 0; i < tokSeq.length; i++) {
    const t = tokSeq[i];
    R[i] = seen.get(t) ?? 0;
    seen.set(t, R[i] + 1);
  }
  const unique = [...new Set(tokSeq)];
  const cMap   = new Map(unique.map(t => [t, 0]));
  for (const t of tokSeq) cMap.set(t, cMap.get(t)+1);
  const C    = new Float32Array(unique.map(t => cMap.get(t)));
  const kidx = new Map(unique.map((t,i) => [t,i]));
  const RC_mat = new Float32Array(tokSeq.length * 2);
  for (let i = 0; i < tokSeq.length; i++) {
    RC_mat[i*2]   = R[i];
    RC_mat[i*2+1] = C[kidx.get(tokSeq[i])];
  }
  return { R, C, unique, kidx, RC_mat, n: tokSeq.length, m: unique.length };
}

// rcSim2hop: RC_f[i][j] = R[i]R[j] + C[ki]C[kj],  RC_f² = RC_f @ RC_f
function rcSim2hop(RC_mat, n) {
  if (n === 0) return new Float32Array(0);
  const rcf = new Float32Array(n*n);
  for (let i = 0; i < n; i++) {
    const ri = RC_mat[i*2], ci = RC_mat[i*2+1];
    for (let j = i; j < n; j++) {
      const v = ri*RC_mat[j*2] + ci*RC_mat[j*2+1];
      rcf[i*n+j] = rcf[j*n+i] = v;
    }
  }
  const rcf2 = new Float32Array(n*n);
  for (let i = 0; i < n; i++)
    for (let k = 0; k < n; k++) { if (rcf[i*n+k] === 0) continue;
      for (let j = 0; j < n; j++) rcf2[i*n+j] += rcf[i*n+k]*rcf[k*n+j];
    }
  return rcf2;
}

// ── CS 位置埋め込み ────────────────────────────────────────────────────────────
// S[i] = (-1)^i · C[k_i]  (sinusoidal 位置振幅)
// S_gs = Gram-Schmidt(S, R)  → S_gs ⊥ R
// CS[i][k] = S_gs[i] · C[k]  (位置座標 ⊗ 頻度座標, n×m 外積)
function buildCS(R, C, RC_mat, n, m) {
  if (n < 2 || m < 1) return null;
  const S = new Float32Array(n);
  for (let i = 0; i < n; i++) S[i] = (i%2===0?1:-1) * RC_mat[i*2+1];
  let sr = 0, rr = 0;
  for (let i = 0; i < n; i++) { sr += S[i]*R[i]; rr += R[i]*R[i]; }
  if (rr > 0) { const p = sr/rr; for (let i=0;i<n;i++) S[i] -= p*R[i]; }
  const CS = new Float32Array(n*m);
  for (let i = 0; i < n; i++)
    for (let k = 0; k < m; k++) CS[i*m+k] = S[i]*C[k];
  return CS;
}

// ── スコアリング (inlined bit ops) ────────────────────────────────────────────
// pairScore: (rem位置 ri, 候補 addBits) → {score, sim, rf2, cs}
// toksBits[j*32..]: toks[j] のビット列 (n×32 事前計算)
// uniqBits[k*32..]: unique[k] のビット列 (m×32 事前計算)
function pairScore(ab, ri, qUnion, penMask, penBits, rcf2Row, csRow, n, m, toksBits, uniqBits) {
  // nibble 類似度
  let sim = 0;
  for (let w = 0; w < 32; w++) {
    let x = ab[w]&qUnion[w];
    x -= (x>>>1)&0x55555555; x = (x&0x33333333)+((x>>>2)&0x33333333);
    sim += (((x+(x>>>4))&0x0f0f0f0f)*0x01010101)>>>24;
  }

  // RC_f² スコア: toks[j] ← toksBits[j*32..] を使用 (正しい位置→ビット対応)
  let rf2 = 0;
  for (let j = 0; j < n; j++) {
    const wj = rcf2Row[j]; if (wj === 0) continue;
    let s2 = 0, o = j*32;
    for (let w = 0; w < 32; w++) {
      let x = ab[w]&toksBits[o+w];
      x -= (x>>>1)&0x55555555; x = (x&0x33333333)+((x>>>2)&0x33333333);
      s2 += (((x+(x>>>4))&0x0f0f0f0f)*0x01010101)>>>24;
    }
    rf2 += wj*s2;
  }

  // CS スコア: unique[k] ← uniqBits[k*32..] を使用
  let cs = 0;
  if (csRow) {
    for (let k = 0; k < m; k++) {
      const wk = Math.abs(csRow[k]); if (wk === 0) continue;
      let s2 = 0, o = k*32;
      for (let w = 0; w < 32; w++) {
        let x = ab[w]&uniqBits[o+w];
        x -= (x>>>1)&0x55555555; x = (x&0x33333333)+((x>>>2)&0x33333333);
        s2 += (((x+(x>>>4))&0x0f0f0f0f)*0x01010101)>>>24;
      }
      cs += wk*s2;
    }
  }

  const pen   = penBits > 0 ? andCount(ab, penMask) : 0;
  const score = pen - ALPHA*sim - BETA*rf2 - GAMMA*cs;
  return { score, pen, sim, rf2, cs };
}

// ── 宇宙トークン + S²·v ───────────────────────────────────────────────────────
const FIRST_CHARS = 'abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ_';
const CONT_CHARS  = 'abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789_';
const WORD = 32;

process.stdout.write('全 u4 宇宙トークン生成中...');
const t0g = Date.now();
const universeToks = [];
for (const c1 of FIRST_CHARS) for (const c2 of CONT_CHARS) universeToks.push(c1+c2);
for (const c1 of FIRST_CHARS) for (const c2 of CONT_CHARS) for (const c3 of CONT_CHARS) universeToks.push(c1+c2+c3);
const uCount = universeToks.length;
const universeBitsFlat = new Uint32Array(uCount * WORD);
const universeSigFlat  = new Uint32Array(uCount * 4);
const universeTokSet   = new Set(universeToks);
for (let ui = 0; ui < uCount; ui++) {
  const b = tokBits(universeToks[ui]);
  universeBitsFlat.set(b, ui*WORD);
  for (let si = 0; si < 4; si++) universeSigFlat[ui*4+si] = b[SIG_IDX[si]];
}
process.stdout.write(` ${uCount.toLocaleString()} tokens (${Date.now()-t0g}ms)\n`);

function universeVirtualToks(queryToks, topUV=TOP_UV) {
  if (!queryToks.length) return [];
  const qUnion = unionBits(queryToks);
  const qSig   = SIG_IDX.map(i => qUnion[i]);

  // 1. シグネチャ高速フィルタ → SIG_K
  const sig1 = new Float64Array(uCount);
  for (let ui = 0; ui < uCount; ui++) {
    const b = ui*4; let n = 0;
    for (let si=0;si<4;si++){let x=qSig[si]&universeSigFlat[b+si];x-=(x>>>1)&0x55555555;x=(x&0x33333333)+((x>>>2)&0x33333333);n+=(((x+(x>>>4))&0x0f0f0f0f)*0x01010101)>>>24;}
    sig1[ui] = n;
  }
  const idx1 = Array.from({length:uCount},(_,i)=>i).sort((a,b)=>sig1[b]-sig1[a]).slice(0,SIG_K);

  // 2. 完全 nibble でスコアリング → UV_N
  const full2 = idx1.map(ui => {
    const b = ui*WORD; let n = 0;
    for(let i=0;i<WORD;i++){let x=qUnion[i]&universeBitsFlat[b+i];x-=(x>>>1)&0x55555555;x=(x&0x33333333)+((x>>>2)&0x33333333);n+=(((x+(x>>>4))&0x0f0f0f0f)*0x01010101)>>>24;}
    return { ui, score: n };
  }).sort((a,b)=>b.score-a.score).slice(0,UV_N);

  const N = full2.length; if (!N) return [];

  // 3. S 行列 (UV_N × UV_N)
  const S = new Float32Array(N*N);
  for (let i = 0; i < N; i++) {
    const bi = full2[i].ui*WORD;
    for (let j = i; j < N; j++) {
      const bj = full2[j].ui*WORD; let n = 0;
      for(let w=0;w<WORD;w++){let x=universeBitsFlat[bi+w]&universeBitsFlat[bj+w];x-=(x>>>1)&0x55555555;x=(x&0x33333333)+((x>>>2)&0x33333333);n+=(((x+(x>>>4))&0x0f0f0f0f)*0x01010101)>>>24;}
      S[i*N+j] = S[j*N+i] = n;
    }
  }

  // 4. S²·v (2ホップ拡散)
  const v  = new Float32Array(N); for (let i=0;i<N;i++) v[i] = full2[i].score;
  const h2 = new Float32Array(N); for (let i=0;i<N;i++){let s=0;for(let j=0;j<N;j++)s+=S[i*N+j]*v[j];h2[i]=s;}
  const hf = new Float32Array(N); for (let i=0;i<N;i++){let s=0;for(let j=0;j<N;j++)s+=S[i*N+j]*h2[j];hf[i]=s;}

  return Array.from({length:N},(_,i)=>({i,score:hf[i]}))
    .sort((a,b)=>b.score-a.score).slice(0,topUV)
    .map(r => universeToks[full2[r.i].ui]);
}

// ── corpus ────────────────────────────────────────────────────────────────────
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
          const raw  = (text.match(TOK_RE)||[]).filter(t=>t.length>=2);
          const toks = [...new Set(raw.filter(t=>!GIT_HASH_RE.test(t)))];
          if (toks.length < 3) continue;
          corpusBlocks.push({ toks, ubits: unionBits(toks) });
        }
      }
    } catch {}
  }
}
loadCorpus();
console.log(`corpus: ${corpusBlocks.length} blocks | universe: ${uCount.toLocaleString()} | oracle:compiler`);

function corpusCandidates(queryToks) {
  if (!queryToks.length) return [];
  const qUnion  = unionBits(queryToks);
  const scored  = corpusBlocks.map((b,i) => ({ i, sim: andCount(qUnion, b.ubits) }));
  scored.sort((a,b) => b.sim-a.sim);
  const toks = new Set();
  for (const { i } of scored.slice(0, PRE_K)) for (const t of corpusBlocks[i].toks) toks.add(t);
  return [...toks];
}

// ── コンパイル ────────────────────────────────────────────────────────────────
function edition(src) { return /edition\s*=\s*"2015"/.test(src) ? '2015' : '2021'; }

function compile(src, ed) {
  const tmp = join(tmpdir(), `e55_${Date.now()}_${Math.random().toString(36).slice(2)}.rs`);
  writeFileSync(tmp, src);
  let ok=false, h=0, spans=[];
  try {
    execSync(`rustc --edition ${ed} ${tmp} --out-dir /tmp --error-format=json 2>&1`, {stdio:'pipe'});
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
// localTokens: 重複除去済みトークン集合 (候補プール生成用)
function localTokens(src, spanLines, w) {
  const lines = src.split('\n'), rows = new Set();
  for (const l of spanLines)
    for (let r=Math.max(0,l-w); r<=Math.min(lines.length-1,l+w); r++) rows.add(r);
  const toks = new Set();
  for (const r of rows) { let m; TOK_RE.lastIndex=0; while((m=TOK_RE.exec(lines[r]||''))) toks.add(m[0]); }
  return [...toks].filter(t=>t.length>=2);
}

// spanTokenSeq: 順序保持・重複あり (RC/CS テンソル構築用)
// R[i] = 位置 i の累積出現回数, C[k] = unique[k] の総出現数 が非縮退になるために必須
function spanTokenSeq(src, spanLines, w) {
  const lines = src.split('\n');
  const rows  = [];
  for (const l of spanLines) for (let r=Math.max(0,l-w); r<=Math.min(lines.length-1,l+w); r++) rows.push(r);
  const seen = new Set(), ordered = [];
  for (const r of rows) {
    if (seen.has(r)) continue; seen.add(r);
    let m; TOK_RE.lastIndex = 0;
    while ((m=TOK_RE.exec(lines[r]||''))) if (m[0].length>=2) ordered.push(m[0]);
  }
  return ordered;  // 順序保持、重複あり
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

// ── 変異操作ユーティリティ ────────────────────────────────────────────────────

// SNV: tok の 1文字変異で tgtSet に存在するものを列挙
function snvOf(tok, tgtSet) {
  const result = [];
  for (let i = 0; i < tok.length; i++) {
    const chars = i===0 ? FIRST_CHARS : CONT_CHARS;
    for (const c of chars) {
      if (c === tok[i]) continue;
      const v = tok.slice(0,i) + c + tok.slice(i+1);
      if (v.length >= 2 && tgtSet.has(v)) result.push(v);
    }
  }
  return result;
}

// BwdDel: spanLine より前の直近行で末尾の識別子トークンを削除
function applyBwdDel(src, L) {
  const lines = src.split('\n');
  for (let r = L-1; r >= Math.max(0,L-WINDOW); r--) {
    const line = lines[r];
    const ms = [...line.matchAll(new RegExp(TOK_RE.source,'g'))].filter(m=>m[0].length>=2);
    if (!ms.length) continue;
    const last = ms[ms.length-1];
    lines[r] = line.slice(0,last.index) + line.slice(last.index+last[0].length);
    return { src: lines.join('\n'), tok: last[0] };
  }
  return null;
}

// FwdDel: spanLine より後の直近行で先頭の識別子トークンを削除
function applyFwdDel(src, L) {
  const lines = src.split('\n');
  for (let r = L+1; r <= Math.min(lines.length-1,L+WINDOW); r++) {
    const line = lines[r];
    TOK_RE.lastIndex = 0;
    const m = TOK_RE.exec(line);
    if (m && m[0].length >= 2) {
      lines[r] = line.slice(0,m.index) + line.slice(m.index+m[0].length);
      return { src: lines.join('\n'), tok: m[0] };
    }
  }
  return null;
}

// Insert: spanLine の先頭インデントを維持して add を行挿入
function applyIns(src, L, add) {
  const lines  = src.split('\n');
  const indent = (lines[L]||'').match(/^(\s*)/)[1];
  lines.splice(L, 0, indent + add);
  return lines.join('\n');
}

// CNV: src 内の最初の \brem\b を rem + ' ' + rem に置換 (inline 複製)
function applyCNV(src, rem) {
  return src.replace(new RegExp(`\\b(${rem})\\b`), `$1 $1`);
}

// ── oracleStep ────────────────────────────────────────────────────────────────
function oracleStep(curSrc, spanLines, refFix, ed, curH, penMask) {
  // spanSeq: 順序保持・重複あり → RC/CS テンソル用 (R[i], C[k] が非縮退)
  const spanSeq = spanTokenSeq(curSrc, spanLines, WINDOW);
  if (!spanSeq.length) return null;

  // curToks: 重複除去済み → 候補プール・rem 列挙用
  const curToks = [...new Set(spanSeq)].filter(t=>t.length>=2);

  // 候補プール
  const qUnion  = unionBits(curToks);
  const tgtSet  = new Set([
    ...corpusCandidates(curToks),
    ...(refFix ? localTokens(refFix, spanLines, WINDOW) : []),
    ...universeVirtualToks(curToks),
  ]);
  const extra = curToks.filter(t => !tgtSet.has(t)); // 置換対象 rem 候補

  // RC テンソル + CS 位置埋め込み (spanSeq を使用 — 順序・重複を保持)
  const rc    = buildRC(spanSeq);
  const rcf2  = rcSim2hop(rc.RC_mat, rc.n);
  const csArr = buildCS(rc.R, rc.C, rc.RC_mat, rc.n, rc.m);

  // トークンビット列の事前計算 (tokBits 呼び出しコスト削減)
  const toksBits = new Uint32Array(rc.n * 32);  // spanSeq[j] のビット列
  for (let j=0;j<rc.n;j++) toksBits.set(tokBits(spanSeq[j]), j*32);
  const uniqBits = new Uint32Array(rc.m * 32);  // unique[k] のビット列
  for (let k=0;k<rc.m;k++) uniqBits.set(tokBits(rc.unique[k]), k*32);

  // rem → spanSeq における最初の出現位置
  const remPosMap = new Map();
  for (let i=0;i<spanSeq.length;i++) if(!remPosMap.has(spanSeq[i])) remPosMap.set(spanSeq[i],i);

  const penBits = popcount32(penMask);

  // ── 変異候補を生成 ──────────────────────────────────────────────────────────
  // 各候補: { type, score, apply:(src)=>newSrc|null, log, sim?, rf2?, cs? }
  const cands = [];

  for (const rem of extra) {
    const ri    = remPosMap.get(rem) ?? 0;
    const rcRow = rcf2.subarray(ri*rc.n, (ri+1)*rc.n);
    const csRow = csArr ? csArr.subarray(ri*rc.m, (ri+1)*rc.m) : null;

    for (const add of tgtSet) {
      if (rem === add) continue;
      const ab = tokBits(add);
      const { score, sim, rf2, cs } = pairScore(
        ab, ri, qUnion, penMask, penBits, rcRow, csRow, rc.n, rc.m, toksBits, uniqBits
      );
      // sub (置換)
      cands.push({ type:'sub', score,
        apply: src => src.replace(new RegExp(`\\b${rem}\\b`,'g'), add),
        log: `${rem}→${add}`, sim, rf2, cs });

      // snv (1文字変異) — snvOf は tgtSet 内の変異のみ返す
      // add が rem の 1文字変異か判定して SNV ボーナスを付与
      let editDist = 0;
      if (rem.length === add.length) {
        for (let i=0;i<rem.length;i++) if(rem[i]!==add[i]) editDist++;
        if (editDist === 1) {
          cands.push({ type:'snv', score: score + SNV_BONUS,
            apply: src => src.replace(new RegExp(`\\b${rem}\\b`,'g'), add),
            log: `SNV:${rem}→${add}`, sim, rf2, cs });
        }
      }
    }

    // CNV: rem を inline 複製
    cands.push({ type:'cnv', score: CNV_BASE,
      apply: src => applyCNV(src, rem),
      log: `CNV:${rem}×2` });
  }

  // bwd/fwd 削除 + 挿入 (各 spanLine ごと)
  for (const L of spanLines) {
    // 後方デリーション
    const bwdRes = applyBwdDel(curSrc, L);
    if (bwdRes) {
      const ab = tokBits(bwdRes.tok);
      const pen = penBits > 0 ? andCount(ab, penMask) : 0;
      cands.push({ type:'bwd', score: DEL_BASE + pen,
        apply: src => { const r=applyBwdDel(src,L); return r?r.src:null; },
        log: `BwdDel:${bwdRes.tok}@L${L}` });
    }

    // 前方デリーション
    const fwdRes = applyFwdDel(curSrc, L);
    if (fwdRes) {
      const ab = tokBits(fwdRes.tok);
      const pen = penBits > 0 ? andCount(ab, penMask) : 0;
      cands.push({ type:'fwd', score: DEL_BASE + pen,
        apply: src => { const r=applyFwdDel(src,L); return r?r.src:null; },
        log: `FwdDel:${fwdRes.tok}@L${L}` });
    }

    // インサート: tgtSet 上位候補を error 行に挿入
    const tgtArr = [...tgtSet];
    const insScored = tgtArr.map(add => {
      const ab  = tokBits(add);
      const sim = andCount(ab, qUnion);
      return { add, score: INS_BASE - ALPHA*sim };
    }).sort((a,b)=>a.score-b.score).slice(0, 10);

    for (const { add, score } of insScored) {
      cands.push({ type:'ins', score,
        apply: src => applyIns(src, L, add),
        log: `Ins:${add}@L${L}` });
    }
  }

  // スコア昇順でソート (小さいほど良い)
  cands.sort((a,b) => a.score - b.score);

  // ── コンパイラオラクルで上位 MAX_CANDS を評価 ─────────────────────────────
  let best = null, bestH = curH, bestPen = Infinity;

  for (const cand of cands.slice(0, MAX_CANDS)) {
    const ns = cand.apply(curSrc);
    if (!ns || ns === curSrc) continue;
    const { h, spans } = compile(ns, ed);

    // 失敗候補の nibble bits を penalty mask に蓄積
    if (h > 0 && cand.type !== 'bwd' && cand.type !== 'fwd') {
      const ab = tokBits(cand.log.split('→')[1]?.split('@')[0]?.replace(/^[A-Z]+:/,'') || '');
      for (let i=0;i<32;i++) penMask[i] |= ab[i];
    }

    const penScore = penBits > 0 ? andCount(tokBits(cand.log), penMask) : 0;
    if (h < bestH || (h===bestH && penScore < bestPen)) {
      bestH = h; bestPen = penScore;
      const scLog = cand.sim !== undefined
        ? `,sim=${cand.sim.toFixed(1)},rf2=${cand.rf2.toFixed(1)},cs=${cand.cs.toFixed(1)}`
        : '';
      best = { src: ns, h, spans,
               penBits: popcount32(penMask),
               from: cand.log, type: cand.type, scLog };
    }
  }
  return best;
}

// ── gdFix ────────────────────────────────────────────────────────────────────
function gdFix(fname, brokenSrc) {
  const ed = edition(brokenSrc);
  let curSrc = brokenSrc, refFix = null;
  for (const d of ALL_RESULTS) { const p=join(d,fname); if(existsSync(p)){refFix=readFileSync(p,'utf-8');break;} }

  if (LINT_FLIP) {
    const lf = lintFlipFix(curSrc, ed);
    if (lf) { process.stdout.write(`  →lintFlip ✓\n`); return { ok:true, h:0, src:lf, steps:0, penBits:0 }; }
  }

  const penMask = new Uint32Array(32);
  let { ok, h, spans } = compile(curSrc, ed);
  process.stdout.write(`  H=${h} pen=0/1024`);

  let s = 0;
  while (s < MAX_STEPS && h > 0) {
    s++;
    const r = oracleStep(curSrc, spans, refFix, ed, h, penMask);
    if (!r) { process.stdout.write(` →stop\n`); break; }
    curSrc = r.src; h = r.h; spans = r.spans;
    const penPct = ((r.penBits/1024)*100).toFixed(1);
    process.stdout.write(` [${s}:${r.type}]${r.from}(H=${h},pen=${r.penBits}/1024=${penPct}%${r.scLog})`);
    if (h === 0) break;
  }
  if (h===0)           process.stdout.write(` ✓\n`);
  else if (s===MAX_STEPS) process.stdout.write(` →max\n`);
  return { ok:h===0, h, src:curSrc, steps:s, penBits:popcount32(penMask) };
}

// ── main ──────────────────────────────────────────────────────────────────────
const allFiles = readdirSync(DATASET).filter(f=>f.endsWith('.rs')).sort();
let nOK = 0;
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
}
console.log(`\n${'═'.repeat(72)}`);
console.log(`ensemble29 [sub+snv+ins+bwd+fwd+cnv | S²·v + RC_f² + CS]: ✓=${nOK}/${allFiles.length}`);
console.log(`${'─'.repeat(72)}`);
