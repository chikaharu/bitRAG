import { readFileSync, writeFileSync } from 'fs';
import { join } from 'path';

const baseURL = process.env.AI_INTEGRATIONS_OPENAI_BASE_URL;
const apiKey  = process.env.AI_INTEGRATIONS_OPENAI_API_KEY;

const dir = import.meta.dirname;
const results  = JSON.parse(readFileSync(join(dir, 'llm_results.json'), 'utf-8'));
const contexts = [1,2,3,4].map(i =>
  JSON.parse(readFileSync(join(dir, `contexts/context_${i}.json`), 'utf-8'))
);

const JUDGE_SYSTEM = `あなたは RAG システムの応答品質を評価する審判です。
以下の5軸で 1-5 点をつけ、各軸ごとに根拠を1文で示してください。

1. 忠実性 (Faithfulness): 応答が参照文書の内容のみに基づいているか。文書にない情報を生成していないか。
2. 関連性 (Relevance): 応答がクエリの意図に適切に答えているか。
3. 根拠明示 (Grounding): 「文書に記載なし」の正しい使用、引用番号の正確性。
4. 簡潔性 (Conciseness): 冗長な解釈・修辞を避け、文書の事実を簡潔に伝えているか。
5. 検索品質 (Retrieval): 提供された参照文書がクエリに対して適切か（無関係な文書が混在していないか）。

出力フォーマット (JSON):
{"faithfulness":{"score":N,"reason":"..."},"relevance":{"score":N,"reason":"..."},"grounding":{"score":N,"reason":"..."},"conciseness":{"score":N,"reason":"..."},"retrieval":{"score":N,"reason":"..."}}`;

async function judge(ctx, result) {
  const userMsg = `[参照文書]
${ctx.passages}

[クエリ]
${ctx.query}

[LLM応答]
${result.reply}

上記を評価してください。JSON のみ出力。`;

  const resp = await fetch(`${baseURL}/chat/completions`, {
    method: 'POST',
    headers: {
      'Content-Type': 'application/json',
      'Authorization': `Bearer ${apiKey}`,
    },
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
  const raw = data.choices?.[0]?.message?.content ?? '';
  const jsonMatch = raw.match(/\{[\s\S]*\}/);
  if (!jsonMatch) return { error: 'parse_fail', raw };
  return JSON.parse(jsonMatch[0]);
}

console.log('=== bitRAG LLM応答精度評価 (LLM-as-Judge) ===\n');

const evals = [];

for (let i = 0; i < results.length; i++) {
  const ctx = contexts[i];
  const res = results[i];
  console.log(`━━━ クエリ ${i+1}: ${ctx.query.slice(0,30)}... ━━━`);

  const ev = await judge(ctx, res);
  evals.push({ query: ctx.query, ...ev });

  if (ev.error) {
    console.log(`  ERROR: ${ev.raw?.slice(0,100)}`);
    continue;
  }

  for (const [axis, val] of Object.entries(ev)) {
    console.log(`  ${axis}: ${val.score}/5  ${val.reason}`);
  }
  console.log();
}

console.log('\n=== 軸別平均スコア ===');
const axes = ['faithfulness','relevance','grounding','conciseness','retrieval'];
for (const axis of axes) {
  const scores = evals.filter(e => e[axis]?.score).map(e => e[axis].score);
  const avg = scores.reduce((a,b) => a+b, 0) / scores.length;
  console.log(`  ${axis}: ${avg.toFixed(2)}`);
}

console.log('\n=== 手動精度分析 ===\n');

console.log('【クエリ1 問題点】');
console.log('  文書[2]「じゃ忘れないでね…死ぬのかと思っていた」は完全に無関係。');
console.log('  nonce tier-1 ヒットだが、文字 n-gram の偶発重複。');
console.log('  → 検索側: nonce_hits だけでなく Jaccard スコア下限閾値が必要\n');

console.log('【クエリ3 問題点】');
console.log('  LLMが文書を過剰解釈。「失恋に直面した心は…」は文書にない。');
console.log('  「失恋」は検索語だが、どの文書にも出現しない → 指摘なし。');
console.log('  → プロンプト改善: 解釈禁止、事実引用のみ指示\n');

console.log('【改善案】');
console.log('  1. system プロンプト強化: 「文書の表現をそのまま引用し、独自の解釈・修辞を加えないでください」');
console.log('  2. 検索フィルタ: Jaccard < 0.01 の文書を除外 (nonce-only の偶発ヒット排除)');
console.log('  3. キーワードカバレッジ表示: 各クエリ語の文書内出現状況をコンテキストに含める');

writeFileSync(join(dir, 'eval_results.json'), JSON.stringify(evals, null, 2));
console.log('\n評価結果を保存: eval_results.json');
