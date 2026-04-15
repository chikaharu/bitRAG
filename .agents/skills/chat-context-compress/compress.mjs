#!/usr/bin/env node
/**
 * compress.mjs — チャット履歴を bitRAG planner で圧縮し replit.md に書き込む
 *
 * 使い方:
 *   cat chat.txt | node compress.mjs [options]
 *   node compress.mjs --input chat.txt [options]
 *
 * オプション:
 *   --ratio <0.01-1.0>   圧縮率 (デフォルト 0.10 = 10%)
 *   --input <file>       入力ファイル (省略時は stdin)
 *   --replit-md <file>   書き込み先 replit.md (デフォルト: ワークスペースルート)
 *   --query <text>       圧縮クエリ (デフォルト: "compress chat history")
 */

import { execFileSync, execSync } from 'child_process';
import { readFileSync, writeFileSync, existsSync } from 'fs';
import { join, dirname, resolve } from 'path';
import { fileURLToPath } from 'url';

const __dir = dirname(fileURLToPath(import.meta.url));
const WORKSPACE_ROOT = resolve(__dir, '../../..');

const BINARY_DIR  = join(WORKSPACE_ROOT, 'artifacts/bitrag/experiment-34/rust');
const BINARY_PATH = join(BINARY_DIR, 'target/release/bitrag-planner');

const SECTION_START = '<!-- chat-context-start -->';
const SECTION_END   = '<!-- chat-context-end -->';

// ── CLI 引数パース ──────────────────────────────────────────────────
function parseArgs(argv) {
  const args = { ratio: 0.10, input: null, replitMd: null, query: 'compress chat history for context window management' };
  for (let i = 0; i < argv.length; i++) {
    if (argv[i] === '--ratio'     && argv[i+1]) args.ratio     = parseFloat(argv[++i]);
    if (argv[i] === '--input'     && argv[i+1]) args.input     = argv[++i];
    if (argv[i] === '--replit-md' && argv[i+1]) args.replitMd  = argv[++i];
    if (argv[i] === '--query'     && argv[i+1]) args.query     = argv[++i];
  }
  return args;
}

// ── バイナリのビルド (未ビルドなら自動実行) ────────────────────────
function ensureBinary() {
  if (existsSync(BINARY_PATH)) return;
  console.error('[compress] bitrag-planner が未ビルドです。cargo build --release を実行します…');
  execSync('cargo build --release', { cwd: BINARY_DIR, stdio: 'inherit' });
  if (!existsSync(BINARY_PATH)) throw new Error('ビルド失敗: バイナリが見つかりません');
  console.error('[compress] ビルド完了');
}

// ── Rust バイナリ呼び出し ─────────────────────────────────────────
function runPlanner(query, chatText, ratio) {
  const input = JSON.stringify({
    query,
    files: [{ path: 'chat-history.md', content: chatText }],
    ratio,
  });
  const stdout = execFileSync(BINARY_PATH, [], {
    input,
    maxBuffer: 20 * 1024 * 1024,
    timeout: 30_000,
  });
  return JSON.parse(stdout.toString().trim());
}

// ── Markdown フォーマット ─────────────────────────────────────────
function formatSection(query, result, timestamp) {
  const inputTok  = Math.ceil(result.input_chars  / 3.5);
  const outputTok = Math.ceil(result.output_chars / 3.5);
  const pct       = (result.actual_ratio * 100).toFixed(1);
  const cov       = (result.query_coverage * 100).toFixed(1);

  const excerpts = result.selected
    .sort((a, b) => a.start_line - b.start_line)
    .map(s => `<!-- L${s.start_line} -->\n${s.sentence}`)
    .join('\n\n---\n\n');

  return `${SECTION_START}
<!-- generated: ${timestamp} -->

## チャットコンテキスト圧縮

**クエリ**: ${query}

### 統計

| 項目 | 値 |
|------|----|
| 入力 | ${result.input_chars.toLocaleString()} 文字 (≈${inputTok.toLocaleString()} トークン) |
| 出力 | ${result.output_chars.toLocaleString()} 文字 (≈${outputTok.toLocaleString()} トークン) |
| 圧縮率 | ${pct}% |
| クエリカバレッジ | ${cov}% |

### 圧縮コンテキスト

${excerpts || '(選択なし)'}

${SECTION_END}`;
}

// ── replit.md セクション置換 ───────────────────────────────────────
function updateReplitMd(replitMdPath, sectionContent) {
  let existing = existsSync(replitMdPath) ? readFileSync(replitMdPath, 'utf-8') : '';
  const startIdx = existing.indexOf(SECTION_START);
  const endIdx   = startIdx !== -1 ? existing.indexOf(SECTION_END, startIdx) : -1;

  if (startIdx !== -1 && endIdx !== -1) {
    // 既存セクションを置換
    existing = existing.slice(0, startIdx) + sectionContent + existing.slice(endIdx + SECTION_END.length);
  } else {
    // 末尾に追加
    if (existing && !existing.endsWith('\n')) existing += '\n';
    existing += '\n' + sectionContent + '\n';
  }

  writeFileSync(replitMdPath, existing, 'utf-8');
}

// ── main ─────────────────────────────────────────────────────────
async function main() {
  const args = parseArgs(process.argv.slice(2));

  const ratio = isFinite(args.ratio) && args.ratio > 0 && args.ratio <= 1.0
    ? args.ratio
    : (() => { console.error('[compress] エラー: --ratio は 0.01〜1.0 の数値で指定してください'); process.exit(1); })();
  const replitMd  = args.replitMd || join(WORKSPACE_ROOT, 'replit.md');

  // 入力テキスト取得
  let chatText;
  if (args.input) {
    chatText = readFileSync(args.input, 'utf-8');
  } else {
    const chunks = [];
    for await (const chunk of process.stdin) chunks.push(chunk);
    chatText = Buffer.concat(chunks).toString('utf-8');
  }

  if (!chatText.trim()) {
    console.error('[compress] エラー: 入力テキストが空です');
    process.exit(1);
  }

  ensureBinary();

  const t0     = Date.now();
  const result = runPlanner(args.query, chatText, ratio);
  const elapsed = Date.now() - t0;

  const timestamp = new Date().toISOString();
  const section   = formatSection(args.query, result, timestamp);
  updateReplitMd(replitMd, section);

  // コンソール統計
  const inputTok  = Math.ceil(result.input_chars  / 3.5);
  const outputTok = Math.ceil(result.output_chars / 3.5);
  const pct       = (result.actual_ratio * 100).toFixed(1);
  console.log(`[compress] 完了 (${elapsed}ms)`);
  console.log(`  タイムスタンプ: ${timestamp}`);
  console.log(`  入力  : ${result.input_chars.toLocaleString()} 文字 (≈${inputTok.toLocaleString()} tok)`);
  console.log(`  出力  : ${result.output_chars.toLocaleString()} 文字 (≈${outputTok.toLocaleString()} tok)`);
  console.log(`  圧縮率: ${pct}%`);
  console.log(`  書込先: ${replitMd}`);
}

main().catch(e => { console.error(e); process.exit(1); });
