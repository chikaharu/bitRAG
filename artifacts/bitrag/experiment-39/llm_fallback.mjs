// experiment-42: LLM fallback — errorTextのみ渡す (スパン行もsrcも渡さない)
// RAG: buildRag37 (TYPE抽出 + IDF重み付きJaccard + fictivalInsertion θ=0.25)
// LLM: gpt-oss-120b (Cerebras)

import { execSync } from 'child_process';
import { readFileSync, writeFileSync, unlinkSync, readdirSync, mkdirSync } from 'fs';
import { join } from 'path';
import { tmpdir } from 'os';
import OpenAI from 'openai';
import { buildRag37, extractQueryTypes } from './rag37.mjs';

const DATASET  = '../experiment-38/rust_ui_dataset';
const CORPUS   = '../experiment-36/github_corpus';
const FIXED_IN = './fixed';
const OUT_DIR  = './fixed_llm';
mkdirSync(OUT_DIR, { recursive: true });

const client = new OpenAI({
  baseURL: 'https://api.cerebras.ai/v1',
  apiKey:  process.env.CEREBRAS_API_KEY,
});

// ── RAG 初期化 (37.3 IDF × 36 虚構挿入) ─────────────────────
const rag = buildRag37(CORPUS, 0.25);
console.log(`RAG: ${rag.entryCount} TYPE entries, ${rag.fictiveLinks} fictive links\n`);

// ── rustc ユーティリティ ──────────────────────────────────────
function detectEnv(src) {
  const edMatch = src.match(/^\/\/\s*edition:\s*(\d+)/m);
  const edition = edMatch ? edMatch[1] : '2021';
  // cfg ゲートなし fn main のみ bin
  const lines = src.split('\n');
  let hasBin = false;
  for (let i=0; i<lines.length; i++) {
    if (/\bfn\s+main\s*\(/.test(lines[i])) {
      if (i>0 && /^#\[cfg\(/.test(lines[i-1].trim())) continue;
      hasBin = true; break;
    }
  }
  return { edition, crateType: hasBin ? 'bin' : 'lib' };
}

// rustc human フォーマットでエラーテキスト取得 (H>0 判定 + プロンプト用)
function getRustcError(src, edition, crateType) {
  const cleaned = src
    .replace(/^\/\/\s*compile-flags:.*$/mg,'')
    .replace(/^\/\/\s*edition:.*$/mg,'')
    .replace(/^\/\/[~@!\[].*/mg,'');
  const tmp = join(tmpdir(),`llm_${process.pid}_${Date.now()}.rs`);
  writeFileSync(tmp, cleaned,'utf-8');
  let stderr='';
  try {
    execSync(
      `rustc --edition ${edition} --crate-type ${crateType} --cap-lints allow --emit=metadata -o ${tmp}.meta ${tmp}`,
      {timeout:10000,encoding:'utf-8',stdio:['pipe','pipe','pipe']}
    );
  } catch(e){ stderr=(e.stderr??'')+(e.stdout??''); }
  try{unlinkSync(tmp);unlinkSync(tmp+'.meta');}catch{}
  return stderr.split('\n')
    .filter(l=>l.match(/^error/)||l.match(/^\s+\|/)||l.match(/^\s+=\s/))
    .slice(0,40).join('\n');
}

function verify(fixedSrc, edition, crateType) {
  const lines = fixedSrc.split('\n');
  let hasBin = false;
  for (let i=0; i<lines.length; i++) {
    if (/\bfn\s+main\s*\(/.test(lines[i])) {
      if (i>0 && /^#\[cfg\(/.test(lines[i-1].trim())) continue;
      hasBin = true; break;
    }
  }
  const ct = hasBin ? 'bin' : 'lib';
  const tmp = join(tmpdir(),`ver_${process.pid}_${Date.now()}.rs`);
  writeFileSync(tmp,fixedSrc,'utf-8');
  let ok=false, codes=[];
  try {
    execSync(
      `rustc --edition ${edition} --crate-type ${ct} --cap-lints allow --emit=metadata -o ${tmp}.meta ${tmp}`,
      {timeout:10000,encoding:'utf-8',stdio:['pipe','pipe','pipe']}
    );
    ok=true;
  } catch(e){
    const s=(e.stderr??'')+(e.stdout??'');
    codes=[...new Set([...s.matchAll(/error\[E(\d+)\]/g)].map(m=>`E${m[1]}`))];
  }
  try{unlinkSync(tmp);unlinkSync(tmp+'.meta');}catch{}
  return {ok,codes};
}

// ── LLM 修正 — errorText + RAG のみ (src・スパン行は渡さない) ──
async function fixWithLLM(errorText, ragHits, fname) {
  const ragContext = ragHits.map((r,i) => {
    const label = r.fictive
      ? `// [例${i+1}・虚構] 主体:${r.sourceType} → 類似:${r.typeStr} (j=${r.j.toFixed(3)})`
      : `// [例${i+1}] ${r.typeStr} (j=${r.j.toFixed(3)})`;
    return `${label}\n${r.snippet.slice(0,300)}`;
  }).join('\n\n');

  const prompt =
`Rust コードにコンパイルエラーがあります。エラーを全て修正した完全な Rust コードのみを出力してください。説明不要。

## rustc エラーメッセージ
${errorText}

## 参考: 類似 TYPE の正常な Rust コード (RAG + 虚構挿入)
${ragContext}

## 修正後の完全なコード (${fname}) を出力:`;

  const response = await client.chat.completions.create({
    model: 'gpt-oss-120b',
    messages: [{ role: 'user', content: prompt }],
    max_tokens: 1200,
    temperature: 0,
  });
  const raw = response.choices[0]?.message?.content ?? '';
  const m = raw.match(/```(?:rust)?\n?([\s\S]*?)```/);
  return m ? m[1].trim() : raw.trim();
}

// ── メインループ ──────────────────────────────────────────────
const allFiles = readdirSync(DATASET).filter(f=>f.endsWith('.rs')).sort();
const alreadyFixed = new Set(readdirSync(FIXED_IN).filter(f=>f.endsWith('.rs')));

const targets = allFiles.filter(f => {
  if (alreadyFixed.has(f)) return false;
  const src = readFileSync(join(DATASET,f),'utf-8');
  const {edition,crateType} = detectEnv(src);
  const errTxt = getRustcError(src,edition,crateType);
  return errTxt.includes('error'); // H>0 のみ
});

console.log(`LLM fallback 対象: ${targets.length} ファイル\n`);

let nFixed=0, nFailed=0;
for (const f of targets) {
  const src = readFileSync(join(DATASET,f),'utf-8');
  const {edition,crateType} = detectEnv(src);
  const errorText = getRustcError(src,edition,crateType);

  // クエリ TYPE: エラーテキストから抽出 (srcは使わない) → RAG
  const qTypes  = extractQueryTypes(errorText);
  const ragHits = rag.queryRag(qTypes, 3);

  process.stdout.write(`  LLM: ${f.slice(0,48).padEnd(48)} ... `);

  let fixed='', ok=false, codes=[];
  try {
    fixed = await fixWithLLM(errorText, ragHits, f);
    ({ok,codes} = verify(fixed, edition, crateType));
  } catch(e){
    console.log(`ERROR: ${e.message.slice(0,60)}`);
    nFailed++; continue;
  }

  if (ok) {
    writeFileSync(join(OUT_DIR,f), fixed,'utf-8');
    console.log(`✓ 修正成功`);
    nFixed++;
  } else {
    console.log(`✗ 残エラー [${codes.join(',')}]`);
    nFailed++;
  }
}

console.log(`\n${'═'.repeat(60)}`);
console.log(`LLM 修正成功: ${nFixed} / ${targets.length}`);
console.log(`autofix 成功: ${alreadyFixed.size}`);
console.log(`合計修正率:   ${nFixed+alreadyFixed.size} / ${allFiles.length} (${((nFixed+alreadyFixed.size)/allFiles.length*100).toFixed(1)}%)`);
