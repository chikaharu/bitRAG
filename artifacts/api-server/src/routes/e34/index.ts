import { Router, type IRouter } from "express";
import { execFile } from "child_process";
import path from "path";
import fs from "fs";
import { anthropic } from "@workspace/integrations-anthropic-ai";

const router: IRouter = Router();

const WORKSPACE_ROOT = path.resolve(process.cwd(), "../..");

const RUST_BINARY = path.join(
  WORKSPACE_ROOT,
  "artifacts/bitrag/experiment-34/rust/target/release/bitrag_e34"
);
const CORPUS_PATH = path.join(
  WORKSPACE_ROOT,
  "artifacts/bitrag/experiment-34/corpus.txt"
);

function validatePaths(): string | null {
  if (!fs.existsSync(RUST_BINARY)) {
    return `E34: Rust binary not found at ${RUST_BINARY}. Run 'cargo build --release' in artifacts/bitrag/experiment-34/rust/`;
  }
  if (!fs.existsSync(CORPUS_PATH)) {
    return `E34: Corpus not found at ${CORPUS_PATH}.`;
  }
  return null;
}

interface DocEntry {
  text: string;
  score: number;
  rank: number;
}

interface RustOutput {
  query: string;
  plain_context: DocEntry[];
  fiction_context: DocEntry[];
  fiction_alpha: number;
  plain_total_score: number;
  fiction_total_score: number;
}

function runRustBinary(query: string): Promise<RustOutput> {
  return new Promise((resolve, reject) => {
    const env = { ...process.env, CORPUS_PATH };
    execFile(RUST_BINARY, [query], { env, timeout: 15000 }, (err, stdout, stderr) => {
      if (err) {
        reject(new Error(`Rust binary error: ${err.message}\nstderr: ${stderr}`));
        return;
      }
      try {
        resolve(JSON.parse(stdout.trim()) as RustOutput);
      } catch (e) {
        reject(new Error(`JSON parse error: ${e}\nstdout: ${stdout}`));
      }
    });
  });
}

function buildPrompt(query: string, docs: DocEntry[], condition: string): string {
  const passages = docs
    .map((d, i) => `[${i + 1}] ${d.text}`)
    .join("\n");
  return `あなたは芥川龍之介の作品に詳しいアシスタントです（${condition}）。
以下の参照文書を根拠として回答してください。
ルール:
1. 回答は参照文書の記述のみに基づくこと。
2. 独自の解釈・推測を加えないこと。
3. 文書にない情報は「文書に記載なし」と明記すること。
4. 回答は簡潔に200文字以内で。

[参照文書]
${passages}

[質問]
${query}`;
}

function buildJudgePrompt(
  query: string,
  context: string,
  response: string
): string {
  return `あなたはRAGシステムの応答品質を評価する専門家です。
以下の評価を行い、JSONで回答してください。

[クエリ]
${query}

[参照コンテキスト]
${context}

[LLM応答]
${response}

評価基準:
- faithfulness: 応答がコンテキストの内容に忠実か (0.0〜1.0)
  * 1.0: コンテキストの記述のみに基づいている
  * 0.5: 一部コンテキスト外の情報が含まれる
  * 0.0: コンテキストと無関係または矛盾
- relevance: 応答がクエリに答えているか (0.0〜1.0)
  * 1.0: クエリに完全に答えている
  * 0.5: 部分的に答えている
  * 0.0: クエリと無関係

回答形式 (必ずこの形式で):
{"faithfulness": <0.0〜1.0の数値>, "relevance": <0.0〜1.0の数値>, "reason": "<50文字以内の理由>"}`;
}

async function getLLMResponse(prompt: string): Promise<string> {
  const message = await anthropic.messages.create({
    model: "claude-haiku-4-5",
    max_tokens: 8192,
    messages: [{ role: "user", content: prompt }],
  });
  const block = message.content[0];
  return block.type === "text" ? block.text : "";
}

interface JudgeScores {
  faithfulness: number;
  relevance: number;
  reason: string;
}

async function judgeResponse(
  query: string,
  docs: DocEntry[],
  response: string
): Promise<JudgeScores> {
  const context = docs.map((d, i) => `[${i + 1}] ${d.text}`).join("\n");
  const judgePrompt = buildJudgePrompt(query, context, response);
  const judgeText = await getLLMResponse(judgePrompt);

  try {
    const jsonMatch = judgeText.match(/\{[^}]+\}/s);
    if (!jsonMatch) throw new Error("no JSON found");
    const parsed = JSON.parse(jsonMatch[0]) as JudgeScores;
    return {
      faithfulness: Math.max(0, Math.min(1, Number(parsed.faithfulness) || 0)),
      relevance: Math.max(0, Math.min(1, Number(parsed.relevance) || 0)),
      reason: parsed.reason || "",
    };
  } catch {
    return { faithfulness: 0.5, relevance: 0.5, reason: "評価解析エラー" };
  }
}

router.post("/e34/evaluate", async (req, res) => {
  const pathError = validatePaths();
  if (pathError) {
    res.status(503).json({ error: pathError });
    return;
  }

  const { query } = req.body as { query?: string };
  if (!query || typeof query !== "string" || !query.trim()) {
    res.status(400).json({ error: "query is required" });
    return;
  }

  try {
    const rustOut = await runRustBinary(query.trim());

    const [plainResponse, fictionResponse] = await Promise.all([
      getLLMResponse(buildPrompt(query, rustOut.plain_context, "通常RAG")),
      getLLMResponse(buildPrompt(query, rustOut.fiction_context, "虚構挿入RAG")),
    ]);

    const [plainScores, fictionScores] = await Promise.all([
      judgeResponse(query, rustOut.plain_context, plainResponse),
      judgeResponse(query, rustOut.fiction_context, fictionResponse),
    ]);

    res.json({
      query: rustOut.query,
      fiction_alpha: rustOut.fiction_alpha,
      plain: {
        context: rustOut.plain_context,
        total_score: rustOut.plain_total_score,
        response: plainResponse,
        faithfulness: plainScores.faithfulness,
        relevance: plainScores.relevance,
        judge_reason: plainScores.reason,
      },
      fiction: {
        context: rustOut.fiction_context,
        total_score: rustOut.fiction_total_score,
        response: fictionResponse,
        faithfulness: fictionScores.faithfulness,
        relevance: fictionScores.relevance,
        judge_reason: fictionScores.reason,
      },
    });
  } catch (err) {
    const msg = err instanceof Error ? err.message : String(err);
    res.status(500).json({ error: msg });
  }
});

export default router;
