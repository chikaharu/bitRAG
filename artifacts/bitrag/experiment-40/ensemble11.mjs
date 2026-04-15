#!/usr/bin/env node
/**
 * experiment-40 / ensemble11 v2: XNOR+popcount チェーンルール勾配降下
 *
 * 損失関数: L = α·H(compile) + β·H(fix|broken)
 *
 * チェーンルール:
 *   sim(tok, tgt) = xnorCount(tok_bits, tgt_bits) / B
 *   ∂sim/∂tok[b] = tgt[b] − tok[b]   (連続緩和)
 *   delta(edit)  = xnorCount(edit_bits, tgt) − xnorCount(orig_bits, tgt)
 *
 * ★ v1 からの修正:
 *   - target = per-token nearest (sparse)。union (dense) だと delta≡0 になる
 *   - condH case: diff 行を優先スキャン
 *   - oneEdits: 長トークン (>8) は substitution のみ (insertion 除外)
 *   - delta < MIN_DELTA の候補を事前に捨てる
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

const OUT_DIR   = join(__dir, 'results/ensemble11');
const ALPHA     = 10.0;
const BETA      = 1.0;
const THETA_M   = 0.5;
const MAX_STEPS = 40;
const TOP_K     = 6;     // corpus 検索幅
const TOP_EVAL  = 5;     // compile 評価候補数
const MIN_DELTA = 2;     // gradient 閾値 (< これは compile しない)
mkdirSync(OUT_DIR, { recursive: true });

// ── nibble gram ──────────────────────────────────────────────────────────────
function nibHex(s, maxB = 6) {
  const b = [];
  for (let i = 0; i < s.length && b.length < maxB; i++) {
    const c = s.charCodeAt(i);
    if (c < 0x80) b.push(c);
    else if (c < 0x800) { b.push(0xC0 | (c >> 6)); b.push(0x80 | (c & 0x3F)); }
    else { b.push(0xE0 | (c >> 12)); b.push(0x80 | ((c >> 6) & 0x3F)); b.push(0x80 | (c & 0x3F)); }
  }
  while (b.length < maxB) b.push(0);
  return b.slice(0, maxB).map(x => x.toString(16).padStart(2, '0')).join('');
}
function makeGramBits(hex) {
  const buf = new Uint32Array(32);
  for (let i = 0; i + 1 < hex.length; i++) {
    const g = (parseInt(hex[i], 16) << 4) | parseInt(hex[i + 1], 16);
    const bit = ((i % 4) << 8) | g;
    buf[bit >> 5] |= 1 << (bit & 31);
  }
  return buf;
}
function p32(x) {
  x -= (x >>> 1) & 0x55555555;
  x = (x & 0x33333333) + ((x >>> 2) & 0x33333333);
  return (((x + (x >>> 4)) & 0x0f0f0f0f) * 0x01010101) >>> 24;
}
// XNOR count: 一致ビット数 (= B - Hamming distance)
function xnorCount(a, b) {
  let n = 0; for (let i = 0; i < 32; i++) n += p32(~(a[i] ^ b[i])); return n;
}
// AND popcount
function andCount(a, b) {
  let n = 0;
  for (let i = 0; i < 32; i++) {
    let x = a[i] & b[i];
    x -= (x >>> 1) & 0x55555555; x = (x & 0x33333333) + ((x >>> 2) & 0x33333333);
    n += (((x + (x >>> 4)) & 0x0f0f0f0f) * 0x01010101) >>> 24;
  }
  return n;
}

function tokBits(tok) { return makeGramBits(nibHex(tok, 6)); }

// per-token target: tgtPool から最も AND 類似した 1 token の bits を返す (sparse)
// union ではなく single token → gradient が有意
function nearestBits(origBits, tgtPool) {
  let best = tgtPool[0], bestS = andCount(origBits, tgtPool[0]);
  for (let i = 1; i < tgtPool.length; i++) {
    const s = andCount(origBits, tgtPool[i]);
    if (s > bestS) { bestS = s; best = tgtPool[i]; }
  }
  return best;
}

// ── 型/エントロピー ───────────────────────────────────────────────────────────
function extractTypes(src) {
  const nc = src.replace(/\/\/.*$/mg, '').replace(/\/\*[\s\S]*?\*\//g, '');
  const ts = new Set();
  let m;
  const r1 = /\b([A-Z][A-Za-z0-9_]*(?:<[^;{]*>)?)/g;
  while ((m = r1.exec(nc))) ts.add(m[1].trim());
  const r2 = /:\s*((?:[\w:<>(), &']+\+?\s*)+)/g;
  while ((m = r2.exec(nc))) { const t = m[1].trim().replace(/\s*\{.*$/, ''); if (t && t.length < 60) ts.add(t); }
  return [...ts].filter(t => t.length >= 2 && !t.includes('{') && !t.includes('//'));
}
function shannonH(vals) {
  if (!vals.length) return 0;
  const tot = vals.reduce((s, v) => s + v, 0); if (!tot) return 0;
  let h = 0; for (const v of vals) { if (!v) continue; const p = v / tot; h -= p * Math.log2(p); } return h;
}
function gramH(types) {
  if (!types.length) return 0;
  const bs = types.map(t => tokBits(t));
  const v = [];
  for (let i = 0; i < bs.length; i++) for (let j = 0; j < bs.length; j++) v.push(andCount(bs[i], bs[j]));
  return shannonH(v);
}
function condH(brokenSrc, fixedSrc) {
  const bt = extractTypes(brokenSrc), ft = extractTypes(fixedSrc);
  const joint = [...new Set([...bt, ...ft])];
  return Math.max(0, gramH(joint) - gramH(bt));
}

// ── コンパイル ────────────────────────────────────────────────────────────────
function edition(src) { return /edition\s*=\s*"2015"/.test(src) ? '2015' : '2021'; }
function compile(src, ed) {
  const tmp = join(tmpdir(), `e40_${Date.now()}_${Math.random().toString(36).slice(2)}.rs`);
  writeFileSync(tmp, src); let ok = false, h = 0, spans = [];
  try { execSync(`rustc --edition ${ed} ${tmp} --error-format=json 2>&1`, { stdio: 'pipe' }); ok = true; }
  catch (e) {
    const out = (e.stdout || e.stderr || '').toString();
    for (const line of out.split('\n')) {
      try { const j = JSON.parse(line); if (j.level === 'error') { h++; for (const sp of (j.spans || [])) spans.push({ line: sp.line_start - 1, col: sp.column_start - 1 }); } } catch {}
    }
  } finally { try { unlinkSync(tmp); } catch {} }
  return { ok, h, spans };
}
function L(h, ch) { return ALPHA * h + BETA * ch; }

// ── 1文字編集 ────────────────────────────────────────────────────────────────
const CHARS = 'abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789_<>()[]{}&|,;:\'"!?+-*/=. ';
function oneEdits(tok) {
  const es = new Set();
  const long = tok.length > 8; // 長いトークンは substitution のみ (insertion なし → 候補数 1/3)
  for (let i = 0; i < tok.length; i++) {
    for (const c of CHARS) {
      if (c !== tok[i]) es.add(tok.slice(0, i) + c + tok.slice(i + 1)); // subst
      if (!long) es.add(tok.slice(0, i) + c + tok.slice(i));           // insert
    }
    es.add(tok.slice(0, i) + tok.slice(i + 1));                        // delete
  }
  if (!long) for (const c of CHARS) es.add(tok + c);                  // append
  es.delete(tok); return [...es];
}

// ── XNOR チェーンルール勾配 ──────────────────────────────────────────────────
// batchGrad: tok の全編集を tgt に対する xnorCount 差分でスコアリング
// tgt は per-token nearest (sparse) → delta に有意な信号
function batchGrad(tok, tgt) {
  const origBits = tokBits(tok);
  const base = xnorCount(origBits, tgt);
  const scored = [];
  for (const edited of oneEdits(tok)) {
    if (edited.length < 1 || edited.length > tok.length + 3) continue;
    const delta = xnorCount(tokBits(edited), tgt) - base;
    if (delta >= MIN_DELTA) scored.push({ edited, delta });
  }
  scored.sort((a, b) => b.delta - a.delta);
  return scored;
}

// diff 行取得: brokenSrc と curSrc で異なる行番号
function diffLines(src1, src2) {
  const a = src1.split('\n'), b = src2.split('\n');
  const diffs = new Set();
  const n = Math.max(a.length, b.length);
  for (let i = 0; i < n; i++) if ((a[i] || '') !== (b[i] || '')) diffs.add(i);
  return diffs;
}

// ── 1 ステップ ────────────────────────────────────────────────────────────────
function step(curSrc, spans, brokenSrc, ed, tgtPool, curL) {
  const lines = curSrc.split('\n');

  // スキャン対象行: エラー span → diff 行 → 全行 の優先順
  let lineSet;
  if (spans.length > 0) {
    lineSet = [...new Set(spans.map(s => s.line).filter(l => l >= 0 && l < lines.length))];
  } else {
    const diffs = diffLines(brokenSrc, curSrc);
    lineSet = diffs.size > 0
      ? [...diffs].filter(l => l >= 0 && l < lines.length)
      : [...Array(Math.min(lines.length, 16)).keys()];
  }

  const pre = [];
  const re = /[A-Za-z_][A-Za-z0-9_]*(?:::[A-Za-z_][A-Za-z0-9_]*)*|\S/g;
  for (const li of lineSet) {
    let m; re.lastIndex = 0;
    while ((m = re.exec(lines[li]))) {
      const origBits = tokBits(m[0]);
      // per-token target: tgtPool の中で最も近い sparse bits
      const tgt = nearestBits(origBits, tgtPool);
      for (const { edited, delta } of batchGrad(m[0], tgt))
        pre.push({ li, col: m.index, tok: m[0], edited, delta });
    }
  }
  pre.sort((a, b) => b.delta - a.delta);

  let best = null, bestL = curL;
  for (const { li, col, tok, edited } of pre.slice(0, TOP_EVAL)) {
    const nl = lines[li].slice(0, col) + edited + lines[li].slice(col + tok.length);
    const ns = [...lines.slice(0, li), nl, ...lines.slice(li + 1)].join('\n');
    const { ok, h, spans: sp } = compile(ns, ed);
    const ch = condH(brokenSrc, ns);
    const l  = L(h, ch);
    if (l < bestL) { bestL = l; best = { src: ns, h, spans: sp, ch, l, tok, edited, li }; }
  }
  return best;
}

// ── gdFix ─────────────────────────────────────────────────────────────────────
function gdFix(fname, brokenSrc, corpus, reason) {
  const ed = edition(brokenSrc);
  let curSrc = brokenSrc;
  if (reason === 'condH')
    for (const d of ALL_RESULTS) { const p = join(d, fname); if (existsSync(p)) { curSrc = readFileSync(p, 'utf-8'); break; } }

  let { ok, h, spans } = compile(curSrc, ed);
  let ch = condH(brokenSrc, curSrc);
  let curL = L(h, ch);

  // tgtPool: per-token target の候補群 (sparse)
  // condH → brokenSrc の各トークン bits / H>0 → corpus top-K 各ドキュメント bits
  const tgtPool = reason === 'condH'
    ? brokenSrc.split(/\s+/).filter(Boolean).map(t => tokBits(t))
    : (()=>{
        const q = curSrc.split(/\s+/).filter(Boolean)
          .reduce((b, t) => { const tb = tokBits(t); for (let i = 0; i < 32; i++) b[i] |= tb[i]; return b; }, new Uint32Array(32));
        return corpus.filter(e => e.fname !== fname)
          .map(e => ({ ...e, s: xnorCount(q, e.bits) }))
          .sort((a, b) => b.s - a.s).slice(0, TOP_K)
          .flatMap(e => e.toks);  // ドキュメント毎のトークン bits 群
      })();

  process.stdout.write(`  [${reason}] H=${h} condH=${ch.toFixed(3)} L=${curL.toFixed(3)}`);

  let s = 0;
  while (s < MAX_STEPS && curL > 1e-9) {
    s++;
    const r = step(curSrc, spans, brokenSrc, ed, tgtPool, curL);
    if (!r) { process.stdout.write(` →stop\n`); break; }
    curSrc = r.src; curL = r.l; h = r.h; spans = r.spans; ch = r.ch; ok = r.h === 0;
    process.stdout.write(` [${s}]${r.tok}→${r.edited}(L=${r.l.toFixed(1)})`);
    if (ok && ch <= THETA_M) break;
  }
  if (ok && ch <= THETA_M) process.stdout.write(` ✓\n`);
  else if (s === MAX_STEPS) process.stdout.write(` →maxstep\n`);
  return { ok, h, ch, src: curSrc, steps: s };
}

// ── corpus (per-doc token bits list) ─────────────────────────────────────────
const allFiles = readdirSync(DATASET).filter(f => f.endsWith('.rs')).sort();
const corpus = [];
for (const fname of allFiles) {
  for (const d of ALL_RESULTS) {
    const p = join(d, fname);
    if (existsSync(p)) {
      const src = readFileSync(p, 'utf-8');
      const toks = src.split(/\s+/).filter(Boolean).map(t => tokBits(t));
      const bits = toks.reduce((b, tb) => { for (let i = 0; i < 32; i++) b[i] |= tb[i]; return b; }, new Uint32Array(32));
      corpus.push({ fname, bits, toks });
      break;
    }
  }
}
console.log(`corpus: ${corpus.length}件\n`);

// ── main ──────────────────────────────────────────────────────────────────────
let nOK = 0; const summary = [];
for (const fname of allFiles) {
  const brokenSrc = readFileSync(join(DATASET, fname), 'utf-8');
  let fixedSrc = null;
  for (const d of ALL_RESULTS) { const p = join(d, fname); if (existsSync(p)) { fixedSrc = readFileSync(p, 'utf-8'); break; } }
  const ed = edition(brokenSrc);
  const { ok, h } = fixedSrc ? compile(fixedSrc, ed) : { ok: false, h: 99 };
  const ch = fixedSrc ? condH(brokenSrc, fixedSrc) : 999;

  if (fixedSrc && ok && ch <= THETA_M) { nOK++; console.log(`✓ ${fname}`); continue; }

  const reason = (!fixedSrc || !ok) ? 'H>0' : 'condH';
  process.stdout.write(`${reason === 'H>0' ? '✗' : '⚠'} ${fname}\n`);
  const r = gdFix(fname, brokenSrc, corpus, reason);
  if (r.ok && r.ch <= THETA_M) { nOK++; writeFileSync(join(OUT_DIR, fname), r.src); }
  summary.push({ fname, tag: r.ok && r.ch <= THETA_M ? '✓' : '✗', r, reason });
}

console.log(`\n${'═'.repeat(64)}`);
console.log(`ensemble11 [XNOR+popcount per-token GD]: ✓=${nOK}/${allFiles.length}`);
console.log(`${'─'.repeat(64)}`);
for (const { fname, tag, r, reason } of summary)
  console.log(`${tag} ${fname.padEnd(52)} H=${r.h} ch=${r.ch.toFixed(2)} (${r.steps}s)[${reason}]`);
console.log(`${'═'.repeat(64)}`);
