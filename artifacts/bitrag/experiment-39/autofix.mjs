// experiment-39: H(fix|error_json) = 0 — rustc JSON suggestion による自動修正
// エラー .rs → rustc --error-format=json → suggested_replacement 抽出
// → byte 位置でパッチ適用 → 修正後コードを検証

import { execSync } from 'child_process';
import { readFileSync, writeFileSync, unlinkSync, readdirSync, mkdirSync } from 'fs';
import { join } from 'path';
import { tmpdir } from 'os';

const DATASET = '../experiment-38/rust_ui_dataset';
const OUT_DIR = './fixed';
mkdirSync(OUT_DIR, { recursive: true });

// ── 1. rustc JSON からサジェスト収集 ────────────────────────
function collectFixes(src, rsPath, edition, crateType) {
  const tmp = join(tmpdir(), `fix_${process.pid}_${Date.now()}.rs`);
  // UI テストアノテーションを除去
  const cleaned = src
    .replace(/^\/\/\s*compile-flags:.*$/mg, '')
    .replace(/^\/\/\s*edition:.*$/mg, '')
    .replace(/^\/\/[~@!\[].*/mg, '');
  writeFileSync(tmp, cleaned, 'utf-8');

  let raw = '';
  try {
    execSync(
      `rustc --edition ${edition} --crate-type ${crateType} ` +
      `--cap-lints allow --error-format=json --emit=metadata -o ${tmp}.meta ${tmp}`,
      { timeout: 10000, encoding: 'utf-8', stdio: ['pipe','pipe','pipe'] }
    );
  } catch(e) {
    raw = (e.stderr ?? '') + (e.stdout ?? '');
  }
  try { unlinkSync(tmp); unlinkSync(tmp+'.meta'); } catch {}

  // JSON 行を解析 → span.suggested_replacement を収集
  const fixes = [];
  for (const line of raw.split('\n')) {
    let j; try { j = JSON.parse(line); } catch { continue; }
    if (!j || (j.level !== 'error' && j.level !== 'help')) continue;
    const allSpans = [
      ...(j.spans ?? []),
      ...(j.children ?? []).flatMap(c => c.spans ?? []),
    ];
    for (const sp of allSpans) {
      if (sp.suggested_replacement == null) continue;
      // ファイルパスが一致するものだけ (他ファイルの提案を除外)
      if (!sp.file_name.includes(process.pid.toString())) continue;
      fixes.push({
        lo:  sp.byte_start,
        hi:  sp.byte_end,
        rep: sp.suggested_replacement,
        msg: j.message.slice(0, 60),
      });
    }
  }
  return { cleaned, fixes };
}

// ── 2. 修正パッチ適用 (後ろから順に適用) ─────────────────────
function applyFixes(src, fixes) {
  // 重複排除 + byte 降順ソート (後ろから適用で位置ズレを防ぐ)
  const seen = new Set();
  const unique = fixes.filter(f => {
    const k = `${f.lo}:${f.hi}:${f.rep}`;
    if (seen.has(k)) return false;
    seen.add(k); return true;
  }).sort((a, b) => b.lo - a.lo || b.hi - a.hi);

  const buf = Buffer.from(src, 'utf-8');
  let result = buf;
  for (const { lo, hi, rep } of unique) {
    const repBuf = Buffer.from(rep, 'utf-8');
    result = Buffer.concat([result.slice(0, lo), repBuf, result.slice(hi)]);
  }
  return result.toString('utf-8');
}

// ── 3. 修正後コードの検証 ──────────────────────────────────
function verify(fixedSrc, edition, crateType) {
  const tmp = join(tmpdir(), `ver_${process.pid}_${Date.now()}.rs`);
  writeFileSync(tmp, fixedSrc, 'utf-8');
  let ok = false, codes = [];
  try {
    execSync(
      `rustc --edition ${edition} --crate-type ${crateType} ` +
      `--cap-lints allow --emit=metadata -o ${tmp}.meta ${tmp}`,
      { timeout: 10000, encoding: 'utf-8', stdio: ['pipe','pipe','pipe'] }
    );
    ok = true;
  } catch(e) {
    const s = (e.stderr ?? '') + (e.stdout ?? '');
    codes = [...new Set([...s.matchAll(/error\[E(\d+)\]/g)].map(m=>`E${m[1]}`))];
  }
  try { unlinkSync(tmp); unlinkSync(tmp+'.meta'); } catch {}
  return { ok, codes };
}

// ── 4. 環境検出 ────────────────────────────────────────────
function detectEnv(src) {
  const edMatch = src.match(/^\/\/\s*edition:\s*(\d+)/m);
  const edition = edMatch ? edMatch[1] : '2021';
  const crateType = /\bfn\s+main\s*\(/.test(src) ? 'bin' : 'lib';
  return { edition, crateType };
}

// ── 5. メインループ ────────────────────────────────────────
const files = readdirSync(DATASET).filter(f => f.endsWith('.rs')).sort();

console.log('═══ experiment-39: H(fix|error)=0 自動修正 ═══');
console.log(`ファイル: ${files.length}\n`);

let nFixes = 0, nVerified = 0, nPartial = 0, nNoFix = 0;

for (const f of files) {
  const src = readFileSync(join(DATASET, f), 'utf-8');
  const { edition, crateType } = detectEnv(src);
  const { cleaned, fixes } = collectFixes(src, f, edition, crateType);

  if (fixes.length === 0) {
    console.log(`· ${f.padEnd(52)} 修正提案なし`);
    nNoFix++;
    continue;
  }

  const fixed = applyFixes(cleaned, fixes);
  const { ok, codes } = verify(fixed, edition, crateType);

  const label = ok ? '✓' : codes.length === 0 ? '~' : '△';
  const detail = ok
    ? `完全修正 (${fixes.length}箇所)`
    : codes.length === 0
      ? `構文 OK・意味エラー残 (${fixes.length}箇所)`
      : `残エラー [${codes.join(',')}] (${fixes.length}箇所)`;

  console.log(`${label} ${f.padEnd(52)} ${detail}`);

  if (ok) {
    writeFileSync(join(OUT_DIR, f), fixed, 'utf-8');
    nVerified++;
  } else if (codes.length === 0) {
    nPartial++;
  } else {
    nFixes++;
  }
}

console.log(`\n${'═'.repeat(60)}`);
console.log(`完全修正 (exit 0)   : ${nVerified}`);
console.log(`部分修正 (E0xxx残)  : ${nFixes}`);
console.log(`意味残 (bare error) : ${nPartial}`);
console.log(`提案なし            : ${nNoFix}`);
console.log(`\n修正済みファイル → ${OUT_DIR}/`);
