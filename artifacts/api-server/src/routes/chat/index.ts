import { Router, type IRouter } from "express";
import { execFile } from "child_process";
import path from "path";
import fs from "fs";
import OpenAI from "openai";
import { db, chatSessions, chatMessages } from "@workspace/db";
import { eq, desc } from "drizzle-orm";

const router: IRouter = Router();

const WORKSPACE_ROOT = path.resolve(process.cwd(), "../..");
const PLANNER_BINARY = path.join(
  WORKSPACE_ROOT,
  "artifacts/bitrag/experiment-34/rust/target/release/bitrag-planner"
);

const DEFAULT_SYSTEM_PROMPT = `あなたはbitRAG（ビット演算意味空間）の研究をサポートするAIアシスタントです。

専門領域:
- Rustプログラミング、低レベルビット演算、メモリ効率化
- 意味ベクトル空間の実験設計と仮説検証
- IDF²加重 Greedy Set Cover アルゴリズム
- コンテキスト圧縮・情報検索の実験議論

応答スタイル:
- 技術的な仮説に対して具体的なコードや数値で応答する
- Rustのコードスニペットを積極的に提示する
- 実験結果の考察を深める質問を投げかける
- 日本語で応答する`;

const COMPRESS_QUERY =
  "rust bit operation semantic space experiment hypothesis bitRAG IDF greedy set cover compression";

function getCerebrasClient(): OpenAI {
  const apiKey = process.env.CEREBRAS_API_KEY;
  if (!apiKey) throw new Error("CEREBRAS_API_KEY is not set");
  return new OpenAI({
    apiKey,
    baseURL: "https://api.cerebras.ai/v1",
  });
}

interface FileInput { path: string; content: string; }
interface SelectedSentence {
  sentence: string; file_path: string; start_line: number;
  char_count: number; token_count: number;
}
interface PlannerOutput {
  selected: SelectedSentence[];
  input_chars: number; output_chars: number;
  actual_ratio: number; query_coverage: number;
}

function runPlannerBinary(query: string, files: FileInput[], ratio: number): Promise<PlannerOutput> {
  return new Promise((resolve, reject) => {
    const inputJson = JSON.stringify({ query, files, ratio });
    const child = execFile(
      PLANNER_BINARY, [],
      { timeout: 30000, maxBuffer: 10 * 1024 * 1024 },
      (err, stdout, stderr) => {
        if (err) { reject(new Error(`bitrag-planner: ${err.message}\n${stderr}`)); return; }
        try { resolve(JSON.parse(stdout.trim()) as PlannerOutput); }
        catch (e) { reject(new Error(`Parse error: ${e}\n${stdout.slice(0, 300)}`)); }
      }
    );
    child.stdin?.write(inputJson);
    child.stdin?.end();
  });
}

async function compressHistory(history: string): Promise<string | null> {
  if (!fs.existsSync(PLANNER_BINARY)) return null;
  if (history.trim().length < 200) return null;
  try {
    const result = await runPlannerBinary(
      COMPRESS_QUERY,
      [{ path: "chat-history.md", content: history }],
      0.10
    );
    return result.selected.map((s) => s.sentence).join("\n\n");
  } catch {
    return null;
  }
}

function formatHistoryForCompression(messages: { role: string; content: string }[]): string {
  return messages
    .map((m) => `[${m.role === "user" ? "User" : "Assistant"}]\n${m.content}`)
    .join("\n\n---\n\n");
}

/* ── GET /chat/models ───────────────────────────────────── */
const CEREBRAS_MODELS = [
  { id: "qwen-3-235b-a22b-instruct-2507", label: "Qwen 3 235B-A22B" },
  { id: "gpt-oss-120b", label: "GPT-OSS 120B" },
  { id: "llama3.1-8b", label: "Llama 3.1 8B" },
  { id: "zai-glm-4.7", label: "GLM 4.7" },
];
router.get("/models", async (_req, res) => {
  try {
    const client = getCerebrasClient();
    const list = await client.models.list() as { data?: { id: string }[] };
    const ids = new Set((list.data ?? []).map((m) => m.id));
    const models = CEREBRAS_MODELS.filter((m) => ids.has(m.id));
    res.json({ models: models.length > 0 ? models : CEREBRAS_MODELS });
  } catch {
    res.json({ models: CEREBRAS_MODELS });
  }
});

/* ── GET /chat/sessions ─────────────────────────────────── */
router.get("/sessions", async (_req, res) => {
  try {
    const sessions = await db
      .select({
        id: chatSessions.id,
        title: chatSessions.title,
        model: chatSessions.model,
        systemPrompt: chatSessions.systemPrompt,
        createdAt: chatSessions.createdAt,
        updatedAt: chatSessions.updatedAt,
      })
      .from(chatSessions)
      .orderBy(desc(chatSessions.updatedAt));
    res.json(sessions);
  } catch (err) {
    res.status(500).json({ error: String(err) });
  }
});

/* ── POST /chat/sessions ────────────────────────────────── */
router.post("/sessions", async (req, res) => {
  const { title, model, systemPrompt } = req.body as {
    title?: string; model?: string; systemPrompt?: string;
  };
  try {
    const [session] = await db.insert(chatSessions).values({
      title: title ?? "新しい会話",
      model: model ?? "qwen-3-235b-a22b-instruct-2507",
      systemPrompt: systemPrompt ?? DEFAULT_SYSTEM_PROMPT,
    }).returning();
    res.status(201).json(session);
  } catch (err) {
    res.status(500).json({ error: String(err) });
  }
});

/* ── GET /chat/sessions/:id ─────────────────────────────── */
router.get("/sessions/:id", async (req, res) => {
  const id = Number(req.params.id);
  if (isNaN(id)) { res.status(400).json({ error: "Invalid session id" }); return; }
  try {
    const [session] = await db.select().from(chatSessions).where(eq(chatSessions.id, id));
    if (!session) { res.status(404).json({ error: "Session not found" }); return; }
    const msgs = await db
      .select()
      .from(chatMessages)
      .where(eq(chatMessages.sessionId, id))
      .orderBy(chatMessages.createdAt);
    res.json({ ...session, messages: msgs });
  } catch (err) {
    res.status(500).json({ error: String(err) });
  }
});

/* ── PATCH /chat/sessions/:id ───────────────────────────── */
router.patch("/sessions/:id", async (req, res) => {
  const id = Number(req.params.id);
  if (isNaN(id)) { res.status(400).json({ error: "Invalid session id" }); return; }
  const { title, model, systemPrompt } = req.body as {
    title?: string; model?: string; systemPrompt?: string;
  };
  const updates: Record<string, unknown> = { updatedAt: new Date() };
  if (title !== undefined) updates.title = title;
  if (model !== undefined) updates.model = model;
  if (systemPrompt !== undefined) updates.systemPrompt = systemPrompt;
  try {
    const [session] = await db
      .update(chatSessions)
      .set(updates)
      .where(eq(chatSessions.id, id))
      .returning();
    if (!session) { res.status(404).json({ error: "Session not found" }); return; }
    res.json(session);
  } catch (err) {
    res.status(500).json({ error: String(err) });
  }
});

/* ── DELETE /chat/sessions/:id ──────────────────────────── */
router.delete("/sessions/:id", async (req, res) => {
  const id = Number(req.params.id);
  if (isNaN(id)) { res.status(400).json({ error: "Invalid session id" }); return; }
  try {
    await db.delete(chatSessions).where(eq(chatSessions.id, id));
    res.status(204).send();
  } catch (err) {
    res.status(500).json({ error: String(err) });
  }
});

/* ── POST /chat/sessions/:id/messages ───────────────────── */
router.post("/sessions/:id/messages", async (req, res) => {
  const id = Number(req.params.id);
  if (isNaN(id)) { res.status(400).json({ error: "Invalid session id" }); return; }

  const { content } = req.body as { content?: string };
  if (!content || typeof content !== "string" || !content.trim()) {
    res.status(400).json({ error: "content is required" });
    return;
  }

  try {
    /* 1. セッション取得 */
    const [session] = await db.select().from(chatSessions).where(eq(chatSessions.id, id));
    if (!session) { res.status(404).json({ error: "Session not found" }); return; }

    /* 2. 既存メッセージ取得 */
    const prevMsgs = await db
      .select()
      .from(chatMessages)
      .where(eq(chatMessages.sessionId, id))
      .orderBy(chatMessages.createdAt);

    /* 3. ユーザーメッセージを保存 */
    const [userMsg] = await db.insert(chatMessages).values({
      sessionId: id,
      role: "user",
      content: content.trim(),
    }).returning();

    /* 4. セッションタイトル自動更新（最初のメッセージのみ） */
    if (prevMsgs.length === 0) {
      const truncated = content.trim().slice(0, 40) + (content.trim().length > 40 ? "…" : "");
      await db.update(chatSessions)
        .set({ title: truncated, updatedAt: new Date() })
        .where(eq(chatSessions.id, id));
    }

    /* 5. bitRAG 10%圧縮 */
    let compressedContext: string | null = null;
    if (prevMsgs.length > 0) {
      const histText = formatHistoryForCompression(prevMsgs);
      compressedContext = await compressHistory(histText);
    }

    /* 6. Cerebrasへ送信するメッセージを構築 */
    const apiMessages: OpenAI.ChatCompletionMessageParam[] = [
      { role: "system", content: session.systemPrompt || DEFAULT_SYSTEM_PROMPT },
    ];

    if (compressedContext) {
      apiMessages.push({
        role: "system",
        content: `[Compressed conversation context (bitRAG 10%)]\n${compressedContext}`,
      });
    } else {
      for (const m of prevMsgs) {
        apiMessages.push({ role: m.role as "user" | "assistant", content: m.content });
      }
    }
    apiMessages.push({ role: "user", content: content.trim() });

    /* 7. Cerebras API呼び出し */
    const cerebras = getCerebrasClient();
    const completion = await cerebras.chat.completions.create({
      model: session.model,
      messages: apiMessages,
      max_tokens: 8192,
      temperature: 0.7,
    });

    const assistantContent = completion.choices[0]?.message?.content ?? "";

    /* 8. アシスタントメッセージを保存 */
    const [assistantMsg] = await db.insert(chatMessages).values({
      sessionId: id,
      role: "assistant",
      content: assistantContent,
      compressedContext,
    }).returning();

    /* 9. updatedAt更新 */
    await db.update(chatSessions)
      .set({ updatedAt: new Date() })
      .where(eq(chatSessions.id, id));

    res.json({
      userMessage: userMsg,
      assistantMessage: assistantMsg,
      compressedContext: compressedContext ? true : false,
      usage: completion.usage,
    });
  } catch (err) {
    const msg = err instanceof Error ? err.message : String(err);
    res.status(500).json({ error: msg });
  }
});

export default router;
