// experiment-39: LLM fallback — rustc が修正提案を出せない29件を修正
// RAG: github_corpus の nibble Jaccard (experiment-36 方式) で類似コード取得
// LLM: gpt-5.2-codex (Responses API) にエラー + RAG context を渡す

import { execSync } from 'child_process';
import { readFileSync, writeFileSync, unlinkSync, readdirSync, mkdirSync, existsSync } from 'fs';
import { join } from 'path';
import { tmpdir } from 'os';
import OpenAI from 'openai';

const DATASET  = '../experiment-38/rust_ui_dataset';
const CORPUS   = '../experiment-37.3/github_corpus';
const FIXED_IN = './fixed';           // autofix.mjs の成果物
const OUT_DIR  = './fixed_llm';
mkdirSync(OUT_DIR, { recursive: true });

const client = new OpenAI({
  baseURL: 'https://api.cerebras.ai/v1',
  apiKey:  process.env.CEREBRAS_API_KEY,
});

// ── nibble ユーティリティ (experiment-36 と同一) ────────────
function nibHex(str, maxBytes=6) {
  const bytes = [];
  for (let i = 0; i < str.length && bytes.length < maxBytes; i++) {
    const c = str.charCodeAt(i);
    if (c < 0x80) bytes.push(c);
    else if (c < 0x800) { bytes.push(0xC0|(c>>6)); bytes.push(0x80|(c&0x3F)); }
    else { bytes.push(0xE0|(c>>12)); bytes.push(0x80|((c>>6)&0x3F)); bytes.push(0x80|(c&0x3F)); }
  }
  while (bytes.length < maxBytes) bytes.push(0);
  return bytes.slice(0,maxBytes).map(b=>b.toString(16).padStart(2,'0')).join('');
}
function makeGramBits(hex) {
  const buf = new Uint32Array(32);
  for (let i = 0; i+1 < hex.length; i++) {
    const g = (parseInt(hex[i],16)<<4)|parseInt(hex[i+1],16);
    const seg = i%4, bit=(seg<<8)|g;
    buf[bit>>5] |= 1<<(bit&31);
  }
  return buf;
}
function popcount32(x){x-=(x>>1)&0x55555555;x=(x&0x33333333)+((x>>2)&0x33333333);return(((x+(x>>4))&0x0f0f0f0f)*0x01010101)>>>24;}
function jaccard(a,b){let and=0,or=0;for(let i=0;i<32;i++){and+=popcount32(a[i]&b[i]);or+=popcount32(a[i]|b[i]);}return or?and/or:0;}

// ── corpus 構築 ──────────────────────────────────────────────
function collectRs(dir) {
  const out = [];
  for (const e of readdirSync(dir,{withFileTypes:true})) {
    const p = join(dir,e.name);
    if (e.isDirectory()) out.push(...collectRs(p));
    else if (e.name.endsWith('.rs')) out.push(p);
  }
  return out.sort();
}
const corpusFiles = collectRs(CORPUS);
const corpusTexts = corpusFiles.map(f=>readFileSync(f,'utf-8'));

// corpus 各ファイルを関数単位でチャンク化 (fn ... { ... })
function chunkByFn(src) {
  const chunks = [];
  const re = /(?:pub\s+)?(?:async\s+)?fn\s+\w+[^{]*\{/g;
  let m, prev = 0;
  while ((m = re.exec(src)) !== null) {
    if (m.index > prev+10) chunks.push(src.slice(prev, m.index).trim());
    prev = m.index;
  }
  chunks.push(src.slice(prev).trim());
  return chunks.filter(c=>c.length>20).slice(0,30); // 長すぎるファイルは30チャンクまで
}

// corpus をチャンク + bitset 化 (起動時1回)
const corpusChunks = []; // {file, text, bits}
for (let i=0;i<corpusTexts.length;i++) {
  for (const chunk of chunkByFn(corpusTexts[i])) {
    corpusChunks.push({
      file: corpusFiles[i],
      text: chunk,
      bits: makeGramBits(nibHex(chunk.slice(0,200),6)),
    });
  }
}
console.log(`corpus チャンク数: ${corpusChunks.length}`);

// ── RAG: クエリコードに最も類似した corpus チャンク取得 ──────
function retrieveRAG(queryCode, topK=3) {
  const qbits = makeGramBits(nibHex(queryCode.slice(0,200),6));
  const scored = corpusChunks
    .map(c=>({...c, j: jaccard(qbits, c.bits)}))
    .sort((a,b)=>b.j-a.j)
    .slice(0,topK);
  return scored;
}

// ── rustc エラー取得 ─────────────────────────────────────────
function detectEnv(src) {
  const edMatch = src.match(/^\/\/\s*edition:\s*(\d+)/m);
  const edition = edMatch?edMatch[1]:'2021';
  const crateType = /\bfn\s+main\s*\(/.test(src)?'bin':'lib';
  return {edition,crateType};
}

function getRustcError(src, edition, crateType) {
  const cleaned = src
    .replace(/^\/\/\s*compile-flags:.*$/mg,'')
    .replace(/^\/\/\s*edition:.*$/mg,'')
    .replace(/^\/\/[~@!\[].*/mg,'');
  const tmp = join(tmpdir(),`llm_${process.pid}_${Date.now()}.rs`);
  writeFileSync(tmp, cleaned,'utf-8');
  let err='';
  try {
    execSync(
      `rustc --edition ${edition} --crate-type ${crateType} --cap-lints allow --emit=metadata -o ${tmp}.meta ${tmp}`,
      {timeout:10000,encoding:'utf-8',stdio:['pipe','pipe','pipe']}
    );
  } catch(e){ err=(e.stderr??'')+(e.stdout??''); }
  try{unlinkSync(tmp);unlinkSync(tmp+'.meta');}catch{}
  // エラーメッセージのみ抽出 (ファイルパス・行番号は除去)
  return err.split('\n')
    .filter(l=>l.match(/^error/)||l.match(/^\s+\|/)||l.match(/^\s+=\s/))
    .slice(0,40).join('\n');
}

// ── LLM 修正 ────────────────────────────────────────────────
async function fixWithLLM(src, errorMsg, ragChunks, fname) {
  const ragContext = ragChunks.map((c,i)=>
    `// [例${i+1}] ${c.file.split('/').slice(-2).join('/')} (類似度 ${c.j.toFixed(3)})\n${c.text.slice(0,400)}`
  ).join('\n\n');

  const prompt = `以下の Rust コードにコンパイルエラーがあります。エラーを修正した完全な Rust コードのみを出力してください。説明や \`\`\` は不要です。

## エラーメッセージ
${errorMsg}

## 修正対象コード (${fname})
${src.slice(0,1200)}

## 参考: 類似する正常な Rust コード (RAG)
${ragContext}`;

  const response = await client.chat.completions.create({
    model: 'qwen-3-235b-a22b-instruct-2507',
    messages: [{ role: 'user', content: prompt }],
    max_tokens: 1200,
    temperature: 0,
  });

  const raw = response.choices[0]?.message?.content ?? '';
  // Markdown コードブロック (```rust ... ``` or ``` ... ```) を抽出
  const codeMatch = raw.match(/```(?:rust)?\n?([\s\S]*?)```/);
  return codeMatch ? codeMatch[1].trim() : raw.trim();
}

// ── 検証 ────────────────────────────────────────────────────
function verify(fixedSrc, edition, crateType) {
  // LLM 出力から crate-type を再判定 (fn main が消えていることがある)
  const hasMain = /\bfn\s+main\s*\(/.test(fixedSrc);
  const effectiveCrateType = hasMain ? 'bin' : 'lib';

  const tmp = join(tmpdir(),`ver_${process.pid}_${Date.now()}.rs`);
  writeFileSync(tmp,fixedSrc,'utf-8');
  let ok=false, codes=[];
  try {
    execSync(
      `rustc --edition ${edition} --crate-type ${effectiveCrateType} --cap-lints allow --emit=metadata -o ${tmp}.meta ${tmp}`,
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

// ── メインループ: "提案なし" ファイルのみ処理 ─────────────────
const allFiles = readdirSync(DATASET).filter(f=>f.endsWith('.rs')).sort();

// autofix で完全修正済みのファイルをスキップ
const alreadyFixed = new Set(
  readdirSync(FIXED_IN).filter(f=>f.endsWith('.rs'))
);

// 提案なし判定: autofix で fixed に入っていない & エラーあり
const targets = allFiles.filter(f=>{
  if (alreadyFixed.has(f)) return false; // 既に修正済み
  const src=readFileSync(join(DATASET,f),'utf-8');
  const {edition,crateType}=detectEnv(src);
  const err=getRustcError(src,edition,crateType);
  return err.includes('error'); // エラーがあるもの
});

console.log(`\nLLM fallback 対象: ${targets.length} ファイル\n`);

let nFixed=0, nFailed=0;
for (const f of targets) {
  const src = readFileSync(join(DATASET,f),'utf-8');
  const {edition,crateType} = detectEnv(src);
  const errorMsg = getRustcError(src,edition,crateType);
  const ragChunks = retrieveRAG(src, 3);

  process.stdout.write(`  LLM: ${f.slice(0,48).padEnd(48)} ... `);

  let fixed='', ok=false, codes=[];
  try {
    fixed = await fixWithLLM(src, errorMsg, ragChunks, f);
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
console.log(`合計修正率:   ${nFixed + alreadyFixed.size} / ${allFiles.length} (${((nFixed+alreadyFixed.size)/allFiles.length*100).toFixed(1)}%)`);
