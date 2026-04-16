export interface CerebrasModel {
  id: string;
  label: string;
}

export const FALLBACK_MODELS: CerebrasModel[] = [
  { id: "qwen-3-235b-a22b-instruct-2507", label: "Qwen 3 235B-A22B" },
  { id: "gpt-oss-120b", label: "GPT-OSS 120B" },
  { id: "llama3.1-8b", label: "Llama 3.1 8B" },
  { id: "zai-glm-4.7", label: "GLM 4.7" },
];

/* ── API helpers (calls our own API server) ─────────────────── */
const API_BASE = "/api";

export interface SessionSummary {
  id: number;
  title: string;
  model: string;
  systemPrompt: string;
  createdAt: string;
  updatedAt: string;
}

export interface MessageRecord {
  id: number;
  sessionId: number;
  role: "user" | "assistant";
  content: string;
  compressedContext: string | null;
  createdAt: string;
}

export interface SessionDetail extends SessionSummary {
  messages: MessageRecord[];
}

export interface SendMessageResult {
  userMessage: MessageRecord;
  assistantMessage: MessageRecord;
  compressedContext: boolean;
  usage?: { prompt_tokens: number; completion_tokens: number; total_tokens: number };
}

async function apiFetch<T>(path: string, init?: RequestInit): Promise<T> {
  const res = await fetch(`${API_BASE}${path}`, {
    credentials: "include",
    headers: { "Content-Type": "application/json", ...init?.headers },
    ...init,
  });
  if (!res.ok) {
    const errText = await res.text();
    let msg = `API ${res.status}`;
    try { msg = JSON.parse(errText).error ?? msg; } catch { msg = errText || msg; }
    throw new Error(msg);
  }
  if (res.status === 204) return undefined as T;
  return res.json();
}

export const chatApi = {
  fetchModels: async (): Promise<CerebrasModel[]> => {
    try {
      const data = await apiFetch<{ models: CerebrasModel[] }>("/chat/models");
      return data.models.length > 0 ? data.models : FALLBACK_MODELS;
    } catch {
      return FALLBACK_MODELS;
    }
  },

  listSessions: () => apiFetch<SessionSummary[]>("/chat/sessions"),

  createSession: (data: { title?: string; model?: string; systemPrompt?: string }) =>
    apiFetch<SessionSummary>("/chat/sessions", {
      method: "POST",
      body: JSON.stringify(data),
    }),

  getSession: (id: number) => apiFetch<SessionDetail>(`/chat/sessions/${id}`),

  updateSession: (id: number, data: { title?: string; model?: string; systemPrompt?: string }) =>
    apiFetch<SessionSummary>(`/chat/sessions/${id}`, {
      method: "PATCH",
      body: JSON.stringify(data),
    }),

  deleteSession: (id: number) =>
    apiFetch<void>(`/chat/sessions/${id}`, { method: "DELETE" }),

  sendMessage: (id: number, content: string) =>
    apiFetch<SendMessageResult>(`/chat/sessions/${id}/messages`, {
      method: "POST",
      body: JSON.stringify({ content }),
    }),
};
