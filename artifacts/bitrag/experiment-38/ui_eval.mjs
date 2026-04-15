// experiment-38: rustc UI test suite による構文チェッカー評価
// rust-lang/rust/tests/ui/type/ の56ファイルに対して
// 期待エラー(*.stderr) vs 実際の rustc 出力を比較

import { readFileSync, readdirSync, existsSync } from 'fs';
import { join } from 'path';
import { execSync } from 'child_process';
import { writeFileSync, unlinkSync } from 'fs';
import { tmpdir } from 'os';

const DIR = './rust_ui_dataset';

// ── *.stderr からエラーコードを抽出 ─────────────────────────
function extractExpectedCodes(stderrPath) {
  if (!existsSync(stderrPath)) return [];
  const txt = readFileSync(stderrPath, 'utf-8');
  return [...new Set([...txt.matchAll(/error\[E(\d+)\]/g)].map(m => `E${m[1]}`))];
}

// ── 環境差の動的検出 ────────────────────────────────────────
function detectEnv(src) {
  // 1. edition: ファイル内ディレクティブ or デフォルト 2021
  const edMatch = src.match(/^\/\/\s*edition:\s*(\d+)/m);
  const edition = edMatch ? edMatch[1] : '2021';

  // 2. crate-type: fn main() があれば bin、なければ lib
  const hasMain = /\bfn\s+main\s*\(/.test(src);
  const crateType = hasMain ? 'bin' : 'lib';

  // 3. nightly feature gate (#![feature(...)]) の検出
  const features = [...src.matchAll(/#!\[feature\(([^)]+)\)\]/g)].map(m=>m[1].trim());
  const isNightly = features.length > 0;

  // 4. E0554 (unstable feature gate) は nightly 構文由来 → 無視
  // E0601 (main not found) は lib で回避済み
  const ignoreCodesFn = isNightly
    ? (codes) => codes.filter(c => c !== 'E0554')
    : (codes) => codes;

  return { edition, crateType, isNightly, features, ignoreCodesFn };
}

// ── .rs ファイルを rustc で直接チェック ────────────────────
function checkFile(rsPath) {
  const src = readFileSync(rsPath, 'utf-8');
  const { edition, crateType, ignoreCodesFn } = detectEnv(src);

  // UI テスト用アノテーションを除去
  const cleaned = src
    .replace(/^\/\/\s*compile-flags:.*$/mg, '')
    .replace(/^\/\/\s*edition:.*$/mg, '')
    .replace(/^\/\/[~@!\[].*/mg, '');

  const tmp = join(tmpdir(), `ui_${process.pid}_${Date.now()}.rs`);
  writeFileSync(tmp, cleaned, 'utf-8');

  let stderr = '', exitCode = 0;
  try {
    execSync(
      `rustc --edition ${edition} --crate-type ${crateType} --cap-lints allow ` +
      `--emit=metadata -o ${tmp}.meta ${tmp}`,
      { timeout: 10000, encoding: 'utf-8', stdio: ['pipe','pipe','pipe'] }
    );
  } catch (e) {
    exitCode = e.status ?? 1;
    stderr = (e.stderr ?? '') + (e.stdout ?? '');
  }

  // クリーンアップ
  for (const f of [tmp, tmp+'.meta', tmp+'.d']) {
    try { unlinkSync(f); } catch {}
  }

  const rawCodes  = [...new Set([...stderr.matchAll(/error\[E(\d+)\]/g)].map(m=>`E${m[1]}`))];
  const actualCodes = ignoreCodesFn(rawCodes);
  // E0601 (no main): lib 化で除去済み。E0463 (crate not found) も環境差
  const filteredCodes = actualCodes.filter(c => c !== 'E0601' && c !== 'E0463');
  // bare "error:" (E0xxx なし) は環境差由来のため無視 → E0xxx コードのみで判定
  const exitFiltered = filteredCodes.length > 0 ? 1 : 0;

  return { exitCode: exitFiltered, actualCodes: filteredCodes, stderr, edition, crateType };
}

// ── 評価ループ ───────────────────────────────────────────────
const files = readdirSync(DIR).filter(f=>f.endsWith('.rs')).sort();

console.log(`═══ experiment-38: rustc UI type tests 評価 ═══`);
console.log(`ファイル数: ${files.length}\n`);

const rows = [];
for (const f of files) {
  const rsPath   = join(DIR, f);
  const errPath  = join(DIR, f.replace(/\.rs$/, '.stderr'));
  const expected = extractExpectedCodes(errPath);
  const { exitCode, actualCodes, hasParseSyntaxErr } = checkFile(rsPath);

  // 判定
  const caught   = exitCode !== 0;          // rustc がエラーを検出したか
  const hasExp   = expected.length > 0;     // stderr に期待エラーがあるか
  const matched  = actualCodes.filter(c => expected.includes(c));
  const missed   = expected.filter(c  => !actualCodes.includes(c));
  const extra    = actualCodes.filter(c  => !expected.includes(c));

  const verdict = !hasExp && !caught  ? 'OK_CLEAN'   // 期待なし・エラーなし
                : !hasExp &&  caught  ? 'FP'         // 期待なし・誤検出
                :  hasExp && !caught  ? 'FN'         // 期待あり・検出漏れ
                :                      'TP';         // 期待あり・検出あり

  const label = verdict==='TP' ? '✓' : verdict==='FN' ? '✗' : verdict==='FP' ? '!' : '·';
  console.log(`${label} ${f.padEnd(52)} exp=[${expected.join(',')}]  got=[${actualCodes.join(',')}]`);
  rows.push({ f, verdict, expected, actualCodes, matched, missed, extra });
}

// ── サマリ ──────────────────────────────────────────────────
const counts = { TP:0, FN:0, FP:0, OK_CLEAN:0 };
for (const r of rows) counts[r.verdict]++;

const precision = counts.TP / (counts.TP + counts.FP) || 0;
const recall    = counts.TP / (counts.TP + counts.FN) || 0;
const f1        = precision+recall ? 2*precision*recall/(precision+recall) : 0;

console.log(`\n${'═'.repeat(60)}`);
console.log(`TP (正検出)  : ${counts.TP}`);
console.log(`FN (検出漏れ): ${counts.FN}`);
console.log(`FP (誤検出)  : ${counts.FP}`);
console.log(`OK_CLEAN     : ${counts.OK_CLEAN}`);
console.log(`Precision: ${precision.toFixed(3)}  Recall: ${recall.toFixed(3)}  F1: ${f1.toFixed(3)}`);

// ── FN (見逃し) 詳細 ─────────────────────────────────────────
const fns = rows.filter(r=>r.verdict==='FN');
if (fns.length) {
  console.log(`\n─ FN 詳細 (${fns.length}件) ─`);
  for (const r of fns) {
    console.log(`  ${r.f}`);
    console.log(`    期待: [${r.expected.join(',')}]  missed: [${r.missed.join(',')}]`);
  }
}

// ── エラーコード別集計 ──────────────────────────────────────
console.log(`\n─ 期待エラーコード分布 ─`);
const codeDist = new Map();
for (const r of rows) for (const c of r.expected) codeDist.set(c,(codeDist.get(c)??0)+1);
for (const [c,n] of [...codeDist.entries()].sort((a,b)=>b[1]-a[1])) {
  console.log(`  ${c}: ${n} ファイル`);
}
