import { useState, useRef, useEffect } from "react";
import { Settings2, ChevronDown, Loader2 } from "lucide-react";
import type { CerebrasModel } from "@/lib/cerebras";

interface Props {
  model: string;
  models: CerebrasModel[];
  modelsLoading?: boolean;
  onModelChange: (model: string) => void;
  onEditSystemPrompt: () => void;
}

export function ChatHeader({ model, models, modelsLoading, onModelChange, onEditSystemPrompt }: Props) {
  const [open, setOpen] = useState(false);
  const ref = useRef<HTMLDivElement>(null);

  useEffect(() => {
    function handleClick(e: MouseEvent) {
      if (ref.current && !ref.current.contains(e.target as Node)) setOpen(false);
    }
    document.addEventListener("mousedown", handleClick);
    return () => document.removeEventListener("mousedown", handleClick);
  }, []);

  const current = models.find((m) => m.id === model) ?? { label: model };

  return (
    <div className="flex items-center justify-between px-4 py-3 border-b border-[#1e1e1e] bg-[#0d0d0d]">
      <div className="relative" ref={ref}>
        <button
          onClick={() => !modelsLoading && setOpen(!open)}
          disabled={modelsLoading}
          className="flex items-center gap-1.5 px-3 py-1.5 rounded-lg bg-[#1a1a1a] hover:bg-[#222] border border-[#2a2a2a] text-[#ececec] text-xs font-medium transition-colors disabled:opacity-60 disabled:cursor-not-allowed"
        >
          {modelsLoading ? (
            <>
              <Loader2 size={12} className="animate-spin" />
              <span>モデル読み込み中…</span>
            </>
          ) : (
            <>
              <span>{current.label}</span>
              <ChevronDown size={13} className={`transition-transform ${open ? "rotate-180" : ""}`} />
            </>
          )}
        </button>

        {open && models.length > 0 && (
          <div className="absolute top-full left-0 mt-1 w-64 bg-[#1a1a1a] border border-[#2a2a2a] rounded-xl shadow-2xl z-30 overflow-hidden py-1">
            {models.map((m) => (
              <button
                key={m.id}
                onClick={() => { onModelChange(m.id); setOpen(false); }}
                className={`w-full text-left px-4 py-2.5 text-xs transition-colors ${
                  m.id === model
                    ? "text-white bg-[#252525]"
                    : "text-[#8e8ea0] hover:bg-[#222] hover:text-[#ececec]"
                }`}
              >
                <span>{m.label}</span>
                <span className="block text-[10px] text-[#555] mt-0.5 font-mono">{m.id}</span>
                {m.id === model && <span className="float-right text-[#19c37d] mt-[-14px]">✓</span>}
              </button>
            ))}
          </div>
        )}
      </div>

      <button
        onClick={onEditSystemPrompt}
        className="flex items-center gap-1.5 px-3 py-1.5 rounded-lg text-[#8e8ea0] hover:text-white hover:bg-[#1a1a1a] text-xs transition-colors"
        title="システムプロンプトを編集"
      >
        <Settings2 size={14} />
        <span className="hidden sm:inline">システム</span>
      </button>
    </div>
  );
}
