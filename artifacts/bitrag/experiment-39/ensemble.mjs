#!/usr/bin/env node
/**
 * experiment-39.1: H=0 アンサンブル
 *
 * 定義: H(fix|x) = 0  ⟺  rustc exit 0 (エラーなし)
 *
 * 停止条件付き順次試行:
 *   autofix → gpt-oss-120b → qwen-3-235b → llama3.1-8b
 *   各ステップで H=0 到達 → そのファイルは確定、以降スキップ
 *
 * 既存の保存結果を最大限再利用し、LLM 新規呼び出しを最小化
 */

import { execSync } from 'child_process';
import { readFileSync, writeFileSync, readdirSync, mkdirSync, existsSync } from 'fs';
import { unlinkSync } from 'fs';
import { join } from 'path';
import { tmpdir } from 'os';
import OpenAI from 'openai';

const DATASET    = '../experiment-38/rust_ui_dataset';
const CORPUS_DIR = '../experiment-36/github_corpus';
const AUTOFIX    = './fixed';
const GPT_DIR    = './results/fixed_llm_gpt-oss-120b';
const QWEN_DIR   = './results/fixed_llm_qwen-3-235b';
const OUT_DIR    = './results/ensemble';

mkdirSync(OUT_DIR, { recursive: true });

const client = new OpenAI({
  baseURL: 'https://api.cerebras.ai/v1',
  apiKey:  process.env.CEREBRAS_API_KEY,
});

// ── rustc 検証 ───────────────────────────────────────────────
function verify(src, edition = '2021') {
  const hasMain = /\bfn\s+main\s*\(/.test(src);
  const ct = hasMain ? 'bin' : 'lib';
  const tmp = join(tmpdir(), `ens_${process.pid}_${Date.now()}.rs`);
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
  try { unlinkSync(tmp); unlinkSync(tmp + '.meta'); } catch {}
  return { ok, codes };
}

// ── edition 検出 ─────────────────────────────────────────────
function detectEdition(src) {
  return /edition\s*=\s*"2018"/.test(src) ? '2018'
       : /edition\s*=\s*"2015"/.test(src) ? '2015'
       : '2021';
}

// ── RAG コーパス読み込み ─────────────────────────────────────
function loadCorpus() {
  const chunks = [];
  for (const f of readdirSync(CORPUS_DIR).filter(x => x.endsWith('.rs'))) {
    const src = readFileSync(join(CORPUS_DIR, f), 'utf-8');
    for (let i = 0; i < src.length; i += 300) chunks.push(src.slice(i, i + 300));
  }
  return chunks;
}

function nibbleSim(a, b) {
  const grams = s => {
    const g = new Set();
    for (let i = 0; i + 5 < s.length; i++) g.add(s.slice(i, i + 6));
    return g;
  };
  const ga = grams(a), gb = grams(b);
  let inter = 0;
  for (const x of ga) if (gb.has(x)) inter++;
  const union = ga.size + gb.size - inter;
  return union === 0 ? 0 : inter / union;
}

function ragContext(src, chunks, k = 3) {
  return chunks
    .map(c => ({ c, s: nibbleSim(src, c) }))
    .sort((a, b) => b.s - a.s)
    .slice(0, k)
    .map(x => x.c)
    .join('\n---\n');
}

// ── LLM 修正呼び出し ─────────────────────────────────────────
async function llmFix(src, ragCtx, model) {
  const prompt = `以下の Rust コードにはコンパイルエラーがあります。
エラーを修正した完全な Rust コードのみを出力してください。説明不要。

## エラーのある Rust コード
\`\`\`rust
${src.slice(0, 800)}
\`\`\`

## 参考: 類似する正常な Rust コード (RAG)
${ragCtx}`;

  const response = await client.chat.completions.create({
    model,
    messages: [{ role: 'user', content: prompt }],
    max_tokens: 1200,
    temperature: 0,
  });
  const raw = response.choices[0]?.message?.content ?? '';
  const m = raw.match(/```(?:rust)?\n?([\s\S]*?)```/);
  return m ? m[1].trim() : raw.trim();
}

// ── メイン ───────────────────────────────────────────────────
const allFiles = readdirSync(DATASET).filter(f => f.endsWith('.rs')).sort();
const corpus   = loadCorpus();

// 結果テーブル: file → { stage, model, ok }
const results  = [];
// H=0 到達ファイル集合
const solved   = new Set();

// ステップ1: オリジナルが既に H=0 かチェック (VALID)
for (const f of allFiles) {
  const src = readFileSync(join(DATASET, f), 'utf-8');
  const ed  = detectEdition(src);
  const { ok } = verify(src, ed);
  if (ok) {
    solved.add(f);
    results.push({ file: f, stage: 0, model: 'original', ok: true });
  }
}

// ステップ2: autofix 保存結果を確認
for (const f of allFiles) {
  if (solved.has(f)) continue;
  const p = join(AUTOFIX, f);
  if (!existsSync(p)) continue;
  const src = readFileSync(p, 'utf-8');
  const { ok } = verify(src, detectEdition(src));
  if (ok) {
    solved.add(f);
    results.push({ file: f, stage: 1, model: 'autofix', ok: true });
    writeFileSync(join(OUT_DIR, f), src);
  }
}

// ステップ3: gpt-oss-120b 保存結果を確認
for (const f of allFiles) {
  if (solved.has(f)) continue;
  const p = join(GPT_DIR, f);
  if (!existsSync(p)) continue;
  const src = readFileSync(p, 'utf-8');
  const { ok } = verify(src, detectEdition(src));
  if (ok) {
    solved.add(f);
    results.push({ file: f, stage: 2, model: 'gpt-oss-120b', ok: true });
    writeFileSync(join(OUT_DIR, f), src);
  }
}

// ステップ4: qwen 保存結果を確認
for (const f of allFiles) {
  if (solved.has(f)) continue;
  const p = join(QWEN_DIR, f);
  if (!existsSync(p)) continue;
  const src = readFileSync(p, 'utf-8');
  const { ok } = verify(src, detectEdition(src));
  if (ok) {
    solved.add(f);
    results.push({ file: f, stage: 3, model: 'qwen-3-235b', ok: true });
    writeFileSync(join(OUT_DIR, f), src);
  }
}

// ステップ5: 残り → llama3.1-8b 新規 LLM 呼び出し
const remaining = allFiles.filter(f => !solved.has(f));
console.log(`\n残り ${remaining.length} ファイルを llama3.1-8b で試行...\n`);

for (const f of remaining) {
  const src = readFileSync(join(DATASET, f), 'utf-8');
  const ed  = detectEdition(src);
  const ctx = ragContext(src, corpus);
  try {
    const fixed = await llmFix(src, ctx, 'llama3.1-8b');
    const { ok, codes } = verify(fixed, ed);
    const label = ok ? '✓ H=0' : `✗ H>0 ${JSON.stringify(codes)}`;
    console.log(`  llama3.1-8b: ${f.padEnd(50)} ${label}`);
    if (ok) {
      solved.add(f);
      results.push({ file: f, stage: 4, model: 'llama3.1-8b', ok: true });
      writeFileSync(join(OUT_DIR, f), fixed);
    } else {
      results.push({ file: f, stage: 4, model: 'llama3.1-8b', ok: false, codes });
    }
  } catch (e) {
    console.log(`  llama3.1-8b: ${f.padEnd(50)} ✗ API error: ${e.message}`);
    results.push({ file: f, stage: 4, model: 'llama3.1-8b', ok: false, codes: ['API_ERR'] });
  }
}

// ── エントロピー減衰曲線 ─────────────────────────────────────
const N = allFiles.length;
const stageNames = ['original (VALID)', 'autofix', 'gpt-oss-120b', 'qwen-3-235b', 'llama3.1-8b (新規)'];
let cumSolved = 0;

console.log('\n════════════════════════════════════════════════════════════');
console.log('H=0 到達数 (条件付きエントロピー消失) — 累積エントロピー減衰曲線');
console.log('────────────────────────────────────────────────────────────');

for (let stage = 0; stage <= 4; stage++) {
  const atStage = results.filter(r => r.stage === stage && r.ok).length;
  cumSolved += atStage;
  const hRemain = ((N - cumSolved) / N * 100).toFixed(1);
  const bar = '█'.repeat(Math.round(cumSolved / N * 40));
  console.log(`  stage ${stage} [${stageNames[stage].padEnd(28)}] +${String(atStage).padStart(2)}  累積=${String(cumSolved).padStart(2)}/${N}  H残=${hRemain}%  ${bar}`);
}

console.log('────────────────────────────────────────────────────────────');
console.log(`  最終 H=0: ${solved.size} / ${N} (${(solved.size/N*100).toFixed(1)}%)`);
console.log(`  残余 H>0: ${N - solved.size} / ${N} (${((N-solved.size)/N*100).toFixed(1)}%)`);
console.log('════════════════════════════════════════════════════════════');

// 残余ファイル一覧
const unsolved = allFiles.filter(f => !solved.has(f));
if (unsolved.length > 0) {
  console.log('\n残余 H>0 ファイル (全モデルで修正不能):');
  for (const f of unsolved) {
    const r = results.find(x => x.file === f && x.stage === 4);
    console.log(`  ${f}  ${r ? JSON.stringify(r.codes) : '(未到達)'}`);
  }
}
