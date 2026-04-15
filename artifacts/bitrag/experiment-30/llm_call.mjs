import { readFileSync, readdirSync, writeFileSync } from 'fs';
import { join } from 'path';

const baseURL = process.env.AI_INTEGRATIONS_OPENAI_BASE_URL;
const apiKey  = process.env.AI_INTEGRATIONS_OPENAI_API_KEY;

if (!baseURL || !apiKey) {
  console.error('Missing AI_INTEGRATIONS_OPENAI_BASE_URL or AI_INTEGRATIONS_OPENAI_API_KEY');
  process.exit(1);
}

const contextDir = join(import.meta.dirname, 'contexts');
const files    = readdirSync(contextDir).filter(f => f.endsWith('.json')).sort();
const contexts = files.map(f => JSON.parse(readFileSync(join(contextDir, f), 'utf-8')));

console.log(`=== 実験30 LLM パイプライン (gpt-5.2) — 5モード比較 ===`);
console.log(`コンテキスト: ${contexts.length} 件  ×  5 モード (B/C/D/E/F)\n`);

async function callLLM(system, passages, query, instruction) {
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
        { role: 'user',   content: `[CONTEXT]\n${passages}\n\n[QUERY]\n${query}\n\n[INSTRUCTION]\n${instruction}` },
      ],
    }),
  });
  const data = await resp.json();
  if (!resp.ok) throw new Error(`${resp.status} ${JSON.stringify(data)}`);
  const reply  = data.choices?.[0]?.message?.content ?? '(empty)';
  const usage  = data.usage ?? {};
  return { reply, prompt_tokens: usage.prompt_tokens, completion_tokens: usage.completion_tokens };
}

const results = [];

for (let i = 0; i < contexts.length; i++) {
  const ctx = contexts[i];
  const sep = '━'.repeat(70);
  console.log(sep);
  console.log(`【クエリ ${i + 1}】${ctx.query}`);

  const modeResults = {};

  for (const mode of ['b', 'c', 'd', 'e', 'f']) {
    const passages = ctx[`passages_${mode}`];
    if (!passages) {
      console.log(`  [Mode ${mode.toUpperCase()}] passages なし — スキップ`);
      continue;
    }
    const label    = mode === 'b' ? 'B:plain'
                   : mode === 'c' ? 'C:branch'
                   : mode === 'd' ? 'D:cont'
                   : mode === 'e' ? 'E:fiction'
                   : 'F:torus';
    const chars    = ctx[`chars_${mode}`];
    const info     = ctx[`info_${mode}`];
    const ficCov   = mode === 'e' ? ctx.fic_cov_e : null;
    const nFic     = mode === 'e' ? ctx.n_fic_e   : null;

    const t0 = Date.now();
    let res;
    try {
      res = await callLLM(ctx.system, passages, ctx.query, ctx.instruction);
    } catch (e) {
      console.log(`  [Mode ${label}] ERROR: ${e.message}`);
      modeResults[mode] = { error: e.message };
      continue;
    }
    const elapsed = Date.now() - t0;

    const ficStr = ficCov !== null ? ` ficCov=${(ficCov*100).toFixed(0)}% nFic=${nFic}` : '';
    console.log(`\n  [Mode ${label}] chars=${chars} info=${(info*100).toFixed(0)}%${ficStr} (${elapsed}ms)`);
    console.log(`  └─ ${res.reply.replace(/\n/g, '\n     ')}`);
    console.log(`     tokens: prompt=${res.prompt_tokens} completion=${res.completion_tokens}`);

    modeResults[mode] = {
      passages,
      chars,
      info,
      ...(mode === 'e' ? { fic_cov: ficCov, n_fic: nFic } : {}),
      reply: res.reply,
      latency_ms: elapsed,
      prompt_tokens: res.prompt_tokens,
      completion_tokens: res.completion_tokens,
    };
  }

  results.push({
    query:   ctx.query,
    domain:  ctx.domain,
    modes:   modeResults,
    passages_full: ctx.passages_full,
  });
}

const outPath = join(import.meta.dirname, 'llm_results.json');
writeFileSync(outPath, JSON.stringify(results, null, 2));
console.log(`\n結果を保存: ${outPath}`);
