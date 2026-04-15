import { readFileSync, readdirSync, writeFileSync } from 'fs';
import { join } from 'path';

const baseURL = process.env.AI_INTEGRATIONS_OPENAI_BASE_URL;
const apiKey  = process.env.AI_INTEGRATIONS_OPENAI_API_KEY;

const dir = join(import.meta.dirname, 'contexts');
const files = readdirSync(dir).filter(f => f.endsWith('.json')).sort();
const contexts = files.map(f => JSON.parse(readFileSync(join(dir, f), 'utf-8')));

async function callLLM(system, passages, query, instruction) {
  const t0 = Date.now();
  const resp = await fetch(`${baseURL}/chat/completions`, {
    method: 'POST',
    headers: {
      'Content-Type': 'application/json',
      'Authorization': `Bearer ${apiKey}`,
    },
    body: JSON.stringify({
      model: 'gpt-5.2',
      max_completion_tokens: 8192,
      messages: [
        { role: 'system', content: system },
        { role: 'user', content: `[CONTEXT]\n${passages}\n\n[QUERY]\n${query}\n\n[INSTRUCTION]\n${instruction}` },
      ],
    }),
  });
  const data = await resp.json();
  return {
    reply: data.choices?.[0]?.message?.content ?? '(error)',
    latency_ms: Date.now() - t0,
    prompt_tokens: data.usage?.prompt_tokens,
    completion_tokens: data.usage?.completion_tokens,
  };
}

const JUDGE_SYSTEM = `あなたは RAG 応答の品質を比較評価する審判です。
2つの応答 (A=非圧縮, B=圧縮) を比較し、各軸で A/B/TIE を判定してください。

軸:
1. 忠実性 (Faithfulness): 文書のみに基づいているか
2. 関連性 (Relevance): クエリの意図に答えているか
3. 根拠明示 (Grounding): 引用・記載なし表示の正確性
4. 簡潔性 (Conciseness): 無駄のなさ

出力 (JSON):
{"faithfulness":{"winner":"A|B|TIE","reason":"..."},"relevance":{"winner":"A|B|TIE","reason":"..."},"grounding":{"winner":"A|B|TIE","reason":"..."},"conciseness":{"winner":"A|B|TIE","reason":"..."},"overall":"A|B|TIE"}`;

console.log('=== 実験29: Full vs Compressed LLM 応答比較 ===\n');

const results = [];

for (let i = 0; i < contexts.length; i++) {
  const ctx = contexts[i];
  const sep = '━'.repeat(60);
  console.log(sep);
  console.log(`【クエリ ${i+1}】${ctx.query}`);
  console.log(`  圧縮率: ${(ctx.compression_ratio * 100).toFixed(1)}%  情報保持: ${(ctx.info_preserved * 100).toFixed(1)}%`);
  console.log(`  元: ${ctx.original_chars}文字  圧縮: ${ctx.compressed_chars}文字\n`);

  const [fullRes, compRes] = await Promise.all([
    callLLM(ctx.system, ctx.passages_full, ctx.query, ctx.instruction),
    callLLM(ctx.system, ctx.passages_compressed, ctx.query, ctx.instruction),
  ]);

  console.log(`  [A] 非圧縮 (${fullRes.latency_ms}ms, ${fullRes.prompt_tokens}→${fullRes.completion_tokens} tok):`);
  console.log(`      ${fullRes.reply}\n`);
  console.log(`  [B] 圧縮版 (${compRes.latency_ms}ms, ${compRes.prompt_tokens}→${compRes.completion_tokens} tok):`);
  console.log(`      ${compRes.reply}\n`);

  const tokenSaving = ((fullRes.prompt_tokens - compRes.prompt_tokens) / fullRes.prompt_tokens * 100).toFixed(1);
  console.log(`  トークン削減: ${tokenSaving}% (${fullRes.prompt_tokens} → ${compRes.prompt_tokens})\n`);

  // LLM-as-judge
  const judgeResp = await fetch(`${baseURL}/chat/completions`, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json', 'Authorization': `Bearer ${apiKey}` },
    body: JSON.stringify({
      model: 'gpt-5.2',
      max_completion_tokens: 2048,
      messages: [
        { role: 'system', content: JUDGE_SYSTEM },
        { role: 'user', content: `[参照文書]\n${ctx.passages_full}\n\n[クエリ]\n${ctx.query}\n\n[応答A (非圧縮)]\n${fullRes.reply}\n\n[応答B (圧縮)]\n${compRes.reply}` },
      ],
    }),
  });
  const judgeData = await judgeResp.json();
  const judgeRaw = judgeData.choices?.[0]?.message?.content ?? '';
  const judgeMatch = judgeRaw.match(/\{[\s\S]*\}/);
  let evaluation = {};
  if (judgeMatch) {
    try { evaluation = JSON.parse(judgeMatch[0]); } catch {}
  }

  console.log('  【審判結果】');
  for (const [axis, val] of Object.entries(evaluation)) {
    if (axis === 'overall') {
      console.log(`    総合: ${val}`);
    } else if (val?.winner) {
      console.log(`    ${axis}: ${val.winner}  ${val.reason || ''}`);
    }
  }
  console.log();

  results.push({
    query: ctx.query,
    compression_ratio: ctx.compression_ratio,
    info_preserved: ctx.info_preserved,
    full: fullRes,
    compressed: compRes,
    token_saving_pct: parseFloat(tokenSaving),
    evaluation,
  });
}

console.log('\n=== 総合サマリ ===');
const avgTokenSaving = results.reduce((s, r) => s + r.token_saving_pct, 0) / results.length;
const avgCompression = results.reduce((s, r) => s + r.compression_ratio, 0) / results.length;
const avgInfo = results.reduce((s, r) => s + r.info_preserved, 0) / results.length;
console.log(`  平均圧縮率: ${(avgCompression * 100).toFixed(1)}%`);
console.log(`  平均情報保持率: ${(avgInfo * 100).toFixed(1)}%`);
console.log(`  平均トークン削減: ${avgTokenSaving.toFixed(1)}%`);

const overalls = results.map(r => r.evaluation?.overall).filter(Boolean);
console.log(`  審判結果: ${overalls.join(', ')}`);

writeFileSync(join(import.meta.dirname, 'compare_results.json'), JSON.stringify(results, null, 2));
console.log('\n結果保存: compare_results.json');
