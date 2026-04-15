#!/usr/bin/env node
/**
 * experiment-42 / ensemble13: XNOR Gram行列の二乗解析
 *
 * GD前後の V·Vᵀ (n×n Gram行列) と Vᵀ·V (1024×1024 bit共起行列) を
 * 二乗し、シャノンエントロピー・フロベニウスノルム・トレース・最大固有値を
 * GD前後で比較することで、GDが型空間の2次構造を保存したかを評価する。
 *
 * Rust バイナリ (xnor_gram_sq) を各ファイルペアに対して呼び出す。
 */

import { execSync, spawnSync } from 'child_process';
import { readFileSync, writeFileSync, readdirSync, mkdirSync, existsSync } from 'fs';
import { join, dirname } from 'path';
import { fileURLToPath } from 'url';

const __dir   = dirname(fileURLToPath(import.meta.url));
const E39     = join(__dir, '../experiment-39');
const DATASET = join(__dir, '../experiment-38/rust_ui_dataset');
const BINARY  = join(__dir, 'target/release/xnor_gram_sq');
const OUT_DIR = join(__dir, 'results/ensemble13');

// E41 / E39 の結果ディレクトリ (優先順)
const ALL_RESULTS = [
  'results/ensemble12',
  'fixed', 'fixed_llm',
  'results/fixed_llm_gpt-oss-120b',
  'results/fixed_llm_qwen-3-235b',
  'results/ensemble',
  'results/ensemble2',
  'results/sequential',
  'results/ensemble4',
  'results/ensemble5',
  'results/ensemble6',
  'results/ensemble7',
  'results/ensemble8',
  'results/ensemble9',
  'results/ensemble10',
].map(d => {
  // ensemble12 は experiment-41 の下、それ以外は experiment-39
  if (d === 'results/ensemble12') return join(__dir, '../experiment-41', d);
  return join(E39, d);
});

mkdirSync(OUT_DIR, { recursive: true });

// ── バイナリ確認 ──────────────────────────────────────────────────────────────
if (!existsSync(BINARY)) {
  console.error(`Rust バイナリが見つかりません: ${BINARY}`);
  console.error('先に `cargo build --release` を実行してください。');
  process.exit(1);
}

// ── fixed ファイルを探す ───────────────────────────────────────────────────────
function findFixed(fname) {
  for (const d of ALL_RESULTS) {
    const p = join(d, fname);
    if (existsSync(p)) return p;
  }
  return null;
}

// ── 指標の差分レポート文字列 ──────────────────────────────────────────────────
function fmtDelta(d) {
  return `H=${d.entropy >= 0 ? '+' : ''}${d.entropy.toFixed(3)} ` +
         `F=${d.frobenius >= 0 ? '+' : ''}${d.frobenius.toFixed(2)} ` +
         `tr=${d.trace >= 0 ? '+' : ''}${d.trace.toFixed(2)} ` +
         `λ=${d.max_eigenvalue >= 0 ? '+' : ''}${d.max_eigenvalue.toFixed(3)}`;
}

// ── main ──────────────────────────────────────────────────────────────────────
const allFiles = readdirSync(DATASET)
  .filter(f => f.endsWith('.rs'))
  .sort();

const summaryRows = [];
let nFixed = 0;
let nSelf  = 0;

console.log('experiment-42 / ensemble13: XNOR Gram行列の二乗解析');
console.log(`${'═'.repeat(72)}`);
console.log(`データセット: ${allFiles.length} ファイル`);
console.log(`バイナリ:     ${BINARY}`);
console.log(`${'─'.repeat(72)}`);

const allResults = [];

for (const fname of allFiles) {
  const brokenPath = join(DATASET, fname);
  const fixedPath  = findFixed(fname);
  const hasFix     = fixedPath !== null;

  if (hasFix) nFixed++;
  else        nSelf++;

  const effectiveFix = fixedPath || brokenPath;
  const outJson = join(OUT_DIR, fname.replace('.rs', '.json'));

  process.stdout.write(`  ${hasFix ? '✓' : '·'} ${fname.padEnd(56)}`);

  // Rust バイナリ呼び出し
  const res = spawnSync(BINARY, [brokenPath, effectiveFix, outJson], {
    encoding: 'utf-8',
    timeout: 120_000,
  });

  if (res.status !== 0) {
    process.stdout.write(` ERROR\n`);
    if (res.stderr) process.stderr.write(res.stderr + '\n');
    continue;
  }

  // JSON 読み込み
  let result;
  try {
    result = JSON.parse(readFileSync(outJson, 'utf-8'));
  } catch (e) {
    process.stdout.write(` JSON parse error\n`);
    continue;
  }

  allResults.push({ fname, hasFix, result });

  // デルタ表示
  const dvvt = result.delta_vvt;
  const dvvtsq = result.delta_vvt_sq;
  const dvtv = result.delta_vtv;
  const dvtvsq = result.delta_vtv_sq;

  process.stdout.write('\n');
  process.stdout.write(`    ΔVVᵀ    ${fmtDelta(dvvt)}\n`);
  process.stdout.write(`    Δ(VVᵀ)² ${fmtDelta(dvvtsq)}\n`);
  process.stdout.write(`    ΔVᵀV    ${fmtDelta(dvtv)}\n`);
  process.stdout.write(`    Δ(VᵀV)² ${fmtDelta(dvtvsq)}\n`);

  summaryRows.push({
    fname,
    hasFix,
    n_before: result.before.n_types,
    n_after:  result.after.n_types,
    delta_vvt:    dvvt,
    delta_vvt_sq: dvvtsq,
    delta_vtv:    dvtv,
    delta_vtv_sq: dvtvsq,
  });
}

// ── 集計 ─────────────────────────────────────────────────────────────────────
const fixed_rows = summaryRows.filter(r => r.hasFix);

function avg(arr, fn) {
  if (!arr.length) return 0;
  return arr.reduce((s, x) => s + fn(x), 0) / arr.length;
}

const aggregate = {
  n_files:       allFiles.length,
  n_with_fix:    nFixed,
  n_self_pair:   nSelf,
  fixed_pairs: {
    avg_delta_vvt: {
      entropy:       avg(fixed_rows, r => r.delta_vvt.entropy),
      frobenius:     avg(fixed_rows, r => r.delta_vvt.frobenius),
      trace:         avg(fixed_rows, r => r.delta_vvt.trace),
      max_eigenvalue: avg(fixed_rows, r => r.delta_vvt.max_eigenvalue),
    },
    avg_delta_vvt_sq: {
      entropy:       avg(fixed_rows, r => r.delta_vvt_sq.entropy),
      frobenius:     avg(fixed_rows, r => r.delta_vvt_sq.frobenius),
      trace:         avg(fixed_rows, r => r.delta_vvt_sq.trace),
      max_eigenvalue: avg(fixed_rows, r => r.delta_vvt_sq.max_eigenvalue),
    },
    avg_delta_vtv: {
      entropy:       avg(fixed_rows, r => r.delta_vtv.entropy),
      frobenius:     avg(fixed_rows, r => r.delta_vtv.frobenius),
      trace:         avg(fixed_rows, r => r.delta_vtv.trace),
      max_eigenvalue: avg(fixed_rows, r => r.delta_vtv.max_eigenvalue),
    },
    avg_delta_vtv_sq: {
      entropy:       avg(fixed_rows, r => r.delta_vtv_sq.entropy),
      frobenius:     avg(fixed_rows, r => r.delta_vtv_sq.frobenius),
      trace:         avg(fixed_rows, r => r.delta_vtv_sq.trace),
      max_eigenvalue: avg(fixed_rows, r => r.delta_vtv_sq.max_eigenvalue),
    },
  },
  rows: summaryRows,
};

const summaryPath = join(OUT_DIR, 'summary.json');
writeFileSync(summaryPath, JSON.stringify(aggregate, null, 2));

// ── 最終レポート ──────────────────────────────────────────────────────────────
console.log(`\n${'═'.repeat(72)}`);
console.log(`ensemble13: GD前後 2次Gram構造解析`);
console.log(`  ファイル数: ${allFiles.length}  (fix有: ${nFixed}  self-pair: ${nSelf})`);
console.log(`${'─'.repeat(72)}`);

if (fixed_rows.length > 0) {
  const ag = aggregate.fixed_pairs;
  console.log(`fix有りペア ${fixed_rows.length} 件の平均Δ:`);
  console.log(`  VVᵀ:    ${fmtDelta(ag.avg_delta_vvt)}`);
  console.log(`  (VVᵀ)²: ${fmtDelta(ag.avg_delta_vvt_sq)}`);
  console.log(`  VᵀV:    ${fmtDelta(ag.avg_delta_vtv)}`);
  console.log(`  (VᵀV)²: ${fmtDelta(ag.avg_delta_vtv_sq)}`);
  console.log();

  // 2次構造保存の判定
  const vvtH_preserved  = Math.abs(ag.avg_delta_vvt_sq.entropy) < 0.5;
  const vtvH_preserved  = Math.abs(ag.avg_delta_vtv_sq.entropy) < 0.5;
  const vvtF_change     = ag.avg_delta_vvt_sq.frobenius;
  const vtvF_change     = ag.avg_delta_vtv_sq.frobenius;

  console.log(`型空間2次構造の保存評価 (fix有りペア):`);
  console.log(`  (VVᵀ)² エントロピー変化 ${vvtH_preserved ? '小 → 保存' : '大 → 変化'} (Δ=${ag.avg_delta_vvt_sq.entropy.toFixed(4)})`);
  console.log(`  (VᵀV)² エントロピー変化 ${vtvH_preserved ? '小 → 保存' : '大 → 変化'} (Δ=${ag.avg_delta_vtv_sq.entropy.toFixed(4)})`);
  console.log(`  (VVᵀ)² フロベニウス変化: ${vvtF_change >= 0 ? '+' : ''}${vvtF_change.toFixed(2)}`);
  console.log(`  (VᵀV)² フロベニウス変化: ${vtvF_change >= 0 ? '+' : ''}${vtvF_change.toFixed(2)}`);
}

console.log(`${'─'.repeat(72)}`);
console.log(`結果: ${OUT_DIR}/`);
console.log(`集計: ${summaryPath}`);
console.log(`${'═'.repeat(72)}`);
