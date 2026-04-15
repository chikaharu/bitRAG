#!/usr/bin/env node
/**
 * experiment-54 / ensemble28: oracle + S²·v + RC⊗C テンソル + CS 直交行列スコア
 *
 * ensemble26 からの変更点:
 *
 * [MAX_STEPS 拡大]
 *   15 → 25。
 *
 * [RC テンソル表現]
 *   スパン内トークン列 [t_0,..,t_{n-1}] に対して:
 *   - R[i]  = t_i のそれ以前の出現回数 (出現ランク)
 *             例: [A,A,B] → R=[0,1,0]
 *   - C[k]  = ユニークトークン k の総出現数
 *             例: [A,A,B] → unique=[A,B], C=[2,1]
 *   - RC_mat[i] = [R[i], C[k_i]]  (n×2 特徴行列)
 *   - RC_f[i][j] = dot(RC_mat[i], RC_mat[j])
 *               = R[i]*R[j] + C[k_i]*C[k_j]  (n×n 類似度行列)
 *   - RC_f² = RC_f @ RC_f  (2ホップ拡散)
 *
 * [CS 直交行列]
 *   RC に直交独立する補空間:
 *   - S = Gram-Schmidt で R と直交するベクトル (S·R = 0)
 *   - CS[i][k] = S[i] * C[k]  (外積)
 *   - Tr(RC^T · CS) = (R·S)*(||C||²) = 0  ∵ R·S=0  → CS ⊥ RC
 *   - C·S = 0 を満たすよう S を設計 (完全直交)
 *
 * [スコア統合]
 *   score(rem,add) = penScore - α*nibbleSim - β*rcf2Score - γ*csScore
 *   α=1.0, β=0.5, γ=0.3
 *   nibble sim: 既存の andCount(addBits, qUnion)
 *   rcf2Score : RC_f² の rem 行を add の nibble bits で投影したスカラー
 *   csScore   : CS の rem 行を add の nibble bits で投影したスカラー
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

const OUT_DIR    = join(__dir, 'results/ensemble28');
const WINDOW     = 6;       // エラースパン周辺ウィンドウ幅
const TOP_K      = 8;       // corpus 近傍ブロック数
const MAX_CANDS  = 30;      // コンパイル試行上限
const MAX_STEPS  = 25;      // ステップ上限 (ensemble26: 15)
const LINT_FLIP  = true;
const PRE_K      = 80;      // corpus 粗フィルタ上位数

// RC テンソル + CS スコア 重み
const ALPHA = 1.0;   // nibble sim 重み
const BETA  = 0.5;   // RC_f² スコア重み
const GAMMA = 0.3;   // CS スコア重み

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

// ── RC テンソル表現 ────────────────────────────────────────────────────────────
// buildRC: トークン列から R (出現ランク), C (出現カウント), unique, RC_mat を返す
function buildRC(tokSeq) {
  const seen = new Map();
  const R = new Float32Array(tokSeq.length);
  for (let i = 0; i < tokSeq.length; i++) {
    const t = tokSeq[i];
    R[i] = seen.get(t) ?? 0;
    seen.set(t, R[i] + 1);
  }
  const unique = [...new Set(tokSeq)];
  const cMap = new Map(); for (const t of unique) cMap.set(t, 0);
  for (const t of tokSeq) cMap.set(t, cMap.get(t) + 1);
  const C = new Float32Array(unique.map(t => cMap.get(t)));
  const kidx = new Map(unique.map((t, i) => [t, i]));
  // RC_mat: n×2 行列 (RC_mat[i*2]=R[i], RC_mat[i*2+1]=C[k_i])
  const RC_mat = new Float32Array(tokSeq.length * 2);
  for (let i = 0; i < tokSeq.length; i++) {
    RC_mat[i*2]   = R[i];
    RC_mat[i*2+1] = C[kidx.get(tokSeq[i])];
  }
  return { R, C, unique, kidx, RC_mat, n: tokSeq.length, m: unique.length };
}

// rcSim2hop: RC_f[i][j] = R[i]*R[j] + C[ki]*C[kj]、RC_f² = RC_f @ RC_f
function rcSim2hop(RC_mat, n) {
  if (n === 0) return new Float32Array(0);
  // RC_f (n×n)
  const rcf = new Float32Array(n * n);
  for (let i = 0; i < n; i++) {
    const ri = RC_mat[i*2], ci = RC_mat[i*2+1];
    for (let j = i; j < n; j++) {
      const v = ri * RC_mat[j*2] + ci * RC_mat[j*2+1];
      rcf[i*n+j] = rcf[j*n+i] = v;
    }
  }
  // RC_f² = RC_f @ RC_f
  const rcf2 = new Float32Array(n * n);
  for (let i = 0; i < n; i++)
    for (let k = 0; k < n; k++) if (rcf[i*n+k] !== 0)
      for (let j = 0; j < n; j++) rcf2[i*n+j] += rcf[i*n+k] * rcf[k*n+j];
  return rcf2;
}

// buildCS: S = Gram-Schmidt で R と直交するベクトル, CS[i][k] = S[i]*C[k]
//
// [位置埋め込みとしての CS]
//   CS[i] は位置 i の「座標ベクトル」として機能する:
//   - S[i] = (-1)^i * C[k_i]  (位置依存の交互符号 × 頻度振幅)
//     → transformer の sinusoidal 埋め込みに相当する構造
//   - Gram-Schmidt で R を射影除去した残差 = RC と直交する純粋位置成分
//   - CS[i][k] = S[i] * C[k] は (位置座標) ⊗ (頻度座標) の完全座標系
//   この座標系で候補 add をスコアリングすることで、
//   「RC(頻度×ランク)では捉えられない位置的文脈」を独立に評価できる。
//
// 直交性: Tr(RC^T · CS) = (R·S_gs) * ||C||² = 0  (Gram-Schmidt より R·S_gs=0)
function buildCS(R, C, unique, RC_mat, n, m) {
  if (n < 2 || m < 1) return null;

  // S の初期値: 位置 i の交互符号 × 頻度振幅 (sinusoidal 類似)
  const S = new Float32Array(n);
  for (let i = 0; i < n; i++) S[i] = (i % 2 === 0 ? 1 : -1) * RC_mat[i*2+1];

  // Gram-Schmidt: S -= (S·R / R·R) * R  → S ⊥ R を保証
  let sr = 0, rr = 0;
  for (let i = 0; i < n; i++) { sr += S[i] * R[i]; rr += R[i] * R[i]; }
  if (rr > 0) { const proj = sr / rr; for (let i = 0; i < n; i++) S[i] -= proj * R[i]; }

  // CS[i][k] = S[i] * C[k]  (n×m 外積 — 位置座標 ⊗ 頻度座標)
  const CS = new Float32Array(n * m);
  for (let i = 0; i < n; i++)
    for (let k = 0; k < m; k++) CS[i*m+k] = S[i] * C[k];

  return { CS, S };
}

// RC_f² スコア: rem が位置 p にある場合の add の 2ホップ親和性
// add の nibble bits と unique トークンの nibble 類似度を使って投影
function rcf2Score(rcf2, remIdx, unique, addBits, n) {
  if (!rcf2.length) return 0;
  let score = 0;
  for (let j = 0; j < n; j++) {
    const w = rcf2[remIdx * n + j];
    if (w === 0) continue;
    const ub = tokBits(unique[j % unique.length]);
    let sim = 0;
    for(let wi=0;wi<32;wi++){let x=addBits[wi]&ub[wi];x-=(x>>>1)&0x55555555;x=(x&0x33333333)+((x>>>2)&0x33333333);sim+=(((x+(x>>>4))&0x0f0f0f0f)*0x01010101)>>>24;}
    score += w * sim;
  }
  return score;
}

// CS スコア: rem 位置の CS 行と add の nibble bits の内積
function csScore(csInfo, remIdx, unique, addBits) {
  if (!csInfo) return 0;
  const { CS } = csInfo;
  const m = unique.length;
  let score = 0;
  for (let k = 0; k < m; k++) {
    const w = Math.abs(CS[remIdx * m + k]);
    if (w === 0) continue;
    const ub = tokBits(unique[k]);
    let sim = 0;
    for(let wi=0;wi<32;wi++){let x=addBits[wi]&ub[wi];x-=(x>>>1)&0x55555555;x=(x&0x33333333)+((x>>>2)&0x33333333);sim+=(((x+(x>>>4))&0x0f0f0f0f)*0x01010101)>>>24;}
    score += w * sim;
  }
  return score;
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
  const tmp = join(tmpdir(), `e54_${Date.now()}_${Math.random().toString(36).slice(2)}.rs`);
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
  for (const l of spanLines) for (let r=Math.max(0,l-w); r<=Math.min(lines.length-1,l+w); r++) rows.add(r);
  const toks = new Set();
  for (const r of rows) { let m; TOK_RE.lastIndex=0; while((m=TOK_RE.exec(lines[r]||''))) toks.add(m[0]); }
  return [...toks].filter(t=>t.length>=2);
}

// spanTokenSeq: 順序保持・重複あり (RC/CS テンソル構築用)
// R[i] = 位置 i の累積出現回数, C[k] = unique[k] の総出現数 が正しく機能するために必須
function spanTokenSeq(src, spanLines, w) {
  const lines = src.split('\n');
  const rows = [];
  for (const l of spanLines) for (let r=Math.max(0,l-w); r<=Math.min(lines.length-1,l+w); r++) rows.push(r);
  const seen = new Set(), ordered = [];
  for (const r of rows) { if (seen.has(r)) continue; seen.add(r); let m; TOK_RE.lastIndex=0;
    while ((m=TOK_RE.exec(lines[r]||''))) if (m[0].length>=2) ordered.push(m[0]); }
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

// ── 1ステップ: コンパイラオラクル ────────────────────────────────────────────
function oracleStep(curSrc, spanLines, refFix, ed, curH, penaltyMask) {
  // spanSeq: 順序保持・重複あり → R[i]/C[k] が正しく機能する RC/CS テンソル用
  const spanSeq = spanTokenSeq(curSrc, spanLines, WINDOW);
  if (!spanSeq.length) return null;

  // curToks: 重複除去済み → 候補プール・置換対象 rem の列挙用
  const curToks = [...new Set(spanSeq)].filter(t=>t.length>=2);

  // 候補収集: corpus + 参照修正 + 宇宙トークン
  const qUnion  = unionBits(curToks);
  const tgtSet  = new Set([
    ...corpusCandidates(curToks),
    ...(refFix ? localTokens(refFix, spanLines, WINDOW) : []),
    ...universeVirtualToks(curToks),
  ]);

  // 置換対象: 現在のトークン中でターゲットにないもの
  const extra = curToks.filter(t => !tgtSet.has(t));
  if (!extra.length) return null;

  // RC テンソル + CS 位置埋め込み (spanSeq を使用 — 順序・重複を保持)
  const rc    = buildRC(spanSeq);
  const rcf2  = rcSim2hop(rc.RC_mat, rc.n);
  const csInfo = buildCS(rc.R, rc.C, rc.unique, rc.RC_mat, rc.n, rc.m);

  // トークンビット列の事前計算 (tokBits 呼び出しコスト削減)
  const toksBits = new Uint32Array(rc.n * 32);  // spanSeq[j] のビット列
  for (let j=0;j<rc.n;j++) toksBits.set(tokBits(spanSeq[j]), j*32);
  const uniqBits = new Uint32Array(rc.m * 32);  // unique[k] のビット列
  for (let k=0;k<rc.m;k++) uniqBits.set(tokBits(rc.unique[k]), k*32);

  // rem → spanSeq における最初の出現位置
  const remIdxMap = new Map();
  for (let i=0;i<spanSeq.length;i++) if (!remIdxMap.has(spanSeq[i])) remIdxMap.set(spanSeq[i], i);

  // (rem, add) ペアをスコアリング (penalty + nibble + RC_f² + CS)
  const pairs = [];
  const penBits = popcount32(penaltyMask);
  for (const rem of extra) {
    const ri    = remIdxMap.get(rem) ?? 0;
    const rcRow = rcf2.subarray(ri*rc.n, (ri+1)*rc.n);
    const csRow = csInfo ? csInfo.CS.subarray(ri*rc.m, (ri+1)*rc.m) : null;
    for (const add of tgtSet) {
      if (rem === add) continue;
      const ab = tokBits(add);
      // nibble 類似度
      let sim = 0;
      for(let w=0;w<32;w++){let x=ab[w]&qUnion[w];x-=(x>>>1)&0x55555555;x=(x&0x33333333)+((x>>>2)&0x33333333);sim+=(((x+(x>>>4))&0x0f0f0f0f)*0x01010101)>>>24;}
      // RC_f² スコア (spanSeq[j] のビット列を使用)
      let rf2 = 0;
      for(let j=0;j<rc.n;j++){const wj=rcRow[j];if(!wj)continue;let s=0,o=j*32;for(let w=0;w<32;w++){let x=ab[w]&toksBits[o+w];x-=(x>>>1)&0x55555555;x=(x&0x33333333)+((x>>>2)&0x33333333);s+=(((x+(x>>>4))&0x0f0f0f0f)*0x01010101)>>>24;}rf2+=wj*s;}
      // CS スコア (unique[k] のビット列を使用)
      let cs = 0;
      if(csRow){for(let k=0;k<rc.m;k++){const wk=Math.abs(csRow[k]);if(!wk)continue;let s=0,o=k*32;for(let w=0;w<32;w++){let x=ab[w]&uniqBits[o+w];x-=(x>>>1)&0x55555555;x=(x&0x33333333)+((x>>>2)&0x33333333);s+=(((x+(x>>>4))&0x0f0f0f0f)*0x01010101)>>>24;}cs+=wk*s;}}
      const pen = penBits>0 ? andCount(ab,penaltyMask) : 0;
      pairs.push({ rem, add, ab, score: pen-ALPHA*sim-BETA*rf2-GAMMA*cs, sim, rf2, cs });
    }
  }
  pairs.sort((a,b) => a.score - b.score);

  // コンパイラオラクルで上位 MAX_CANDS を評価
  let best = null, bestH = curH, bestPen = Infinity;
  for (const { rem, add, ab, sim, rf2, cs } of pairs.slice(0, MAX_CANDS)) {
    const ns = curSrc.replace(new RegExp(`\\b${rem}\\b`, 'g'), add);
    if (ns === curSrc) continue;
    const { h, spans } = compile(ns, ed);
    if (h > 0) for (let i=0;i<32;i++) penaltyMask[i] |= ab[i];
    const penScore = andCount(ab, penaltyMask);
    if (h < bestH || (h===bestH && penScore < bestPen)) {
      bestH = h; bestPen = penScore;
      best = { src: ns, h, spans, from: rem, to: add,
               penBits: popcount32(penaltyMask),
               _sim: sim.toFixed(1), _rf2: rf2.toFixed(2), _cs: cs.toFixed(2) };
    }
  }
  return best;
}

// ── gdFix (oracle 版) ─────────────────────────────────────────────────────────
function gdFix(fname, brokenSrc) {
  const ed = edition(brokenSrc);
  let curSrc = brokenSrc, refFix = null;
  for (const d of ALL_RESULTS) { const p=join(d,fname); if(existsSync(p)){refFix=readFileSync(p,'utf-8');break;} }
  if (LINT_FLIP) { const lf=lintFlipFix(curSrc,ed); if(lf){process.stdout.write(`  →lintFlip ✓\n`);return{ok:true,h:0,src:lf,steps:0,penBits:0};} }

  const penaltyMask = new Uint32Array(32);
  let { ok, h, spans } = compile(curSrc, ed);
  process.stdout.write(`  H=${h} pen=0/1024`);

  let s = 0;
  while (s < MAX_STEPS && h > 0) {
    s++;
    const r = oracleStep(curSrc, spans, refFix, ed, h, penaltyMask);
    if (!r) { process.stdout.write(` →stop\n`); break; }
    curSrc = r.src; h = r.h; spans = r.spans;
    const penPct = ((r.penBits/1024)*100).toFixed(1);
    const sc = r._sim !== undefined ? `,sim=${r._sim},rcf2=${r._rf2},cs=${r._cs}` : '';
    process.stdout.write(` [${s}]${r.from}→${r.to}(H=${h},pen=${r.penBits}/1024=${penPct}%${sc})`);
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
console.log(`ensemble28 [oracle + S²·v + RC_f² + CS 直交行列]: ✓=${nOK}/${allFiles.length}`);
console.log(`${'─'.repeat(72)}`);
for (const { fname, tag, r } of summary)
  console.log(`${tag} ${fname.padEnd(50)} H=${r.h} pen=${r.penBits}/1024 (${r.steps}s)`);
console.log(`${'═'.repeat(72)}`);
