import { useState, useEffect, useRef, useCallback } from "react";
import { Sidebar } from "@/components/Sidebar";
import { ChatHeader } from "@/components/ChatHeader";
import { MessageBubble, TypingIndicator } from "@/components/MessageBubble";
import { InputBar } from "@/components/InputBar";
import { SystemPromptModal } from "@/components/SystemPromptModal";
import { loadActiveSessionId, saveActiveSessionId } from "@/lib/storage";
import {
  chatApi,
  FALLBACK_MODELS,
  type CerebrasModel,
  type SessionSummary,
  type MessageRecord,
} from "@/lib/cerebras";

interface Props {
  onLogout?: () => void;
}

export function ChatPage({ onLogout }: Props = {}) {
  const [models, setModels] = useState<CerebrasModel[]>(FALLBACK_MODELS);
  const [modelsLoading, setModelsLoading] = useState(true);
  const [sessions, setSessions] = useState<SessionSummary[]>([]);
  const [activeId, setActiveId] = useState<number | null>(() => loadActiveSessionId());
  const [messages, setMessages] = useState<MessageRecord[]>([]);
  const [activeSession, setActiveSession] = useState<SessionSummary | null>(null);
  const [loading, setLoading] = useState(false);
  const [fetchingSession, setFetchingSession] = useState(false);
  const [showSystemPrompt, setShowSystemPrompt] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const bottomRef = useRef<HTMLDivElement>(null);

  /* モデル一覧を動的取得 */
  useEffect(() => {
    setModelsLoading(true);
    chatApi.fetchModels()
      .then(setModels)
      .finally(() => setModelsLoading(false));
  }, []);

  /* セッション一覧をロード */
  useEffect(() => {
    chatApi.listSessions().then(setSessions).catch(() => setSessions([]));
  }, []);

  /* アクティブセッションのメッセージをロード */
  useEffect(() => {
    if (activeId === null) { setMessages([]); setActiveSession(null); return; }
    setFetchingSession(true);
    setError(null);
    chatApi.getSession(activeId)
      .then((detail) => {
        setActiveSession(detail);
        setMessages(detail.messages);
      })
      .catch((e) => setError(String(e)))
      .finally(() => setFetchingSession(false));
  }, [activeId]);

  useEffect(() => {
    saveActiveSessionId(activeId);
  }, [activeId]);

  useEffect(() => {
    bottomRef.current?.scrollIntoView({ behavior: "smooth" });
  }, [messages, loading]);

  /* 新セッション作成: 現在のモデルか、取得済みリストの先頭モデルを使用 */
  async function handleNewSession() {
    const defaultModel = activeSession?.model ?? models[0]?.id ?? FALLBACK_MODELS[0].id;
    try {
      const session = await chatApi.createSession({ model: defaultModel });
      setSessions((prev) => [session, ...prev]);
      setActiveId(session.id);
    } catch (e) { setError(String(e)); }
  }

  async function handleDeleteSession(id: number) {
    try {
      await chatApi.deleteSession(id);
      setSessions((prev) => prev.filter((s) => s.id !== id));
      if (activeId === id) {
        const remaining = sessions.filter((s) => s.id !== id);
        setActiveId(remaining.length > 0 ? remaining[0].id : null);
      }
    } catch (e) { setError(String(e)); }
  }

  async function handleModelChange(model: string) {
    if (!activeId || !activeSession) return;
    try {
      const updated = await chatApi.updateSession(activeId, { model });
      setActiveSession(updated);
      setSessions((prev) => prev.map((s) => s.id === activeId ? updated : s));
    } catch (e) { setError(String(e)); }
  }

  async function handleSystemPromptSave(systemPrompt: string) {
    if (!activeId || !activeSession) return;
    try {
      const updated = await chatApi.updateSession(activeId, { systemPrompt });
      setActiveSession(updated);
      setSessions((prev) => prev.map((s) => s.id === activeId ? updated : s));
    } catch (e) { setError(String(e)); }
  }

  const handleSend = useCallback(async (content: string) => {
    if (!activeId) {
      await handleNewSession();
      return;
    }
    setError(null);
    setLoading(true);

    /* 楽観的UI: ユーザーメッセージを即表示 */
    const tempUserMsg: MessageRecord = {
      id: -Date.now(), sessionId: activeId,
      role: "user", content, compressedContext: null,
      createdAt: new Date().toISOString(),
    };
    setMessages((prev) => [...prev, tempUserMsg]);

    try {
      const result = await chatApi.sendMessage(activeId, content);

      /* 仮メッセージを本物に差し替え */
      setMessages((prev) => [
        ...prev.filter((m) => m.id !== tempUserMsg.id),
        result.userMessage,
        result.assistantMessage,
      ]);

      /* セッション一覧を再取得してタイトル反映 */
      chatApi.listSessions().then(setSessions).catch(() => {});
    } catch (e) {
      setMessages((prev) => prev.filter((m) => m.id !== tempUserMsg.id));
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setLoading(false);
    }
  }, [activeId, activeSession]);

  return (
    <div className="flex h-screen bg-[#0d0d0d] text-white overflow-hidden">
      <Sidebar
        sessions={sessions}
        activeSessionId={activeId}
        onSelect={(id) => { setActiveId(id); setError(null); }}
        onNew={handleNewSession}
        onDelete={handleDeleteSession}
        onLogout={onLogout}
      />

      <div className="flex-1 flex flex-col min-w-0">
        {activeSession ? (
          <>
            <ChatHeader
              model={activeSession.model}
              models={models}
              modelsLoading={modelsLoading}
              onModelChange={handleModelChange}
              onEditSystemPrompt={() => setShowSystemPrompt(true)}
            />

            <div className="flex-1 overflow-y-auto px-4 py-6">
              {fetchingSession ? (
                <div className="flex items-center justify-center h-full">
                  <div className="text-[#555] text-sm">読み込み中…</div>
                </div>
              ) : messages.length === 0 ? (
                <div className="flex flex-col items-center justify-center h-full text-center">
                  <div className="text-3xl font-bold text-white mb-3">何でも聞いてください</div>
                  <div className="text-[#555] text-sm max-w-sm">
                    Rust・ビット演算・bitRAG実験について<br />AIと議論できます
                  </div>
                </div>
              ) : null}
              <div className="max-w-3xl mx-auto">
                {messages.map((msg) => (
                  <MessageBubble key={msg.id} message={msg} />
                ))}
                {loading && <TypingIndicator />}
                {error && (
                  <div className="mb-4 px-4 py-3 bg-red-900/30 border border-red-800/50 rounded-xl text-red-300 text-sm">
                    エラー: {error}
                  </div>
                )}
                <div ref={bottomRef} />
              </div>
            </div>

            <div className="max-w-3xl mx-auto w-full">
              <InputBar onSend={handleSend} onStop={() => {}} loading={loading} />
            </div>
          </>
        ) : (
          <div className="flex-1 flex flex-col items-center justify-center text-center px-6">
            <div className="text-3xl font-bold text-white mb-3">Cerebras Chat</div>
            <div className="text-[#555] text-sm mb-6">
              bitRAG実験の議論・仮説検討をAIと進めましょう
            </div>
            <button
              onClick={handleNewSession}
              className="px-6 py-2.5 bg-white text-black text-sm font-semibold rounded-xl hover:bg-[#e0e0e0] transition-colors"
            >
              新しいセッションを作成
            </button>
          </div>
        )}
      </div>

      {showSystemPrompt && activeSession && (
        <SystemPromptModal
          systemPrompt={activeSession.systemPrompt}
          onSave={handleSystemPromptSave}
          onClose={() => setShowSystemPrompt(false)}
        />
      )}
    </div>
  );
}
