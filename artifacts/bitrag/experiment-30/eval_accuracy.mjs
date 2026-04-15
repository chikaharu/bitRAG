import { readFileSync, writeFileSync } from 'fs';
import { join } from 'path';

const baseURL = process.env.AI_INTEGRATIONS_OPENAI_BASE_URL;
const apiKey  = process.env.AI_INTEGRATIONS_OPENAI_API_KEY;

const dir     = import.meta.dirname;
const results = JSON.parse(readFileSync(join(dir, 'llm_results.json'), 'utf-8'));

const JUDGE_SYSTEM = `あなたは RAG システムの応答品質を評価する審判です。
以下の5軸で 1-5 点をつけ、各軸ごとに根拠を1文で示してください。

1. 忠実性 (Faithfulness): 応答が参照文書の内容のみに基づいているか。文書にない情報を生成していないか。
2. 関連性 (Relevance): 応答がクエリの意図に適切に答えているか。
3. 根拠明示 (Grounding): 「文書に記載なし」の正しい使用、引用番号の正確性。
4. 簡潔性 (Conciseness): 冗長な解釈・修辞を避け、文書の事実を簡潔に伝えているか。
5. 検索品質 (Retrieval): 提供された参照文書がクエリに対して適切か（無関係な文書が混在していないか）。

出力フォーマット (JSON):
{"faithfulness":{"score":N,"reason":"..."},"relevance":{"score":N,"reason":"..."},"grounding":{"score":N,"reason":"..."},"conciseness":{"score":N,"reason":"..."},"retrieval":{"score":N,"reason":"..."}}`;

async function judge(passages, query, reply) {
  const userMsg = `[参照文書]\n${passages}\n\n[クエリ]\n${query}\n\n[LLM応答]\n${reply}\n\n上記を評価してください。JSON のみ出力。`;
  const resp = await fetch(`${baseURL}/chat/completions`, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json', 'Authorization': `Bearer ${apiKey}` },
    body: JSON.stringify({
      model: 'gpt-5.2',
      max_completion_tokens: 2048,
      messages: [
        { role: 'system', content: JUDGE_SYSTEM },
        { role: 'user',   content: userMsg },
      ],
    }),
  });
  const data = await resp.json();
  const raw  = data.choices?.[0]?.message?.content ?? '';
  const m    = raw.match(/\{[\s\S]*\}/);
  if (!m) return { error: 'parse_fail', raw };
  return JSON.parse(m[0]);
}

const axes = ['faithfulness', 'relevance', 'grounding', 'conciseness', 'retrieval'];

console.log('=== 実験30 LLM応答精度評価 (LLM-as-Judge) ===\n');
console.log('比較: Mode B (plain SVD) vs C (分岐重視) vs D (連続強調)\n');

const evals = [];

for (let i = 0; i < results.length; i++) {
  const r   = results[i];
  const sep = '━'.repeat(70);
  console.log(sep);
  console.log(`【クエリ ${i+1}】${r.query}`);

  const modeEvals = {};

  for (const mode of ['b', 'c', 'd']) {
    const m = r.modes[mode];
    if (!m || m.error) {
      console.log(`  Mode ${mode.toUpperCase()}: スキップ (エラー)`);
      continue;
    }

    const label = mode === 'b' ? 'B:plain' : mode === 'c' ? 'C:branch' : 'D:cont';
    console.log(`\n  ── Mode ${label} (chars=${m.chars} info=${(m.info*100).toFixed(0)}%) ──`);

    const ev = await judge(m.passages, r.query, m.reply);

    if (ev.error) {
      console.log(`    ERROR: ${ev.raw?.slice(0, 80)}`);
      modeEvals[mode] = ev;
      continue;
    }

    for (const axis of axes) {
      const v = ev[axis];
      console.log(`    ${axis.padEnd(14)} ${v.score}/5  ${v.reason}`);
    }
    const avg = axes.map(a => ev[a]?.score ?? 0).reduce((a,b) => a+b, 0) / axes.length;
    console.log(`    ${'平均'.padEnd(14)} ${avg.toFixed(2)}/5`);
    modeEvals[mode] = ev;
  }

  evals.push({ query: r.query, modes: modeEvals });
}

// ── モード別集計 ─────────────────────────────────────────────────
console.log('\n\n' + '═'.repeat(70));
console.log('=== モード別 軸平均スコア ===\n');
console.log(`${'軸'.padEnd(16)} ${'B:plain'.padEnd(10)} ${'C:branch'.padEnd(10)} ${'D:cont'.padEnd(10)}`);
console.log('─'.repeat(50));

for (const axis of axes) {
  const scores = { b: [], c: [], d: [] };
  for (const ev of evals) {
    for (const mode of ['b','c','d']) {
      const s = ev.modes[mode]?.[axis]?.score;
      if (s) scores[mode].push(s);
    }
  }
  const avg = (arr) => arr.length ? (arr.reduce((a,b)=>a+b,0)/arr.length).toFixed(2) : '-';
  console.log(`${axis.padEnd(16)} ${avg(scores.b).padEnd(10)} ${avg(scores.c).padEnd(10)} ${avg(scores.d).padEnd(10)}`);
}

// 総合平均
const totals = { b: [], c: [], d: [] };
for (const ev of evals) {
  for (const mode of ['b','c','d']) {
    const sc = axes.map(a => ev.modes[mode]?.[a]?.score).filter(Boolean);
    if (sc.length === axes.length) totals[mode].push(sc.reduce((a,b)=>a+b,0)/sc.length);
  }
}
const avg = (arr) => arr.length ? (arr.reduce((a,b)=>a+b,0)/arr.length).toFixed(2) : '-';
console.log('─'.repeat(50));
console.log(`${'総合平均'.padEnd(16)} ${avg(totals.b).padEnd(10)} ${avg(totals.c).padEnd(10)} ${avg(totals.d).padEnd(10)}`);

writeFileSync(join(dir, 'eval_results.json'), JSON.stringify(evals, null, 2));
console.log('\n評価結果を保存: eval_results.json');
