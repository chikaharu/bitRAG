#!/usr/bin/env node
// @version ensemble29-v3  (5種変異 SNV/INSERT/DEL_F/DEL_B/CNV + headScore δ=0.2)
/**
 * experiment-55 / ensemble29: 5種変異 + 先頭トークン 4×4 u4 行列スコア
 *
 * ensemble28 からの変更点:
 *
 * [5種変異操作]
 *   SNV    (Single Nucleotide Variant): 1トークン置換 (edit-dist=1 に -1.0 ボーナス)
 *   INSERT : エラースパン行先頭にトークンを1つ挿入
 *   DEL_F  : extra[0]  (スパン先頭エラートークン) をソースから削除 (前方デリーション)
 *   DEL_B  : extra[-1] (スパン末尾エラートークン) をソースから削除 (後方デリーション)
 *   CNV    (Copy Number Variant): rem → rem rem (inline 複製)
 *
 * [先頭トークン 4×4 u4 行列 XOR 自己埋め込みスコア]
 *   headTok = extra[0]  (スパン先頭エラートークン)
 *   nibHex で先頭バイト上位 4bit (b0,b1,b2,b3) を取り出す
 *   4×4 双極行列 H:
 *     row[0] = [b0,b1,b2,b3]   (nibble 原値)
 *     row[1] = [b1,b2,b3,b0]   (左ローテーション 1)
 *     row[2] = [b2,b3,b0,b1]   (左ローテーション 2)
 *     row[3] = [b3,b0,b1,b2]   (左ローテーション 3)
 *     各要素: 0→-1, 1→+1 (双極化)
 *   xorHash[j]    = row[0][j] XOR row[1][j] XOR row[2][j] XOR row[3][j]
 *   H_embed[i][j] = H[i][j] * sign(xorHash[j])   (sign: 0→-1, 1→+1)
 *   headScore     = Σ_i (||H_embed[i]|| * dot(H_embed[i], addVec) / 4)
 *                 ∈ [-8, 8]
 *
 * [スコア統合]
 *   score(mut) = penScore - α·nibbleSim - β·rcf2Score - γ·csScore - δ·headScore
 *   α=1.0, β=0.5, γ=0.3, δ=0.2 (headScore 新規パラメータ)
 *
 * [候補オブジェクト]
 *   { type, score, apply:(src)=>newSrc|null, log, headSc, bits }
 *   bits: 候補トークンの nibble ビット列 (penalty mask 更新と penScore 計算に使用)
 *
 * [ログフォーマット]
 *   [step:mut_type=TYPE]label(H=N,pen=P/1024=X%,headSc=Y.YYY,sim=S,rf2=R,cs=C)
 *   最終行: 変異タイプ採用割合: SNV:N(X%) | INSERT:N(X%) | DEL_F:N(X%) | ...
 *
 * [RC⊗C テンソル / CS 位置埋め込み (ensemble28 踏襲)]
 *   R[i]     = 位置 i のトークンの出現ランク (累積)
 *   C[k]     = unique[k] の総出現数
 *   RC_f²    = (RC_f @ RC_f)  2ホップ拡散行列
 *   S_gs     = Gram-Schmidt(S, R)  → S_gs ⊥ R
 *   CS[i][k] = S_gs[i] · C[k]  (位置座標 ⊗ 頻度座標)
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
const WINDOW    = 6;
const MAX_CANDS = 40;
const MAX_STEPS = 25;
const LINT_FLIP = true;
const PRE_K     = 80;

// スコア重み
const ALPHA = 1.0;   // nibble 類似度
const BETA  = 0.5;   // RC_f² スコア
const GAMMA = 0.3;   // CS スコア
const DELTA = 0.2;   // 先頭トークン 4×4 u4 行列スコア (ensemble29 新規)

// 変異スコアオフセット
const SNV_BONUS = -1.0;   // edit-dist=1 ボーナス
const INS_BASE  =  0.0;   // 挿入ベーススコア
const DEL_BASE  =  2.0;   // 削除ベーススコア
const CNV_BASE  =  4.0;   // 複製ベーススコア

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

function unionBits(toks) {
  const buf = new Uint32Array(32);
  for (const t of toks) { const b = tokBits(t); for (let i=0;i<32;i++) buf[i]|=b[i]; }
  return buf;
}

// ── 先頭トークン 4×4 u4 行列 XOR 自己埋め込みスコア ─────────────────────────
// buildH4: headTok の nibHex 先頭バイト上位 4bit から 4×4 双極行列 H_embed を返す
function buildH4(headTok) {
  const hex     = nibHex(headTok, 1);
  const byteVal = parseInt(hex, 16) || 0;
  const hi      = (byteVal >> 4) & 0xF;
  const bits    = [(hi>>3)&1, (hi>>2)&1, (hi>>1)&1, (hi>>0)&1];
  const rows    = [
    [bits[0], bits[1], bits[2], bits[3]],
    [bits[1], bits[2], bits[3], bits[0]],
    [bits[2], bits[3], bits[0], bits[1]],
    [bits[3], bits[0], bits[1], bits[2]],
  ];
  const H       = rows.map(row => row.map(v => v === 0 ? -1 : 1));
  const xorHash = [0,1,2,3].map(j => rows[0][j]^rows[1][j]^rows[2][j]^rows[3][j]);
  const xorSign = xorHash.map(v => v === 0 ? -1 : 1);
  return H.map(row => row.map((v, j) => v * xorSign[j]));
}

// h4Score: addBits[0] 下位4bit → 双極ベクトル → H_embed との内積合算 (値域 [-8, 8])
function h4Score(H_embed, addBits) {
  const word0  = addBits[0];
  const addVec = [
    ((word0>>0)&1) === 0 ? -1 : 1,
    ((word0>>1)&1) === 0 ? -1 : 1,
    ((word0>>2)&1) === 0 ? -1 : 1,
    ((word0>>3)&1) === 0 ? -1 : 1,
  ];
  let score = 0;
  for (let i = 0; i < 4; i++) {
    let dot = 0;
    for (let j = 0; j < 4; j++) dot += H_embed[i][j] * addVec[j];
    score += 2.0 * (dot / 4);  // rowNorm=2, dot/4∈[-1,1]
  }
  return score;
}

// ── RC⊗C テンソル ─────────────────────────────────────────────────────────────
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

// ── スコアリング ──────────────────────────────────────────────────────────────
function pairScore(ab, ri, qUnion, penMask, penBits, rcf2Row, csRow, n, m, toksBits, uniqBits) {
  let sim = 0;
  for (let w = 0; w < 32; w++) {
    let x = ab[w]&qUnion[w];
    x -= (x>>>1)&0x55555555; x = (x&0x33333333)+((x>>>2)&0x33333333);
    sim += (((x+(x>>>4))&0x0f0f0f0f)*0x01010101)>>>24;
  }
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
  const sig1 = new Float64Array(uCount);
  for (let ui = 0; ui < uCount; ui++) {
    const b = ui*4; let n = 0;
    for (let si=0;si<4;si++){let x=qSig[si]&universeSigFlat[b+si];x-=(x>>>1)&0x55555555;x=(x&0x33333333)+((x>>>2)&0x33333333);n+=(((x+(x>>>4))&0x0f0f0f0f)*0x01010101)>>>24;}
    sig1[ui] = n;
  }
  const idx1 = Array.from({length:uCount},(_,i)=>i).sort((a,b)=>sig1[b]-sig1[a]).slice(0,SIG_K);
  const full2 = idx1.map(ui => {
    const b = ui*WORD; let n = 0;
    for(let i=0;i<WORD;i++){let x=qUnion[i]&universeBitsFlat[b+i];x-=(x>>>1)&0x55555555;x=(x&0x33333333)+((x>>>2)&0x33333333);n+=(((x+(x>>>4))&0x0f0f0f0f)*0x01010101)>>>24;}
    return { ui, score: n };
  }).sort((a,b)=>b.score-a.score).slice(0,UV_N);
  const N = full2.length; if (!N) return [];
  const S = new Float32Array(N*N);
  for (let i = 0; i < N; i++) {
    const bi = full2[i].ui*WORD;
    for (let j = i; j < N; j++) {
      const bj = full2[j].ui*WORD; let n = 0;
      for(let w=0;w<WORD;w++){let x=universeBitsFlat[bi+w]&universeBitsFlat[bj+w];x-=(x>>>1)&0x55555555;x=(x&0x33333333)+((x>>>2)&0x33333333);n+=(((x+(x>>>4))&0x0f0f0f0f)*0x01010101)>>>24;}
      S[i*N+j] = S[j*N+i] = n;
    }
  }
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
function localTokens(src, spanLines, w) {
  const lines = src.split('\n'), rows = new Set();
  for (const l of spanLines)
    for (let r=Math.max(0,l-w); r<=Math.min(lines.length-1,l+w); r++) rows.add(r);
  const toks = new Set();
  for (const r of rows) { let m; TOK_RE.lastIndex=0; while((m=TOK_RE.exec(lines[r]||''))) toks.add(m[0]); }
  return [...toks].filter(t=>t.length>=2);
}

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
  return ordered;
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

// ── 変異適用ユーティリティ ────────────────────────────────────────────────────

// DEL_F: extra[0] (スパン先頭エラートークン) の最初の出現を削除
function applyDelF(src, tok) {
  const re = new RegExp(`\\b${tok}\\b`);
  return src.replace(re, '');
}

// DEL_B: extra[-1] (スパン末尾エラートークン) の最後の出現を削除
function applyDelB(src, tok) {
  const re = new RegExp(`\\b${tok}\\b`, 'g');
  const matches = [...src.matchAll(re)];
  if (!matches.length) return src;
  const last = matches[matches.length - 1];
  return src.slice(0, last.index) + src.slice(last.index + last[0].length);
}

// INSERT: spanLine の先頭インデントを維持して add を行挿入
function applyIns(src, L, add) {
  const lines  = src.split('\n');
  const indent = (lines[L]||'').match(/^(\s*)/)[1];
  lines.splice(L, 0, indent + add);
  return lines.join('\n');
}

// CNV: src 内の最初の \brem\b を rem rem に置換 (inline 複製)
function applyCNV(src, rem) {
  return src.replace(new RegExp(`\\b(${rem})\\b`), `$1 $1`);
}

// ── oracleStep: 5種変異 + headScore ──────────────────────────────────────────
// 各候補は bits フィールドに実際の nibble ビット列を持つ
// (penalty mask 更新と penScore tie-break に使用 — cand.log からは計算しない)
function oracleStep(curSrc, spanLines, refFix, ed, curH, penMask) {
  const spanSeq = spanTokenSeq(curSrc, spanLines, WINDOW);
  if (!spanSeq.length) return null;

  const curToks = [...new Set(spanSeq)].filter(t=>t.length>=2);

  const qUnion  = unionBits(curToks);
  const tgtSet  = new Set([
    ...corpusCandidates(curToks),
    ...(refFix ? localTokens(refFix, spanLines, WINDOW) : []),
    ...universeVirtualToks(curToks),
  ]);
  const extra = curToks.filter(t => !tgtSet.has(t));
  if (!extra.length) return null;

  // 先頭トークン 4×4 u4 行列 (extra[0] = スパン先頭エラートークン)
  const headTok = extra[0];
  const H_embed = buildH4(headTok);

  const rc    = buildRC(spanSeq);
  const rcf2  = rcSim2hop(rc.RC_mat, rc.n);
  const csArr = buildCS(rc.R, rc.C, rc.RC_mat, rc.n, rc.m);

  const toksBits = new Uint32Array(rc.n * 32);
  for (let j=0;j<rc.n;j++) toksBits.set(tokBits(spanSeq[j]), j*32);
  const uniqBits = new Uint32Array(rc.m * 32);
  for (let k=0;k<rc.m;k++) uniqBits.set(tokBits(rc.unique[k]), k*32);

  const remPosMap = new Map();
  for (let i=0;i<spanSeq.length;i++) if(!remPosMap.has(spanSeq[i])) remPosMap.set(spanSeq[i],i);

  const penBits = popcount32(penMask);

  // ── 変異候補リスト ──────────────────────────────────────────────────────────
  // 各候補: { type, score, apply, log, headSc, bits, sim?, rf2?, cs? }
  // bits: 実際の nibble ビット列 (penalty mask 更新と penScore 計算に使用)
  const cands = [];

  for (const rem of extra) {
    const ri    = remPosMap.get(rem) ?? 0;
    const rcRow = rcf2.subarray(ri*rc.n, (ri+1)*rc.n);
    const csRow = csArr ? csArr.subarray(ri*rc.m, (ri+1)*rc.m) : null;

    for (const add of tgtSet) {
      if (rem === add) continue;
      const ab = tokBits(add);
      const { score: baseScore, sim, rf2, cs } = pairScore(
        ab, ri, qUnion, penMask, penBits, rcRow, csRow, rc.n, rc.m, toksBits, uniqBits
      );
      const headSc = h4Score(H_embed, ab);
      const score  = baseScore - DELTA * headSc;

      // SNV: 1トークン置換
      cands.push({ type:'SNV', score,
        apply: src => src.replace(new RegExp(`\\b${rem}\\b`,'g'), add),
        log: `${rem}→${add}`, sim, rf2, cs, headSc, bits: ab });

      // SNV ボーナス: edit-dist=1 の場合は優先度を上げる
      if (rem.length === add.length) {
        let editDist = 0;
        for (let i=0;i<rem.length;i++) if(rem[i]!==add[i]) editDist++;
        if (editDist === 1) {
          cands.push({ type:'SNV', score: score + SNV_BONUS,
            apply: src => src.replace(new RegExp(`\\b${rem}\\b`,'g'), add),
            log: `SNV1:${rem}→${add}`, sim, rf2, cs, headSc, bits: ab });
        }
      }
    }

    // CNV: rem → rem rem
    const remAb  = tokBits(rem);
    const remHsc = h4Score(H_embed, remAb);
    const remPen = penBits > 0 ? andCount(remAb, penMask) : 0;
    cands.push({ type:'CNV', score: CNV_BASE + remPen - DELTA * remHsc,
      apply: src => applyCNV(src, rem),
      log: `CNV:${rem}×2`, headSc: remHsc, bits: remAb });
  }

  // DEL_F: extra[0] の最初の出現を削除 (前方デリーション — スパン先頭エラートークン)
  {
    const delFTok = extra[0];  // headTok と同じ
    const delFAb  = tokBits(delFTok);
    const delFHsc = h4Score(H_embed, delFAb);
    const delFPen = penBits > 0 ? andCount(delFAb, penMask) : 0;
    cands.push({ type:'DEL_F', score: DEL_BASE + delFPen - DELTA * delFHsc,
      apply: src => applyDelF(src, delFTok),
      log: `DEL_F:${delFTok}`, headSc: delFHsc, bits: delFAb });
  }

  // DEL_B: extra[-1] の最後の出現を削除 (後方デリーション — スパン末尾エラートークン)
  {
    const delBTok = extra[extra.length - 1];
    const delBAb  = tokBits(delBTok);
    const delBHsc = h4Score(H_embed, delBAb);
    const delBPen = penBits > 0 ? andCount(delBAb, penMask) : 0;
    cands.push({ type:'DEL_B', score: DEL_BASE + delBPen - DELTA * delBHsc,
      apply: src => applyDelB(src, delBTok),
      log: `DEL_B:${delBTok}`, headSc: delBHsc, bits: delBAb });
  }

  // INSERT: tgtSet 上位候補を各 spanLine に挿入
  for (const L of spanLines) {
    const insScored = [...tgtSet].map(add => {
      const ab     = tokBits(add);
      const sim    = andCount(ab, qUnion);
      const headSc = h4Score(H_embed, ab);
      return { add, score: INS_BASE - ALPHA*sim - DELTA*headSc, headSc, bits: ab };
    }).sort((a,b)=>a.score-b.score).slice(0, 10);

    for (const { add, score, headSc, bits } of insScored) {
      cands.push({ type:'INSERT', score,
        apply: src => applyIns(src, L, add),
        log: `INSERT:${add}@L${L}`, headSc, bits });
    }
  }

  cands.sort((a,b) => a.score - b.score);

  // ── コンパイラオラクル: 上位 MAX_CANDS を評価 ─────────────────────────────
  let best = null, bestH = curH, bestPen = Infinity;

  for (const cand of cands.slice(0, MAX_CANDS)) {
    const ns = cand.apply(curSrc);
    if (!ns || ns === curSrc) continue;
    const { h, spans } = compile(ns, ed);

    // 失敗時: 候補 bits から penalty mask を更新 (cand.log は使わない)
    if (h > 0) {
      for (let i=0;i<32;i++) penMask[i] |= cand.bits[i];
    }

    // tie-break: 候補 bits から penScore を計算 (cand.log は使わない)
    const penScore = andCount(cand.bits, penMask);
    if (h < bestH || (h===bestH && penScore < bestPen)) {
      bestH = h; bestPen = penScore;
      const scLog = cand.sim !== undefined
        ? `,sim=${cand.sim.toFixed(1)},rf2=${cand.rf2.toFixed(1)},cs=${cand.cs.toFixed(1)},headSc=${cand.headSc.toFixed(3)}`
        : `,headSc=${cand.headSc.toFixed(3)}`;
      best = { src: ns, h, spans,
               penBits: popcount32(penMask),
               from: cand.log, mut_type: cand.type, scLog,
               headSc: cand.headSc.toFixed(3) };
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
    if (lf) { process.stdout.write(`  →lintFlip ✓\n`); return { ok:true, h:0, src:lf, steps:0, penBits:0, mutTypes:{} }; }
  }

  const penMask = new Uint32Array(32);
  let { ok, h, spans } = compile(curSrc, ed);
  process.stdout.write(`  H=${h} pen=0/1024`);

  const mutTypes = {};
  let s = 0;
  while (s < MAX_STEPS && h > 0) {
    s++;
    const r = oracleStep(curSrc, spans, refFix, ed, h, penMask);
    if (!r) { process.stdout.write(` →stop\n`); break; }
    curSrc = r.src; h = r.h; spans = r.spans;
    mutTypes[r.mut_type] = (mutTypes[r.mut_type] || 0) + 1;
    const penPct = ((r.penBits/1024)*100).toFixed(1);
    process.stdout.write(` [${s}:mut_type=${r.mut_type}]${r.from}(H=${h},pen=${r.penBits}/1024=${penPct}%${r.scLog})`);
    if (h === 0) break;
  }
  if (h===0)              process.stdout.write(` ✓\n`);
  else if (s===MAX_STEPS) process.stdout.write(` →max\n`);
  return { ok:h===0, h, src:curSrc, steps:s, penBits:popcount32(penMask), mutTypes };
}

// ── main ──────────────────────────────────────────────────────────────────────
const allFiles = readdirSync(DATASET).filter(f=>f.endsWith('.rs')).sort();
let nOK = 0;
const summary = [];
const globalMutTypes = {};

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
  for (const [k,v] of Object.entries(r.mutTypes||{}))
    globalMutTypes[k] = (globalMutTypes[k]||0) + v;
  summary.push({ fname, tag: r.ok?'✓':'✗', r });
}

const totalMut = Object.values(globalMutTypes).reduce((a,b)=>a+b, 0) || 1;
const mutRatios = Object.entries(globalMutTypes)
  .sort((a,b) => b[1]-a[1])
  .map(([k,v]) => `${k}:${v}(${(v/totalMut*100).toFixed(1)}%)`)
  .join(' | ');

console.log(`\n${'═'.repeat(72)}`);
console.log(`ensemble29 [5種変異 + 先頭トークン4×4u4行列スコア δ=0.2]: ✓=${nOK}/${allFiles.length}`);
console.log(`変異タイプ採用割合: ${mutRatios || '(なし)'}`);
console.log(`${'─'.repeat(72)}`);
for (const { fname, tag, r } of summary)
  console.log(`${tag} ${fname.padEnd(50)} H=${r.h} pen=${r.penBits}/1024 (${r.steps}s)`);
console.log(`${'═'.repeat(72)}`);
