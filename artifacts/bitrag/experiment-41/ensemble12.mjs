#!/usr/bin/env node
/**
 * experiment-41 / ensemble12: 離散型勾配降下法
 *
 * 損失関数: L = α·H(compile) + β·H(fix|broken)
 *   H(fix|broken) = H_M(fix∪broken) − H_M(broken)
 *
 * 離散勾配:
 *   編集単位 = 型トークン 1 種を一括置換 (文字単位ではなく token 単位)
 *   ΔL = L(fix after type-subst) − L(fix before)
 *   候補: fix にあって broken にない余剰型 → 最近傍 broken 型 (XNOR+popcount)
 *   試行数: O(extra_types × top3) ≈ 10〜50 回 (1文字編集の 1/100)
 *
 * condH case: 型置換で H(fix|broken) を直接下げる
 * H>0   case: diff 行を broken 版に差し戻して compile を通す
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

const OUT_DIR   = join(__dir, 'results/ensemble12');
const ALPHA     = 10.0;
const BETA      = 1.0;
const THETA_M   = 0.5;
const MAX_STEPS = 30;
const TOP_REPL  = 4;   // 各余剰型に対して試す置換先候補数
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
function tokBits(tok) {
  const hex = nibHex(tok, 6);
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
function xnorCount(a, b) { let n = 0; for (let i = 0; i < 32; i++) n += p32(~(a[i] ^ b[i])); return n; }
function andCount(a, b)  { let n = 0; for (let i = 0; i < 32; i++) { let x = a[i] & b[i]; x -= (x>>>1)&0x55555555; x=(x&0x33333333)+((x>>>2)&0x33333333); n+=(((x+(x>>>4))&0x0f0f0f0f)*0x01010101)>>>24; } return n; }

// ── 型抽出 ───────────────────────────────────────────────────────────────────
// 返り値: Map<typeName, count>
function extractTypeMap(src) {
  const nc = src.replace(/\/\/.*$/mg, '').replace(/\/\*[\s\S]*?\*\//g, '');
  const m  = new Map();
  let r;
  const re = /\b([A-Z][A-Za-z0-9_]{1,40})\b/g;
  while ((r = re.exec(nc))) { m.set(r[1], (m.get(r[1]) || 0) + 1); }
  return m;
}

// ── エントロピー ─────────────────────────────────────────────────────────────
function shannonH(vals) {
  const tot = vals.reduce((s, v) => s + v, 0); if (!tot) return 0;
  let h = 0; for (const v of vals) { if (!v) continue; const p = v / tot; h -= p * Math.log2(p); }
  return h;
}
function gramH(types) {
  if (!types.length) return 0;
  const bs = types.map(t => tokBits(t));
  const v  = [];
  for (let i = 0; i < bs.length; i++) for (let j = 0; j < bs.length; j++) v.push(andCount(bs[i], bs[j]));
  return shannonH(v);
}
function condH(brokenSrc, fixedSrc) {
  const bt = [...extractTypeMap(brokenSrc).keys()];
  const ft = [...extractTypeMap(fixedSrc).keys()];
  const joint = [...new Set([...bt, ...ft])];
  return Math.max(0, gramH(joint) - gramH(bt));
}
function Lfn(h, ch) { return ALPHA * h + BETA * ch; }

// ── コンパイル ────────────────────────────────────────────────────────────────
function edition(src) { return /edition\s*=\s*"2015"/.test(src) ? '2015' : '2021'; }
function compile(src, ed) {
  const tmp = join(tmpdir(), `e41_${Date.now()}_${Math.random().toString(36).slice(2)}.rs`);
  writeFileSync(tmp, src); let ok = false, h = 0, spans = [];
  try { execSync(`rustc --edition ${ed} ${tmp} --error-format=json 2>&1`, { stdio: 'pipe' }); ok = true; }
  catch (e) {
    const out = (e.stdout || e.stderr || '').toString();
    for (const line of out.split('\n')) {
      try {
        const j = JSON.parse(line);
        if (j.level === 'error') { h++; for (const sp of (j.spans || [])) spans.push({ line: sp.line_start - 1, col: sp.column_start - 1 }); }
      } catch {}
    }
  } finally { try { unlinkSync(tmp); } catch {} }
  return { ok, h, spans };
}

// ── 離散勾配: 型置換ステップ ─────────────────────────────────────────────────
// fix にあって broken にない余剰型を broken の最近傍型へ一括置換し、
// ΔL を計算。ΔL < 0 の中で最良のものを返す。
function typeSubstStep(curSrc, brokenSrc, ed, curL) {
  const fixMap    = extractTypeMap(curSrc);
  const brokenMap = extractTypeMap(brokenSrc);
  const brokenArr = [...brokenMap.keys()];
  const brokenBits = brokenArr.map(t => ({ t, b: tokBits(t) }));

  // 余剰型: fix にあって broken にない
  const extra = [...fixMap.keys()].filter(t => !brokenMap.has(t));

  let best = null, bestL = curL;
  for (const et of extra) {
    const ob = tokBits(et);
    // XNOR で最近傍 broken 型を TOP_REPL 個選ぶ
    const repls = brokenBits
      .map(({ t, b }) => ({ t, sim: xnorCount(ob, b) }))
      .sort((a, b) => b.sim - a.sim)
      .slice(0, TOP_REPL);

    // '' (削除) も試す
    const tryCands = [...repls.map(r => r.t), ''];
    for (const to of tryCands) {
      const ns = to
        ? curSrc.replace(new RegExp(`\\b${et}\\b`, 'g'), to)
        : curSrc;  // 削除はコンパイル通らないことが多いので後回し
      if (ns === curSrc) continue;
      const { ok, h, spans } = compile(ns, ed);
      const ch = condH(brokenSrc, ns);
      const l  = Lfn(h, ch);
      if (l < bestL) { bestL = l; best = { src: ns, h, spans, ch, l, from: et, to: to || '(del)' }; }
    }
  }
  return best;
}

// ── 離散勾配: diff 行差し戻しステップ (H>0 用) ───────────────────────────────
// broken と fix の diff 行を 1 行ずつ broken 版に戻して compile が通るか試す
function lineRevertStep(curSrc, brokenSrc, refFixSrc, ed, curL) {
  const cl = curSrc.split('\n');
  const bl = brokenSrc.split('\n');
  const rl = (refFixSrc || brokenSrc).split('\n');

  // diff 行番号 (curSrc vs refFixSrc)
  const diffIdx = [];
  for (let i = 0; i < Math.max(cl.length, rl.length); i++) {
    if ((cl[i] || '') !== (rl[i] || '')) diffIdx.push(i);
  }

  let best = null, bestL = curL;
  for (const li of diffIdx) {
    // 試す行: refFix の行 / broken の行
    for (const newLine of [rl[li], bl[li]].filter(x => x !== undefined)) {
      const nl = [...cl]; nl[li] = newLine;
      const ns = nl.join('\n');
      const { ok, h, spans } = compile(ns, ed);
      const ch = condH(brokenSrc, ns);
      const l  = Lfn(h, ch);
      if (l < bestL) { bestL = l; best = { src: ns, h, spans, ch, l, line: li }; }
    }
  }
  return best;
}

// ── gdFix ─────────────────────────────────────────────────────────────────────
function gdFix(fname, brokenSrc, reason) {
  const ed = edition(brokenSrc);
  let curSrc = brokenSrc;
  let refFix = null;
  if (reason === 'condH' || reason === 'H>0') {
    for (const d of ALL_RESULTS) { const p = join(d, fname); if (existsSync(p)) { refFix = readFileSync(p, 'utf-8'); break; } }
  }
  if (reason === 'condH' && refFix) curSrc = refFix;

  let { ok, h, spans } = compile(curSrc, ed);
  let ch = condH(brokenSrc, curSrc);
  let curL = Lfn(h, ch);

  process.stdout.write(`  [${reason}] H=${h} ch=${ch.toFixed(3)} L=${curL.toFixed(2)}`);

  let s = 0;
  while (s < MAX_STEPS && curL > 1e-9) {
    s++;
    let r = null;
    if (reason === 'condH') {
      r = typeSubstStep(curSrc, brokenSrc, ed, curL);
    } else {
      // H>0: まず型置換、次に行差し戻し
      r = typeSubstStep(curSrc, brokenSrc, ed, curL)
       || lineRevertStep(curSrc, brokenSrc, refFix, ed, curL);
    }
    if (!r) { process.stdout.write(` →stop\n`); break; }
    curSrc = r.src; curL = r.l; h = r.h; spans = r.spans; ch = r.ch;
    process.stdout.write(` [${s}]${r.from || `L${r.line}`}→${r.to || '?'}(L=${r.l.toFixed(1)})`);
    if (h === 0 && ch <= THETA_M) break;
  }
  if (h === 0 && ch <= THETA_M) process.stdout.write(` ✓\n`);
  else if (s === MAX_STEPS) process.stdout.write(` →max\n`);
  return { ok: h === 0, h, ch, src: curSrc, steps: s };
}

// ── main ──────────────────────────────────────────────────────────────────────
const allFiles = readdirSync(DATASET).filter(f => f.endsWith('.rs')).sort();
let nOK = 0; const summary = [];

for (const fname of allFiles) {
  const brokenSrc = readFileSync(join(DATASET, fname), 'utf-8');
  let fixedSrc = null;
  for (const d of ALL_RESULTS) { const p = join(d, fname); if (existsSync(p)) { fixedSrc = readFileSync(p, 'utf-8'); break; } }
  const ed = edition(brokenSrc);
  const { ok, h } = fixedSrc ? compile(fixedSrc, ed) : { ok: false, h: 99 };
  const ch = fixedSrc ? condH(brokenSrc, fixedSrc) : 999;

  if (fixedSrc && ok && ch <= THETA_M) { nOK++; process.stdout.write(`✓ ${fname}\n`); continue; }

  const reason = (!fixedSrc || !ok) ? 'H>0' : 'condH';
  process.stdout.write(`${reason === 'H>0' ? '✗' : '⚠'} ${fname}\n`);
  const r = gdFix(fname, brokenSrc, reason);
  if (r.ok && r.ch <= THETA_M) { nOK++; writeFileSync(join(OUT_DIR, fname), r.src); }
  summary.push({ fname, tag: r.ok && r.ch <= THETA_M ? '✓' : '✗', r, reason });
}

console.log(`\n${'═'.repeat(64)}`);
console.log(`ensemble12 [離散型勾配降下 type-subst]: ✓=${nOK}/${allFiles.length}`);
console.log(`${'─'.repeat(64)}`);
for (const { fname, tag, r, reason } of summary)
  console.log(`${tag} ${fname.padEnd(52)} H=${r.h} ch=${r.ch.toFixed(2)} (${r.steps}s)[${reason}]`);
console.log(`${'═'.repeat(64)}`);
