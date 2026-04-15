#!/usr/bin/env node
/**
 * experiment-39.4: 37.3 IDF-Jaccard × 36 虚構挿入 RAG + gpt-oss-120b
 *
 * 変更点 (vs ensemble.mjs):
 *   RAG: 単純 nibble Jaccard chunk → TYPE単位 IDF重み付き + 虚構挿入スニペット
 *   クエリ: src全体 → extractQueryTypes(src + errorMsg) でTYPEトークン抽出
 */

import { execSync } from 'child_process';
import { readFileSync, writeFileSync, readdirSync, mkdirSync, existsSync, unlinkSync } from 'fs';
import { join } from 'path';
import { tmpdir } from 'os';
import OpenAI from 'openai';
import { buildRag37, extractQueryTypes } from './rag37.mjs';

const DATASET    = '../experiment-38/rust_ui_dataset';
const CORPUS_DIR = '../experiment-36/github_corpus';
const AUTOFIX    = './fixed';
const GPT_DIR    = './results/fixed_llm_gpt-oss-120b';
const OUT_DIR    = './results/ensemble4';
mkdirSync(OUT_DIR, { recursive: true });

const client = new OpenAI({
  baseURL: 'https://api.cerebras.ai/v1',
  apiKey:  process.env.CEREBRAS_API_KEY,
});
const MODEL = 'gpt-oss-120b';

// ── RAG 初期化 (虚構挿入 θ=0.25) ────────────────────────────
const rag = buildRag37(CORPUS_DIR, 0.25);
console.log(`RAG: ${rag.entryCount} TYPE entries, ${rag.fileCount} files, ${rag.fictiveLinks} fictive links\n`);

// ── rustc ユーティリティ ──────────────────────────────────────
function detectEdition(src) {
  return /edition\s*=\s*"2018"/.test(src) ? '2018'
       : /edition\s*=\s*"2015"/.test(src) ? '2015' : '2021';
}
function hasRealMain(src) {
  const lines = src.split('\n');
  for (let i=0; i<lines.length; i++) {
    if (/\bfn\s+main\s*\(/.test(lines[i])) {
      if (i>0 && /^#\[cfg\(/.test(lines[i-1].trim())) continue;
      return true;
    }
  }
  return false;
}
// H(fix|src) = ∞ iff src is empty/trivial (no information preserved)
function hMax(src, refSrc) {
  return src.trim().length < Math.max(20, (refSrc?.length ?? 0) * 0.1);
}
function verify(src, edition, refSrc) {
  if (hMax(src, refSrc)) return {ok:false, codes:['H_MAX'], h:Infinity};
  const ct = hasRealMain(src) ? 'bin' : 'lib';
  const tmp = join(tmpdir(),`e4_${process.pid}_${Date.now()}.rs`);
  writeFileSync(tmp, src, 'utf-8');
  let ok=false, codes=[];
  try {
    execSync(`rustc --edition ${edition} --crate-type ${ct} --cap-lints allow --emit=metadata -o ${tmp}.meta ${tmp}`,
      {timeout:10000, encoding:'utf-8', stdio:['pipe','pipe','pipe']});
    ok=true;
  } catch(e) {
    const s=(e.stderr??'')+(e.stdout??'');
    codes=[...new Set([...s.matchAll(/error\[E(\d+)\]/g)].map(m=>`E${m[1]}`))];
  }
  try{unlinkSync(tmp);unlinkSync(tmp+'.meta');}catch{}
  return {ok, codes, h: ok ? 0 : Infinity};
}
function getRustcError(src, edition) {
  const ct = hasRealMain(src) ? 'bin' : 'lib';
  const cleaned = src.replace(/^\/\/\s*compile-flags:.*$/mg,'')
                     .replace(/^\/\/\s*edition:.*$/mg,'')
                     .replace(/^\/\/[~@!\[].*/mg,'');
  const tmp = join(tmpdir(),`e4e_${process.pid}_${Date.now()}.rs`);
  writeFileSync(tmp, cleaned, 'utf-8');
  let err='';
  try {
    execSync(`rustc --edition ${edition} --crate-type ${ct} --cap-lints allow --emit=metadata -o ${tmp}.meta ${tmp}`,
      {timeout:10000, encoding:'utf-8', stdio:['pipe','pipe','pipe']});
  } catch(e) { err=(e.stderr??'')+(e.stdout??''); }
  try{unlinkSync(tmp);unlinkSync(tmp+'.meta');}catch{}
  return err.split('\n')
    .filter(l=>l.match(/^error/)||l.match(/^\s+\|/)||l.match(/^\s+=/))
    .slice(0,40).join('\n');
}

// ── LLM 修正 ────────────────────────────────────────────────
async function fixWithLLM(src, errorMsg, ragResults, fname) {
  // 虚構挿入スニペットは [虚構: TiType→TjType] ラベルで区別
  const ragContext = ragResults.map((r,i) => {
    const label = r.fictive
      ? `// [例${i+1}・虚構] 主体:${r.sourceType} → 類似:${r.typeStr} (j=${r.j.toFixed(3)})`
      : `// [例${i+1}・実在] ${r.typeStr} (j=${r.j.toFixed(3)})`;
    return `${label}\n${r.snippet.slice(0,350)}`;
  }).join('\n\n');

  const prompt =
`以下の Rust コードにコンパイルエラーがあります。エラーを修正した完全な Rust コードのみを出力してください。説明不要。

## エラーメッセージ
${errorMsg}

## 修正対象コード (${fname})
${src.slice(0,1000)}

## 参考: 類似 TYPE の正常な Rust コード (RAG + 虚構挿入)
${ragContext}`;

  const res = await client.chat.completions.create({
    model: MODEL,
    messages: [{role:'user', content:prompt}],
    max_tokens: 1200,
    temperature: 0,
  });
  const raw = res.choices[0]?.message?.content ?? '';
  const m = raw.match(/```(?:rust)?\n?([\s\S]*?)```/);
  return (m ? m[1] : raw).trim();
}

// ── 対象: autofix / gpt-oss-120b で未解決 ────────────────────
const solved = new Set([
  ...readdirSync(AUTOFIX),
  ...readdirSync(GPT_DIR),
]);
const allFiles = readdirSync(DATASET).filter(f=>f.endsWith('.rs')).sort();
const targets  = allFiles.filter(f => !solved.has(f));

console.log(`対象: ${targets.length} ファイル (autofix+gpt既解決を除く)\n`);

// ── ファイル並列処理 ──────────────────────────────────────────
const results = await Promise.all(targets.map(async f => {
  const src     = readFileSync(join(DATASET,f),'utf-8');
  const edition = detectEdition(src);

  if (verify(src,edition).ok) return {f, skip:true};

  const errorMsg = getRustcError(src, edition);
  // クエリ TYPE: src + エラーメッセージから抽出
  const qTypes   = extractQueryTypes(src + '\n' + errorMsg);
  const ragHits  = rag.queryRag(qTypes, 4);

  try {
    const fixed = await fixWithLLM(src, errorMsg, ragHits, f);
    const {ok, codes, h} = verify(fixed, edition, src); // h=0 or Infinity
    return {f, ok, codes, fixed, qTypes, fictiveUsed: ragHits.filter(r=>r.fictive).length};
  } catch(e) {
    return {f, ok:false, codes:['API_ERR'], err:e.message};
  }
}));

// ── 集計・出力 ────────────────────────────────────────────────
let nSolved=0;
for (const r of results) {
  if (r.skip) continue;
  const tag = r.ok ? '✓ H=0' : `✗ H>0 ${JSON.stringify(r.codes)}`;
  const fic = r.fictiveUsed > 0 ? ` [虚構${r.fictiveUsed}件]` : '';
  console.log(`  ${r.f.padEnd(52)} ${tag}${fic}`);
  if (r.ok) { nSolved++; writeFileSync(join(OUT_DIR,r.f), r.fixed); }
}

console.log(`\n════════════════════════════════════════════════════════════`);
console.log(`ensemble4 (37.3 IDF + 虚構挿入 RAG): ${nSolved} / ${targets.length}`);
console.log(`════════════════════════════════════════════════════════════`);
