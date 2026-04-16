import { useState } from "react";
import { X } from "lucide-react";

interface Props {
  systemPrompt: string;
  onSave: (prompt: string) => void;
  onClose: () => void;
}

export function SystemPromptModal({ systemPrompt, onSave, onClose }: Props) {
  const [value, setValue] = useState(systemPrompt);

  function handleSave() {
    onSave(value);
    onClose();
  }

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/70" onClick={onClose}>
      <div
        className="bg-[#111] border border-[#2a2a2a] rounded-2xl w-full max-w-lg mx-4 p-5 shadow-2xl"
        onClick={(e) => e.stopPropagation()}
      >
        <div className="flex items-center justify-between mb-4">
          <h2 className="text-white text-sm font-semibold">システムプロンプト</h2>
          <button onClick={onClose} className="text-[#555] hover:text-white transition-colors">
            <X size={18} />
          </button>
        </div>
        <textarea
          value={value}
          onChange={(e) => setValue(e.target.value)}
          rows={12}
          className="w-full bg-[#1a1a1a] border border-[#2a2a2a] rounded-xl px-4 py-3 text-[#ececec] text-xs leading-relaxed focus:outline-none focus:border-[#444] resize-none font-mono"
        />
        <div className="flex gap-2 mt-4">
          <button
            onClick={onClose}
            className="flex-1 px-4 py-2.5 rounded-xl text-sm text-[#8e8ea0] bg-[#1a1a1a] hover:bg-[#222] border border-[#2a2a2a] transition-colors"
          >
            キャンセル
          </button>
          <button
            onClick={handleSave}
            className="flex-1 px-4 py-2.5 rounded-xl text-sm text-black bg-white hover:bg-[#e0e0e0] font-semibold transition-colors"
          >
            保存
          </button>
        </div>
      </div>
    </div>
  );
}
