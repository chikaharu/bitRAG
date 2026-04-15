#!/usr/bin/env node
/**
 * experiment-39.2: per-error 並列 LLM パッチ
 *
 * 戦略:
 *   rustc --error-format=json → エラースパン1件ずつ抽出
 *   各スパン → LLM (並列 Promise.all) → 修正行のみ返させる
 *   パッチを行番号降順に適用 (下から上で offset ずれを回避)
 *   verify → H=0 なら確定
 *
 * モデル: gpt-oss-120b (最優秀)
 */

import { execSync } from 'child_process';
import { readFileSync, writeFileSync, readdirSync, mkdirSync, existsSync, unlinkSync } from 'fs';
import { join } from 'path';
import { tmpdir } from 'os';
import OpenAI from 'openai';

const DATASET = '../experiment-38/rust_ui_dataset';
const AUTOFIX = './fixed';
const GPT_DIR = './results/fixed_llm_gpt-oss-120b';
const OUT_DIR = './results/ensemble2';
mkdirSync(OUT_DIR, { recursive: true });

const client = new OpenAI({
  baseURL: 'https://api.cerebras.ai/v1',
  apiKey:  process.env.CEREBRAS_API_KEY,
});

const MODEL = 'gpt-oss-120b';
const CTX_LINES = 5; // エラー行の前後コンテキスト

// ── rustc エラースパン取得 (JSON形式) ────────────────────────
function getErrorSpans(src, edition) {
  const hasMain = /\bfn\s+main\s*\(/.test(src);
  const ct = hasMain ? 'bin' : 'lib';
  const cleaned = src
    .replace(/^\/\/\s*compile-flags:.*$/mg, '')
    .replace(/^\/\/\s*edition:.*$/mg, '')
    .replace(/^\/\/[~@!\[].*/mg, '');
  const tmp = join(tmpdir(), `e2_${process.pid}_${Date.now()}.rs`);
  writeFileSync(tmp, cleaned, 'utf-8');

  let stderr = '';
  try {
    execSync(
      `rustc --edition ${edition} --crate-type ${ct} --error-format=json --cap-lints allow --emit=metadata -o ${tmp}.meta ${tmp}`,
      { timeout: 10000, encoding: 'utf-8', stdio: ['pipe','pipe','pipe'] }
    );
  } catch (e) { stderr = (e.stderr ?? '') + (e.stdout ?? ''); }
  try { unlinkSync(tmp); unlinkSync(tmp+'.meta'); } catch {}

  // JSON行をパース、primaryスパンのみ抽出
  const spans = [];
  for (const line of stderr.split('\n')) {
    if (!line.startsWith('{')) continue;
    let obj;
    try { obj = JSON.parse(line); } catch { continue; }
    if (obj.level !== 'error') continue;
    const code = obj.code?.code ?? '';
    // 環境差エラーはスキップ
    if (['E0554','E0463','E0601'].includes(code)) continue;

    for (const sp of (obj.spans ?? [])) {
      if (!sp.is_primary) continue;
      spans.push({
        code,
        message: obj.message,
        rendered: obj.rendered ?? '',
        lineStart: sp.line_start,
        lineEnd:   sp.line_end,
        colStart:  sp.column_start,
        colEnd:    sp.column_end,
        label:     sp.label ?? '',
      });
    }
  }
  return spans;
}

// ── エラースパン周辺行を抽出 ─────────────────────────────────
function extractContext(lines, lineStart, lineEnd) {
  const from = Math.max(0, lineStart - 1 - CTX_LINES);
  const to   = Math.min(lines.length, lineEnd + CTX_LINES);
  return {
    from,    // 0-indexed
    to,
    text: lines.slice(from, to)
      .map((l, i) => {
        const ln = from + i + 1; // 1-indexed
        const mark = (ln >= lineStart && ln <= lineEnd) ? '>>>' : '   ';
        return `${mark} ${String(ln).padStart(4)}: ${l}`;
      })
      .join('\n'),
  };
}

// ── 1エラー1LLMコール ────────────────────────────────────────
async function fixSpan(span, context) {
  const prompt = `Rust コンパイルエラーを修正してください。

## エラー
${span.code ? `[${span.code}] ` : ''}${span.message}
${span.label ? `詳細: ${span.label}` : ''}

## エラーのある行 (>>> が該当行)
\`\`\`rust
${context.text}
\`\`\`

## 指示
上記の該当行 (>>>) のみを修正してください。
修正後の行だけを出力してください。コメント・説明・\`\`\` は不要です。
周囲の行 (>>> でない行) は変更しないでください。`;

  const response = await client.chat.completions.create({
    model: MODEL,
    messages: [{ role: 'user', content: prompt }],
    max_tokens: 400,
    temperature: 0,
  });
  const raw = response.choices[0]?.message?.content ?? '';
  // コードブロックを取り除く
  const m = raw.match(/```(?:rust)?\n?([\s\S]*?)```/);
  return (m ? m[1] : raw).trim();
}

// ── パッチ適用 ───────────────────────────────────────────────
function applyPatches(src, patches) {
  // patches: [{from, to, fixedLines}]  from/to は 0-indexed
  // 行番号降順に適用
  const lines = src.split('\n');
  patches.sort((a, b) => b.from - a.from);
  for (const { from, to, fixedLines } of patches) {
    lines.splice(from, to - from, ...fixedLines);
  }
  return lines.join('\n');
}

// ── rustc 検証 ───────────────────────────────────────────────
function verify(src, edition) {
  const hasMain = /\bfn\s+main\s*\(/.test(src);
  const ct = hasMain ? 'bin' : 'lib';
  const tmp = join(tmpdir(), `vf_${process.pid}_${Date.now()}.rs`);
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

function detectEdition(src) {
  return /edition\s*=\s*"2018"/.test(src) ? '2018'
       : /edition\s*=\s*"2015"/.test(src) ? '2015'
       : '2021';
}

// ── 対象: gpt-oss-120b でも H>0 だったファイル ───────────────
const allFiles = readdirSync(DATASET).filter(f => f.endsWith('.rs')).sort();
const autofixed = new Set(readdirSync(AUTOFIX).filter(f => f.endsWith('.rs')));
const gptFixed  = new Set(readdirSync(GPT_DIR).filter(f => f.endsWith('.rs')));

// gpt-oss-120b で未解決 かつ autofix でも未解決
const targets = allFiles.filter(f => !autofixed.has(f) && !gptFixed.has(f));
console.log(`対象ファイル: ${targets.length} 件\n`);

let nSolved = 0;

for (const f of targets) {
  const src     = readFileSync(join(DATASET, f), 'utf-8');
  const edition = detectEdition(src);
  const lines   = src.split('\n');

  // 1. エラースパン取得
  const spans = getErrorSpans(src, edition);
  if (spans.length === 0) {
    console.log(`  ${f.padEnd(52)} ✗ スパン取得失敗`);
    continue;
  }

  // 2. 各スパンのコンテキスト抽出 + 並列 LLM
  const contexts = spans.map(sp => extractContext(lines, sp.lineStart, sp.lineEnd));

  let fixedLines;
  try {
    fixedLines = await Promise.all(
      spans.map((sp, i) => fixSpan(sp, contexts[i]))
    );
  } catch (e) {
    console.log(`  ${f.padEnd(52)} ✗ LLM error: ${e.message}`);
    continue;
  }

  // 3. パッチ組み立て (スパン行を LLM 出力で置換)
  const patches = spans.map((sp, i) => ({
    from: contexts[i].from,
    to:   contexts[i].to,
    // LLM の出力はコンテキスト全体の修正版なので行に分割
    fixedLines: fixedLines[i].split('\n'),
  }));

  const patched = applyPatches(src, patches);

  // 4. 検証
  const { ok, codes } = verify(patched, edition);
  if (ok) {
    nSolved++;
    writeFileSync(join(OUT_DIR, f), patched);
    console.log(`  ${f.padEnd(52)} ✓ H=0  (${spans.length}エラー並列修正)`);
  } else {
    console.log(`  ${f.padEnd(52)} ✗ H>0  残エラー: ${JSON.stringify(codes)}  spans=${spans.length}`);
  }
}

console.log(`\n════════════════════════════════════════════════════════════`);
console.log(`per-error 並列修正: ${nSolved} / ${targets.length}`);
console.log(`(前回 ensemble: 52/56 — このスクリプトは残余 ${targets.length} 件を対象)`);
console.log(`════════════════════════════════════════════════════════════`);
