/**
 * experiment-58: Cerebras マルチモデル クロスフィードバック反復修正
 * - モデル: llama-3.3-70b / qwen-3-32b / gpt-oss-120b
 * - 評価: 編集距離行列 L2 ノルム（Frobenius norm）
 * - パターン: zero_shot / icl (コンテキスト内学習)
 * - イテレーション: 最大 8 回（全モデル成功で早期終了）
 */

import { execSync } from 'child_process';
import { readFileSync, writeFileSync, mkdirSync, readdirSync, existsSync, unlinkSync } from 'fs';
import { join, dirname } from 'path';
import { tmpdir } from 'os';
import { fileURLToPath } from 'url';
import OpenAI from 'openai';

const __dirname = dirname(fileURLToPath(import.meta.url));

const DATASET  = join(__dirname, '../experiment-38/rust_ui_dataset');
const E39_FIXED = join(__dirname, '../experiment-39/fixed');
const MAX_ITERS = 8;
const MAX_LINES = 80; // 行列計算の上限行数（大きいファイルは先頭80行で評価）

const TARGET_FILES = [
  'type-ascription',
  'type-check-defaults',
  'type-unsatisfiable',
  'typeid-consistency',
  'verbose',
];

const MODELS = [
  { key: 'llama',   name: 'llama3.1-8b'                    },
  { key: 'qwen',    name: 'qwen-3-235b-a22b-instruct-2507'  },
  { key: 'gpt_oss', name: 'gpt-oss-120b'                   },
];

const client = new OpenAI({
  baseURL: 'https://api.cerebras.ai/v1',
  apiKey:  process.env.CEREBRAS_API_KEY,
});

// ─────────────────────────────────────────────
// 編集距離（Levenshtein）
// ─────────────────────────────────────────────
function levenshtein(a, b) {
  const m = a.length, n = b.length;
  if (m === 0) return n;
  if (n === 0) return m;
  const prev = Array.from({ length: n + 1 }, (_, i) => i);
  const curr = new Array(n + 1);
  for (let i = 1; i <= m; i++) {
    curr[0] = i;
    for (let j = 1; j <= n; j++) {
      curr[j] = a[i - 1] === b[j - 1]
        ? prev[j - 1]
        : 1 + Math.min(prev[j], curr[j - 1], prev[j - 1]);
    }
    prev.splice(0, n + 1, ...curr);
  }
  return prev[n];
}

// ─────────────────────────────────────────────
// 編集距離行列 L2 ノルム（Frobenius norm）
// M[i][j] = Levenshtein(orig_lines[i], fixed_lines[j])
// score = sqrt(Σ M[i][j]²)
// ─────────────────────────────────────────────
function editDistL2(original, fixed) {
  const origLines = original.split('\n').slice(0, MAX_LINES);
  const fixedLines = fixed.split('\n').slice(0, MAX_LINES);
  let sum = 0;
  for (const ol of origLines) {
    for (const fl of fixedLines) {
      const d = levenshtein(ol.trim(), fl.trim());
      sum += d * d;
    }
  }
  return Math.sqrt(sum);
}

// ─────────────────────────────────────────────
// UI テストアノテーション除去
// ─────────────────────────────────────────────
function stripAnnotations(src) {
  return src
    .replace(/^\/\/[~@].*/mg, '')
    .replace(/^\/\/\s*compile-flags:.*$/mg, '')
    .replace(/^\/\/\s*edition:.*$/mg, '')
    .replace(/^\/\/\s*revisions?:.*$/mg, '')
    .replace(/^\/\/\s*\[.*?\].*/mg, '')
    .replace(/^\/\/\s*aux-build:.*$/mg, '')
    .replace(/^\/\/\s*run-pass\b.*/mg, '')
    .replace(/^\/\/\s*build-pass\b.*/mg, '')
    .replace(/^\s*\n/mg, '\n')
    .trim();
}

// ─────────────────────────────────────────────
// コンパイル検証
// ─────────────────────────────────────────────
function compileCheck(src, auxRlibs = null) {
  const tmp = join(tmpdir(), `e58_${process.pid}_${Date.now()}.rs`);
  writeFileSync(tmp, src, 'utf-8');
  let ok = false, error = '';
  try {
    let extraFlags = '';
    if (auxRlibs) {
      // aux クレートの rlib をリンク
      extraFlags = auxRlibs.map(a => `--extern ${a.name}=${a.rlib}`).join(' ');
      extraFlags += ` -L ${auxRlibs[0].dir}`;
    }
    execSync(
      `rustc --edition 2021 --crate-type lib --cap-lints allow --emit=metadata -o ${tmp}.meta ${extraFlags} ${tmp}`,
      { timeout: 15000, encoding: 'utf-8', stdio: ['pipe', 'pipe', 'pipe'] }
    );
    ok = true;
  } catch (e) {
    error = ((e.stderr ?? '') + (e.stdout ?? '')).replace(/\s+/g, ' ').slice(0, 2000);
  }
  try { unlinkSync(tmp); } catch {}
  try { unlinkSync(tmp + '.meta'); } catch {}
  return { ok, error };
}

// ─────────────────────────────────────────────
// aux クレートの事前ビルド（typeid-consistency 用）
// ─────────────────────────────────────────────
function buildAuxRlibs() {
  const auxDir = join(DATASET, 'auxiliary');
  const outDir = join(tmpdir(), `e58_aux_${process.pid}`);
  mkdirSync(outDir, { recursive: true });

  const aux1Src  = join(auxDir, 'typeid-consistency-aux1.rs');
  const aux1Rlib = join(outDir, 'libtypeid_consistency_aux1.rlib');
  const aux2Src  = join(auxDir, 'typeid-consistency-aux2.rs');
  const aux2Rlib = join(outDir, 'libtypeid_consistency_aux2.rlib');

  execSync(
    `rustc --edition 2021 --crate-type lib --cap-lints allow -o ${aux1Rlib} ${aux1Src}`,
    { timeout: 15000, encoding: 'utf-8', stdio: ['pipe', 'pipe', 'pipe'] }
  );
  execSync(
    `rustc --edition 2021 --crate-type lib --cap-lints allow -L ${outDir} --extern typeid_consistency_aux1=${aux1Rlib} -o ${aux2Rlib} ${aux2Src}`,
    { timeout: 15000, encoding: 'utf-8', stdio: ['pipe', 'pipe', 'pipe'] }
  );

  console.log(`  [aux] built rlibs → ${outDir}`);
  return [
    { name: 'typeid_consistency_aux1', rlib: aux1Rlib, dir: outDir },
    { name: 'typeid_consistency_aux2', rlib: aux2Rlib, dir: outDir },
  ];
}

// ─────────────────────────────────────────────
// LLM 出力からコードを抽出
// ─────────────────────────────────────────────
function extractCode(text) {
  const m = text.match(/```(?:rust)?\n([\s\S]*?)```/);
  if (m) return m[1].trim();
  return text.trim();
}

// ─────────────────────────────────────────────
// ICL 例の読み込み（E39 の成功修正ファイルから3件）
// ─────────────────────────────────────────────
function loadIclExamples() {
  const examples = [];
  if (!existsSync(E39_FIXED)) return examples;
  try {
    const files = readdirSync(E39_FIXED)
      .filter(f => f.endsWith('.rs'))
      .slice(0, 3);
    for (const f of files) {
      const code = readFileSync(join(E39_FIXED, f), 'utf-8').slice(0, 800);
      examples.push({ filename: f, code });
    }
  } catch {}
  return examples;
}

// ─────────────────────────────────────────────
// プロンプト構築: ゼロショット
// ─────────────────────────────────────────────
function buildZeroShotPrompt(filename, origCode, origError, prevResults, auxContent = null) {
  const parts = [
    `Fix this Rust file so it compiles with \`rustc --edition 2021\`.`,
    `Preserve the original intent. Remove nightly-only features if necessary. Use stable Rust.`,
    ``,
  ];

  if (auxContent) {
    parts.push(
      `This file depends on two pre-compiled external crates. Their source is shown below for reference only — do NOT inline them. Keep the \`extern crate\` declarations as-is.`,
      ``,
      `// === typeid-consistency-aux1.rs (compiled as extern crate) ===`,
      `\`\`\`rust`,
      auxContent.aux1,
      `\`\`\``,
      ``,
      `// === typeid-consistency-aux2.rs (compiled as extern crate) ===`,
      `\`\`\`rust`,
      auxContent.aux2,
      `\`\`\``,
      ``,
    );
  }

  parts.push(
    `File: ${filename}.rs`,
    `\`\`\`rust`,
    origCode,
    `\`\`\``,
    ``,
    `Compile error:`,
    `\`\`\``,
    origError || '(no error — check for warnings)',
    `\`\`\``,
  );

  if (prevResults && prevResults.length > 0) {
    parts.push(``, `Previous attempts by other models (learn from these):`);
    for (const r of prevResults) {
      const status = r.ok ? `compiled ✓ score=${r.score_raw?.toFixed(1)}` : `failed`;
      parts.push(``, `[${r.key} — ${status}]`, `\`\`\`rust`, r.code.slice(0, 1500), `\`\`\``);
      if (!r.ok && r.error) parts.push(`Error: ${r.error.slice(0, 400)}`);
    }
    parts.push(``, `Now provide your improved version.`);
  }

  parts.push(``, `Reply with ONLY a single \`\`\`rust ... \`\`\` code block.`);
  return parts.join('\n');
}

// ─────────────────────────────────────────────
// プロンプト構築: ICL（コンテキスト内学習）
// 成功例を「参考コード」として自然文で埋め込む。
// 形式的にゼロショット（Examples: ラベルなし）
// ─────────────────────────────────────────────
function buildIclPrompt(filename, origCode, origError, prevResults, iclExamples, auxContent = null) {
  const parts = [
    `You are a Rust expert. Here is some Rust code you recently worked with:`,
    ``,
  ];

  for (const ex of iclExamples) {
    parts.push(`\`\`\`rust`, ex.code, `\`\`\``, ``);
  }

  parts.push(
    `Now, fix the following Rust file so it compiles with \`rustc --edition 2021\`.`,
    `Make minimal changes. Remove nightly-only features if necessary. Preserve logic.`,
    ``,
  );

  if (auxContent) {
    parts.push(
      `This file depends on two pre-compiled external crates. Their source is shown below for reference only — do NOT inline them. Keep the \`extern crate\` declarations as-is.`,
      ``,
      `// === typeid-consistency-aux1.rs ===`,
      `\`\`\`rust`,
      auxContent.aux1,
      `\`\`\``,
      ``,
      `// === typeid-consistency-aux2.rs ===`,
      `\`\`\`rust`,
      auxContent.aux2,
      `\`\`\``,
      ``,
    );
  }

  parts.push(
    `File: ${filename}.rs`,
    `\`\`\`rust`,
    origCode,
    `\`\`\``,
    ``,
    `Compile error:`,
    `\`\`\``,
    origError || '(no error)',
    `\`\`\``,
  );

  if (prevResults && prevResults.length > 0) {
    parts.push(``, `Other models' attempts:`);
    for (const r of prevResults) {
      const status = r.ok ? `✓ compiled, score=${r.score_raw?.toFixed(1)}` : `✗ failed`;
      parts.push(``, `[${r.key} ${status}]`, `\`\`\`rust`, r.code.slice(0, 1500), `\`\`\``);
      if (!r.ok && r.error) parts.push(`Error: ${r.error.slice(0, 400)}`);
    }
  }

  parts.push(``, `Respond with ONLY \`\`\`rust ... \`\`\`.`);
  return parts.join('\n');
}

// ─────────────────────────────────────────────
// メイン
// ─────────────────────────────────────────────
async function main() {
  // ── --file <name> 引数パース ──────────────────────────────────────────────
  const argv = process.argv.slice(2);
  let fileArg = null;
  for (let i = 0; i < argv.length; i++) {
    if (argv[i] === '--file' && argv[i + 1]) { fileArg = argv[i + 1]; break; }
  }
  const targets = fileArg ? [fileArg] : TARGET_FILES;

  // per-file 実行の場合は専用 JSON に保存(レースコンディション回避)
  const outPath = fileArg
    ? join(__dirname, `results-${fileArg}.json`)
    : join(__dirname, 'results.json');

  const iclExamples = loadIclExamples();
  console.log(`ICL examples loaded: ${iclExamples.length}`);
  if (fileArg) console.log(`TARGET FILE: ${fileArg}`);

  // 既存の途中結果を読み込んで再開をサポート
  let output = existsSync(outPath)
    ? JSON.parse(readFileSync(outPath, 'utf-8'))
    : {
        experiment: 'E58',
        start_time: new Date().toISOString(),
        models: MODELS.map(m => ({ key: m.key, name: m.name })),
        max_iters: MAX_ITERS,
        icl_examples: iclExamples.map(e => e.filename),
        files: {},
      };

  function save() {
    output.updated_time = new Date().toISOString();
    writeFileSync(outPath, JSON.stringify(output, null, 2), 'utf-8');
  }

  for (const filename of targets) {
    // 両パターンが完了済みならスキップ
    const existing = output.files[filename];
    if (existing) {
      const zsDone = (existing.patterns?.zero_shot?.length ?? 0) > 0 && existing.patterns.zero_shot.at(-1)?._done;
      const iclDone = (existing.patterns?.icl?.length ?? 0) > 0 && existing.patterns.icl.at(-1)?._done;
      if (zsDone && iclDone) {
        console.log(`\nSKIP (already done): ${filename}`);
        continue;
      }
    }

    const rsPath = join(DATASET, `${filename}.rs`);
    const origCode = stripAnnotations(readFileSync(rsPath, 'utf-8'));

    // aux クレートのビルドと内容読み込み（typeid-consistency のみ）
    let auxRlibs = null;
    let auxContent = null;
    if (filename === 'typeid-consistency') {
      const auxDir = join(DATASET, 'auxiliary');
      console.log(`  Building aux rlibs for ${filename}...`);
      auxRlibs = buildAuxRlibs();
      auxContent = {
        aux1: readFileSync(join(auxDir, 'typeid-consistency-aux1.rs'), 'utf-8'),
        aux2: readFileSync(join(auxDir, 'typeid-consistency-aux2.rs'), 'utf-8'),
      };
    }

    const { ok: origOk, error: origError } = compileCheck(origCode, auxRlibs);

    console.log(`\n${'='.repeat(60)}`);
    console.log(`FILE: ${filename}  (orig compile: ${origOk ? 'OK' : 'FAIL'})`);
    console.log(`${'='.repeat(60)}`);

    output.files[filename] = {
      orig_compile_ok: origOk,
      orig_error_summary: origError.slice(0, 300),
      patterns: { zero_shot: [], icl: [] },
    };

    for (const pattern of ['zero_shot', 'icl']) {
      let prevResults = null;
      let allSuccess = false;

      for (let iter = 0; iter < MAX_ITERS; iter++) {
        const iterRecord = {
          iter,
          timestamp: new Date().toISOString(),
          models: {},
          best: null,
        };

        const thisIterResults = [];

        for (const model of MODELS) {
          const prompt = pattern === 'zero_shot'
            ? buildZeroShotPrompt(filename, origCode, origError, prevResults, auxContent)
            : buildIclPrompt(filename, origCode, origError, prevResults, iclExamples, auxContent);

          let code = origCode;
          let apiError = null;

          try {
            const resp = await client.chat.completions.create({
              model: model.name,
              messages: [{ role: 'user', content: prompt }],
              max_tokens: 3000,
              temperature: 0,
            });
            const raw = resp.choices[0].message.content ?? '';
            code = extractCode(raw) || origCode;
          } catch (e) {
            apiError = e.message?.slice(0, 200) ?? 'unknown';
            console.error(`  [API ERROR] ${model.key}: ${apiError}`);
          }

          const { ok, error: compError } = compileCheck(code, auxRlibs);
          const scoreRaw = editDistL2(origCode, code);
          const score = ok ? scoreRaw : null;

          const label = ok ? `✓ score=${scoreRaw.toFixed(1)}` : `✗`;
          console.log(`  [${pattern}] iter=${iter} ${model.key}: ${label}`);

          const rec = {
            key: model.key,
            model_name: model.name,
            ok,
            score,
            score_raw: scoreRaw,
            code,
            compile_error: compError?.slice(0, 800) ?? null,
            api_error: apiError,
          };
          iterRecord.models[model.key] = rec;
          thisIterResults.push(rec);
        }

        // 最良解 = compile ok かつ score 最小
        const successful = thisIterResults.filter(r => r.ok);
        if (successful.length > 0) {
          const best = successful.reduce((a, b) => a.score_raw < b.score_raw ? a : b);
          iterRecord.best = { key: best.key, score: best.score_raw, code: best.code };
          console.log(`  → best: ${best.key} score=${best.score_raw.toFixed(1)}`);
        }

        output.files[filename].patterns[pattern].push(iterRecord);
        prevResults = thisIterResults;

        if (successful.length === MODELS.length) {
          console.log(`  ★ All models compiled at iter=${iter} — early stop`);
          allSuccess = true;
          break;
        }
      }

      if (allSuccess) console.log(`  [${pattern}] SOLVED`);
      else console.log(`  [${pattern}] UNSOLVED after ${MAX_ITERS} iters`);

      // パターン完了マーク & 途中保存
      if (output.files[filename].patterns[pattern].length > 0) {
        output.files[filename].patterns[pattern].at(-1)._done = true;
      }
      save();
    }
  }

  output.end_time = new Date().toISOString();
  save();
  console.log(`\nResults → ${outPath}`);

  // ─── サマリー表示 ───
  console.log('\n' + '='.repeat(60));
  console.log('SUMMARY');
  console.log('='.repeat(60));
  for (const pattern of ['zero_shot', 'icl']) {
    console.log(`\n[${pattern}]`);
    for (const filename of targets) {
      const iters = output.files[filename]?.patterns[pattern] ?? [];
      let solved = false, bestScore = Infinity, solvedIter = -1, solvedModel = '';
      for (const it of iters) {
        if (it.best) {
          solved = true;
          if (it.best.score < bestScore) {
            bestScore = it.best.score;
            solvedIter = it.iter;
            solvedModel = it.best.key;
          }
        }
      }
      if (solved) {
        console.log(`  ✓ ${filename}: iter=${solvedIter} model=${solvedModel} score=${bestScore.toFixed(1)}`);
      } else {
        const lastCompiles = Object.values(iters.at(-1)?.models ?? {}).filter(m => m.ok).length;
        console.log(`  ✗ ${filename}: unsolved (${lastCompiles}/${MODELS.length} compiled in last iter)`);
      }
    }
  }
}

main().catch(e => { console.error(e); process.exit(1); });
