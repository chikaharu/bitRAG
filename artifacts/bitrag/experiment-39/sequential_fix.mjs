#!/usr/bin/env node
/**
 * experiment-39.3: per-error 逐次適用
 *
 * ループ:
 *   rustc --error-format=json → 先頭エラースパン1件取得
 *   → LLM でそのスパンだけ修正 → パッチ適用
 *   → verify → H=0 なら終了、H>0 なら次ループ
 *   MAX_ITER 回で打ち切り
 */

import { execSync } from 'child_process';
import { readFileSync, writeFileSync, readdirSync, mkdirSync, unlinkSync } from 'fs';
import { join } from 'path';
import { tmpdir } from 'os';
import OpenAI from 'openai';

const DATASET = '../experiment-38/rust_ui_dataset';
const AUTOFIX = './fixed';
const GPT_DIR = './results/fixed_llm_gpt-oss-120b';
const ENS2_DIR = './results/ensemble2';
const OUT_DIR = './results/sequential';
mkdirSync(OUT_DIR, { recursive: true });

const client = new OpenAI({
  baseURL: 'https://api.cerebras.ai/v1',
  apiKey:  process.env.CEREBRAS_API_KEY,
});

const MODEL    = 'gpt-oss-120b';
const CTX      = 5;   // 前後コンテキスト行数
const MAX_ITER = 12;  // 最大イテレーション

// ── rustc: 先頭エラースパン1件 ───────────────────────────────
function firstErrorSpan(src, edition) {
  const hasMain = /\bfn\s+main\s*\(/.test(src);
  const ct = hasMain ? 'bin' : 'lib';
  const cleaned = src
    .replace(/^\/\/\s*compile-flags:.*$/mg, '')
    .replace(/^\/\/\s*edition:.*$/mg, '')
    .replace(/^\/\/[~@!\[].*/mg, '');
  const tmp = join(tmpdir(), `sq_${process.pid}_${Date.now()}.rs`);
  writeFileSync(tmp, cleaned, 'utf-8');
  let stderr = '';
  try {
    execSync(
      `rustc --edition ${edition} --crate-type ${ct} --error-format=json --cap-lints allow --emit=metadata -o ${tmp}.meta ${tmp}`,
      { timeout: 10000, encoding: 'utf-8', stdio: ['pipe','pipe','pipe'] }
    );
  } catch (e) { stderr = (e.stderr ?? '') + (e.stdout ?? ''); }
  try { unlinkSync(tmp); unlinkSync(tmp+'.meta'); } catch {}

  for (const line of stderr.split('\n')) {
    if (!line.startsWith('{')) continue;
    let obj; try { obj = JSON.parse(line); } catch { continue; }
    if (obj.level !== 'error') continue;
    const code = obj.code?.code ?? '';
    if (['E0554','E0463','E0601'].includes(code)) continue;
    for (const sp of (obj.spans ?? [])) {
      if (!sp.is_primary) continue;
      return {
        code,
        message: obj.message,
        label:   sp.label ?? '',
        lineStart: sp.line_start,
        lineEnd:   sp.line_end,
      };
    }
  }
  return null;
}

// ── rustc verify ────────────────────────────────────────────
function verify(src, edition) {
  const hasMain = /\bfn\s+main\s*\(/.test(src);
  const ct = hasMain ? 'bin' : 'lib';
  const tmp = join(tmpdir(), `vq_${process.pid}_${Date.now()}.rs`);
  writeFileSync(tmp, src, 'utf-8');
  let ok = false, codes = [];
  try {
    execSync(
      `rustc --edition ${edition} --crate-type ${ct} --cap-lints allow --emit=metadata -o ${tmp}.meta ${tmp}`,
      { timeout: 10000, encoding: 'utf-8', stdio: ['pipe','pipe','pipe'] }
    );
    ok = true;
  } catch (e) {
    const s = (e.stderr ?? '') + (e.stdout ?? '');
    codes = [...new Set([...s.matchAll(/error\[E(\d+)\]/g)].map(m => `E${m[1]}`))];
  }
  try { unlinkSync(tmp); unlinkSync(tmp+'.meta'); } catch {}
  return { ok, codes };
}

// ── LLM: スパン1件を修正 ─────────────────────────────────────
async function fixSpan(span, contextText) {
  const prompt = `Rust コンパイルエラーを1件修正してください。

## エラー
${span.code ? `[${span.code}] ` : ''}${span.message}
${span.label ? `詳細: ${span.label}` : ''}

## 該当箇所 (>>> が問題の行)
\`\`\`rust
${contextText}
\`\`\`

## 指示
- >>> の行だけを修正してください
- 修正後のコード全体(>>>でない行も含む)を出力してください
- \`\`\` やコメントは不要です`;

  const res = await client.chat.completions.create({
    model: MODEL,
    messages: [{ role: 'user', content: prompt }],
    max_tokens: 600,
    temperature: 0,
  });
  const raw = res.choices[0]?.message?.content ?? '';
  const m = raw.match(/```(?:rust)?\n?([\s\S]*?)```/);
  return (m ? m[1] : raw).trim();
}

// ── 逐次ループ ───────────────────────────────────────────────
function detectEdition(src) {
  return /edition\s*=\s*"2018"/.test(src) ? '2018'
       : /edition\s*=\s*"2015"/.test(src) ? '2015'
       : '2021';
}

// 対象: 全モデルで未解決 (autofix/gpt/ensemble2 になし)
const solved = new Set([
  ...readdirSync(AUTOFIX),
  ...readdirSync(GPT_DIR),
  ...readdirSync(ENS2_DIR),
]);
const allFiles = readdirSync(DATASET).filter(f => f.endsWith('.rs')).sort();
const targets = allFiles.filter(f => !solved.has(f));

console.log(`対象: ${targets.length} ファイル\n`);

// ── ファイル単位の逐次修正ループ ─────────────────────────────
async function processFile(f) {
  let src = readFileSync(join(DATASET, f), 'utf-8');
  const edition = detectEdition(src);

  if (verify(src, edition).ok) return { f, success: false, skip: true };

  const log = [];
  let success = false;

  for (let iter = 0; iter < MAX_ITER; iter++) {
    const span = firstErrorSpan(src, edition);
    if (!span) { log.push(`iter${iter+1}: スパンなし → 終了`); break; }

    const lines = src.split('\n');
    const from  = Math.max(0, span.lineStart - 1 - CTX);
    const to    = Math.min(lines.length, span.lineEnd + CTX);
    const ctxText = lines.slice(from, to)
      .map((l, i) => {
        const ln = from + i + 1;
        return `${(ln >= span.lineStart && ln <= span.lineEnd) ? '>>>' : '   '} ${String(ln).padStart(4)}: ${l}`;
      }).join('\n');

    let fixed;
    try { fixed = await fixSpan(span, ctxText); }
    catch (e) { log.push(`iter${iter+1}: API error: ${e.message}`); break; }

    const patched = [
      ...lines.slice(0, from),
      ...fixed.split('\n'),
      ...lines.slice(to),
    ].join('\n');

    const { ok, codes } = verify(patched, edition);
    log.push(`iter${iter+1}: [${span.code || '?'}] ${span.message.slice(0,40)} → ${ok ? 'H=0 ✓' : `H>0 ${JSON.stringify(codes)}`}`);

    if (ok) { success = true; src = patched; break; }

    const prevCodes = verify(src, edition).codes;
    if (codes.length <= prevCodes.length) src = patched;
  }

  return { f, success, src, log };
}

// ── ファイル並列実行 ─────────────────────────────────────────
const results = await Promise.all(targets.map(processFile));

let nSolved = 0;
for (const { f, success, src, log, skip } of results) {
  if (skip) continue;
  console.log(`\n  ── ${f}`);
  for (const l of log) console.log(`    ${l}`);
  if (success) {
    nSolved++;
    writeFileSync(join(OUT_DIR, f), src);
    console.log(`  → ✓ H=0`);
  } else {
    const { codes } = verify(src, detectEdition(src));
    console.log(`  → ✗ H>0 残エラー: ${JSON.stringify(codes)}`);
  }
}

console.log(`\n════════════════════════════════════════════════════════════`);
console.log(`逐次修正 (ファイル並列): ${nSolved} / ${targets.length}`);
console.log(`════════════════════════════════════════════════════════════`);
