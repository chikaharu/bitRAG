/**
 * pseudo=off vs pseudo=on の RAGコンテキスト圧縮性能比較
 *
 * 既存 llm_results.json (pseudo=off) と同クエリを
 * pseudo=on で再生成 → LLM応答 → LLM-as-Judge → 比較表
 */
import { readFileSync, writeFileSync } from 'fs';
import { join } from 'path';
import { execFileSync } from 'child_process';

const baseURL = process.env.AI_INTEGRATIONS_OPENAI_BASE_URL;
const apiKey  = process.env.AI_INTEGRATIONS_OPENAI_API_KEY;
const dir     = import.meta.dirname;

const BIN    = join(dir, 'pipeline/target/release/bitrag');
const LIB    = join(dir, 'pipeline/target/release/libbitrag_modes.so');
const CORPUS = join(dir, '../experiment-20/corpus.txt');

const existing = JSON.parse(readFileSync(join(dir, 'llm_results.json'), 'utf-8'));

// ─── Rust パイプライン呼び出し ─────────────────────────────────────
function getPassages(query, mode, pseudo) {
  const args = [
    'compress',
    '--lib',    LIB,
    '--corpus', CORPUS,
    '--query',  query,
    '--mode',   mode,
    '--max-docs', '4',
    '--cov',    '0.9',
  ];
  if (pseudo) args.push('--pseudo');
  try {
    const out = execFileSync(BIN, args, { encoding: 'utf-8', stdio: ['pipe','pipe','ignore'] });
    return JSON.parse(out.trim());
  } catch { return null; }
}

// ─── LLM 応答生成 ──────────────────────────────────────────────────
async function callLLM(passages, query) {
  const system = `あなたは日本語文学の知識を持つアシスタントです。
[CONTEXT] に示した文書のみを根拠に [QUERY] に答えてください。
文書に記載のない情報は「文書に記載なし」と明示してください。
引用は [番号] 形式で示してください。`;

  const resp = await fetch(`${baseURL}/chat/completions`, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json', 'Authorization': `Bearer ${apiKey}` },
    body: JSON.stringify({
      model: 'gpt-5.2',
      max_completion_tokens: 1024,
      messages: [
        { role: 'system', content: system },
        { role: 'user',   content: `[CONTEXT]\n${passages}\n\n[QUERY]\n${query}` },
      ],
    }),
  });
  const data = await resp.json();
  return data.choices?.[0]?.message?.content ?? '';
}

// ─── LLM-as-Judge ──────────────────────────────────────────────────
const JUDGE_SYSTEM = `RAG応答品質を5軸(1-5点)で評価。JSON のみ出力:
{"faithfulness":{"score":N,"reason":"..."},"relevance":{"score":N,"reason":"..."},"grounding":{"score":N,"reason":"..."},"conciseness":{"score":N,"reason":"..."},"retrieval":{"score":N,"reason":"..."}}`;

async function judge(passages, query, reply) {
  const resp = await fetch(`${baseURL}/chat/completions`, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json', 'Authorization': `Bearer ${apiKey}` },
    body: JSON.stringify({
      model: 'gpt-5.2',
      max_completion_tokens: 1024,
      messages: [
        { role: 'system', content: JUDGE_SYSTEM },
        { role: 'user',   content: `[参照文書]\n${passages}\n\n[クエリ]\n${query}\n\n[LLM応答]\n${reply}\n\nJSON のみ。` },
      ],
    }),
  });
  const data = await resp.json();
  const raw = data.choices?.[0]?.message?.content ?? '';
  const start = raw.indexOf('{');
  let end = raw.lastIndexOf('}');
  while (end > start) {
    try { return JSON.parse(raw.slice(start, end + 1)); } catch { end = raw.lastIndexOf('}', end - 1); }
  }
  return null;
}

const axes = ['faithfulness','relevance','grounding','conciseness','retrieval'];
const MODES = ['b','c','d','e','f'];
const LABEL = { b:'B:plain', c:'C:branch', d:'D:cont', e:'E:fiction', f:'F:torus' };

// ─── メイン ────────────────────────────────────────────────────────
console.log('=== pseudo=off vs pseudo=on RAG圧縮性能比較 ===\n');

const comparison = [];

for (let qi = 0; qi < existing.length; qi++) {
  const r = existing[qi];
  console.log('━'.repeat(70));
  console.log(`【Q${qi+1}】${r.query}\n`);

  const qComp = { query: r.query, modes: {} };

  for (const mode of MODES) {
    const off = r.modes[mode];
    if (!off || off.error) continue;

    // pseudo=on でパッセージを新規生成
    const onResult = getPassages(r.query, mode, true);
    if (!onResult) { console.log(`  ${LABEL[mode]}: passage 生成失敗`); continue; }

    // LLM 応答 (pseudo=on)
    const onReply = await callLLM(onResult.passages, r.query);

    // Judge: pseudo=off
    const offJudge = await judge(off.passages, r.query, off.reply);
    // Judge: pseudo=on
    const onJudge  = await judge(onResult.passages, r.query, onReply);

    const offAvg = offJudge ? axes.map(a=>offJudge[a]?.score??0).reduce((a,b)=>a+b,0)/axes.length : 0;
    const onAvg  = onJudge  ? axes.map(a=>onJudge[a]?.score??0).reduce((a,b)=>a+b,0)/axes.length  : 0;
    const delta  = onAvg - offAvg;
    const sign   = delta > 0 ? '+' : '';

    console.log(`  ${LABEL[mode].padEnd(12)}`
      + `  chars: ${String(off.chars).padStart(3)} → ${String(onResult.chars).padStart(3)}`
      + `  info: ${(off.info*100).toFixed(0)}% → ${(onResult.info*100).toFixed(0)}%`
      + `  Judge: ${offAvg.toFixed(2)} → ${onAvg.toFixed(2)}  (${sign}${delta.toFixed(2)})`);

    // relevance の変化を特記 (最も影響が出やすい軸)
    if (offJudge && onJudge) {
      const rOff = offJudge.relevance?.score ?? 0;
      const rOn  = onJudge.relevance?.score  ?? 0;
      if (rOff !== rOn) {
        console.log(`    relevance: ${rOff} → ${rOn}  (${onJudge.relevance?.reason?.slice(0,60)})`);
      }
    }

    qComp.modes[mode] = { off: { chars:off.chars, info:off.info, avg:offAvg, judge:offJudge },
                           on:  { chars:onResult.chars, info:onResult.info, avg:onAvg, judge:onJudge } };
  }
  comparison.push(qComp);
  console.log();
}

// ─── 全体集計 ──────────────────────────────────────────────────────
console.log('\n' + '═'.repeat(70));
console.log('=== モード別 集計 ===\n');
console.log('Mode'.padEnd(14) + 'chars(off→on)'.padEnd(18) + 'info(off→on)'.padEnd(18) + 'Judge(off→on)');
console.log('─'.repeat(68));

for (const mode of MODES) {
  const rows = comparison.map(q=>q.modes[mode]).filter(Boolean);
  if (!rows.length) continue;
  const avgCharOff = rows.reduce((s,r)=>s+r.off.chars,0)/rows.length;
  const avgCharOn  = rows.reduce((s,r)=>s+r.on.chars, 0)/rows.length;
  const avgInfoOff = rows.reduce((s,r)=>s+r.off.info, 0)/rows.length;
  const avgInfoOn  = rows.reduce((s,r)=>s+r.on.info,  0)/rows.length;
  const avgJOff    = rows.reduce((s,r)=>s+r.off.avg,  0)/rows.length;
  const avgJOn     = rows.reduce((s,r)=>s+r.on.avg,   0)/rows.length;
  const d = avgJOn - avgJOff;
  console.log(
    LABEL[mode].padEnd(14)
    + `${avgCharOff.toFixed(0)} → ${avgCharOn.toFixed(0)}`.padEnd(18)
    + `${(avgInfoOff*100).toFixed(0)}% → ${(avgInfoOn*100).toFixed(0)}%`.padEnd(18)
    + `${avgJOff.toFixed(2)} → ${avgJOn.toFixed(2)}  (${d>=0?'+':''}${d.toFixed(2)})`
  );
}

writeFileSync(join(dir, 'pseudo_comparison.json'), JSON.stringify(comparison, null, 2));
console.log('\n詳細を保存: pseudo_comparison.json');
