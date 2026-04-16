import { useState, useRef, useEffect } from "react";
import { Send, Square } from "lucide-react";

interface Props {
  onSend: (text: string) => void;
  onStop: () => void;
  loading: boolean;
  disabled?: boolean;
}

export function InputBar({ onSend, onStop, loading, disabled }: Props) {
  const [text, setText] = useState("");
  const textareaRef = useRef<HTMLTextAreaElement>(null);

  useEffect(() => {
    if (textareaRef.current) {
      textareaRef.current.style.height = "auto";
      textareaRef.current.style.height = `${Math.min(textareaRef.current.scrollHeight, 180)}px`;
    }
  }, [text]);

  function handleSubmit(e?: React.FormEvent) {
    e?.preventDefault();
    const trimmed = text.trim();
    if (!trimmed || loading || disabled) return;
    onSend(trimmed);
    setText("");
  }

  function handleKeyDown(e: React.KeyboardEvent<HTMLTextAreaElement>) {
    if (e.key === "Enter" && !e.shiftKey) {
      e.preventDefault();
      handleSubmit();
    }
  }

  return (
    <div className="px-4 py-4 bg-[#0d0d0d]">
      <form
        onSubmit={handleSubmit}
        className="flex items-end gap-2 bg-[#1a1a1a] border border-[#2a2a2a] rounded-2xl px-4 py-3 focus-within:border-[#3a3a3a] transition-colors"
      >
        <textarea
          ref={textareaRef}
          value={text}
          onChange={(e) => setText(e.target.value)}
          onKeyDown={handleKeyDown}
          placeholder="メッセージを入力… (Shift+Enter で改行)"
          rows={1}
          disabled={disabled}
          className="flex-1 bg-transparent text-[#ececec] text-sm placeholder-[#555] resize-none focus:outline-none leading-relaxed max-h-44 disabled:opacity-50"
        />
        {loading ? (
          <button
            type="button"
            onClick={onStop}
            className="shrink-0 w-8 h-8 rounded-lg bg-[#2a2a2a] hover:bg-[#333] text-[#ececec] flex items-center justify-center transition-colors mb-0.5"
          >
            <Square size={14} />
          </button>
        ) : (
          <button
            type="submit"
            disabled={!text.trim() || disabled}
            className="shrink-0 w-8 h-8 rounded-lg bg-white text-black flex items-center justify-center hover:bg-[#e0e0e0] disabled:opacity-30 disabled:cursor-not-allowed transition-colors mb-0.5"
          >
            <Send size={14} />
          </button>
        )}
      </form>
      <p className="text-center text-[#333] text-[10px] mt-2">
        Enter で送信 · Shift+Enter で改行
      </p>
    </div>
  );
}
