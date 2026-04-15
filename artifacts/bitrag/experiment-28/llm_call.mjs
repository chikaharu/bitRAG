import { readFileSync, readdirSync, writeFileSync } from 'fs';
import { join } from 'path';

const baseURL = process.env.AI_INTEGRATIONS_OPENAI_BASE_URL;
const apiKey = process.env.AI_INTEGRATIONS_OPENAI_API_KEY;

if (!baseURL || !apiKey) {
  console.error('Missing AI_INTEGRATIONS_OPENAI_BASE_URL or AI_INTEGRATIONS_OPENAI_API_KEY');
  process.exit(1);
}

const contextDir = join(import.meta.dirname, 'contexts');
const files = readdirSync(contextDir).filter(f => f.endsWith('.json')).sort();
const contexts = files.map(f => JSON.parse(readFileSync(join(contextDir, f), 'utf-8')));

console.log(`=== bitRAG → LLM パイプライン (gpt-5.2) ===`);
console.log(`コンテキスト: ${contexts.length} 件\n`);

const results = [];

for (let i = 0; i < contexts.length; i++) {
  const ctx = contexts[i];
  const sep = '━'.repeat(60);
  console.log(sep);
  console.log(`【クエリ ${i + 1}】${ctx.query}`);
  console.log(`  coverage: ${(ctx.coverage * 100).toFixed(0)}%  docs: ${ctx.n_docs}  est_tokens: ~${ctx.token_estimate}`);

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
        { role: 'system', content: ctx.system },
        { role: 'user', content: `[CONTEXT]\n${ctx.passages}\n\n[QUERY]\n${ctx.query}\n\n[INSTRUCTION]\n${ctx.instruction}` },
      ],
    }),
  });

  const data = await resp.json();
  const elapsed = Date.now() - t0;

  if (!resp.ok) {
    console.log(`  ERROR: ${resp.status} ${JSON.stringify(data)}`);
    results.push({ query: ctx.query, error: data });
    continue;
  }

  const reply = data.choices?.[0]?.message?.content ?? '(empty)';
  const usage = data.usage;

  console.log(`\n  LLM応答 (${elapsed}ms):`);
  console.log(`  ${reply}`);
  console.log(`\n  tokens: prompt=${usage?.prompt_tokens} completion=${usage?.completion_tokens} total=${usage?.total_tokens}\n`);

  results.push({
    query: ctx.query,
    coverage: ctx.coverage,
    n_docs: ctx.n_docs,
    reply,
    latency_ms: elapsed,
    prompt_tokens: usage?.prompt_tokens,
    completion_tokens: usage?.completion_tokens,
  });
}

const outPath = join(import.meta.dirname, 'llm_results.json');
writeFileSync(outPath, JSON.stringify(results, null, 2));
console.log(`\n結果を保存: ${outPath}`);
