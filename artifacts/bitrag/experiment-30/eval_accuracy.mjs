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
  // 最初の { から最後の } を探す (greedy より安全な段階的試行)
  const start = raw.indexOf('{');
  if (start === -1) return { error: 'parse_fail', raw };
  let end = raw.lastIndexOf('}');
  while (end > start) {
    try {
      return JSON.parse(raw.slice(start, end + 1));
    } catch (_) {
      end = raw.lastIndexOf('}', end - 1);
    }
  }
  return { error: 'parse_fail', raw: raw.slice(0, 120) };
}

const axes = ['faithfulness', 'relevance', 'grounding', 'conciseness', 'retrieval'];
const ALL_MODES = ['b', 'c', 'd', 'e', 'f'];
const MODE_LABEL = { b: 'B:plain', c: 'C:branch', d: 'D:cont', e: 'E:fiction', f: 'F:torus' };

console.log('=== 実験30 LLM応答精度評価 (LLM-as-Judge) ===\n');
console.log('比較: Mode B (plain SVD) / C (分岐重視) / D (連続強調) / E (虚構挿入) / F (トーラスFFT)\n');

const evals = [];

for (let i = 0; i < results.length; i++) {
  const r   = results[i];
  const sep = '━'.repeat(70);
  console.log(sep);
  console.log(`【クエリ ${i+1}】${r.query}`);

  const modeEvals = {};

  for (const mode of ALL_MODES) {
    const m = r.modes[mode];
    if (!m || m.error) {
      if (m?.error) console.log(`  Mode ${MODE_LABEL[mode]}: スキップ (エラー)`);
      continue;
    }

    const ficStr = mode === 'e' && m.fic_cov != null
      ? ` ficCov=${(m.fic_cov*100).toFixed(0)}% nFic=${m.n_fic}`
      : '';
    console.log(`\n  ── Mode ${MODE_LABEL[mode]} (chars=${m.chars} info=${(m.info*100).toFixed(0)}%${ficStr}) ──`);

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
const activeModes = ALL_MODES.filter(mode =>
  evals.some(ev => ev.modes[mode] && !ev.modes[mode].error)
);

console.log('\n\n' + '═'.repeat(70));
console.log('=== モード別 軸平均スコア ===\n');

const header = '軸'.padEnd(16) + activeModes.map(m => MODE_LABEL[m].padEnd(12)).join('');
console.log(header);
console.log('─'.repeat(16 + activeModes.length * 12));

for (const axis of axes) {
  const scores = Object.fromEntries(activeModes.map(m => [m, []]));
  for (const ev of evals) {
    for (const mode of activeModes) {
      const s = ev.modes[mode]?.[axis]?.score;
      if (s) scores[mode].push(s);
    }
  }
  const avg = (arr) => arr.length ? (arr.reduce((a,b)=>a+b,0)/arr.length).toFixed(2) : '-';
  const row = axis.padEnd(16) + activeModes.map(m => avg(scores[m]).padEnd(12)).join('');
  console.log(row);
}

// 総合平均
const totals = Object.fromEntries(activeModes.map(m => [m, []]));
for (const ev of evals) {
  for (const mode of activeModes) {
    const sc = axes.map(a => ev.modes[mode]?.[a]?.score).filter(Boolean);
    if (sc.length === axes.length) totals[mode].push(sc.reduce((a,b)=>a+b,0)/sc.length);
  }
}
const avg = (arr) => arr.length ? (arr.reduce((a,b)=>a+b,0)/arr.length).toFixed(2) : '-';

console.log('─'.repeat(16 + activeModes.length * 12));
const totRow = '総合平均'.padEnd(16) + activeModes.map(m => avg(totals[m]).padEnd(12)).join('');
console.log(totRow);

// ── 圧縮率 vs 品質 サマリ ─────────────────────────────────────────
console.log('\n\n=== 圧縮率 vs LLM品質 トレードオフ ===\n');
const firstCtx = results[0];
const comprModes = activeModes.filter(m => results[0]?.modes[m]?.chars != null);
for (const mode of comprModes) {
  const allChars = results.map(r => r.modes[mode]?.chars ?? 0);
  const allInfo  = results.map(r => r.modes[mode]?.info  ?? 0);
  const avgChars = allChars.reduce((a,b)=>a+b,0) / allChars.length;
  const avgInfo  = allInfo.reduce((a,b)=>a+b,0)  / allInfo.length;
  const qual     = avg(totals[mode]);
  console.log(`  ${MODE_LABEL[mode].padEnd(12)}: chars≈${avgChars.toFixed(0)} info=${(avgInfo*100).toFixed(0)}% LLM品質=${qual}/5`);
}

writeFileSync(join(dir, 'eval_results.json'), JSON.stringify(evals, null, 2));
console.log('\n評価結果を保存: eval_results.json');
