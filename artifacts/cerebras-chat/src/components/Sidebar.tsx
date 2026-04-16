import { useState } from "react";
import type { SessionSummary } from "@/lib/cerebras";
import { PenSquare, Trash2, MessageSquare, X, Menu, LogOut } from "lucide-react";

interface Props {
  sessions: SessionSummary[];
  activeSessionId: number | null;
  onSelect: (id: number) => void;
  onNew: () => void;
  onDelete: (id: number) => void;
  onLogout?: () => void;
}

export function Sidebar({ sessions, activeSessionId, onSelect, onNew, onDelete, onLogout }: Props) {
  const [open, setOpen] = useState(true);
  const [deleteConfirm, setDeleteConfirm] = useState<number | null>(null);

  const sorted = [...sessions].sort(
    (a, b) => new Date(b.updatedAt).getTime() - new Date(a.updatedAt).getTime()
  );

  function handleDelete(id: number, e: React.MouseEvent) {
    e.stopPropagation();
    if (deleteConfirm === id) {
      onDelete(id);
      setDeleteConfirm(null);
    } else {
      setDeleteConfirm(id);
      setTimeout(() => setDeleteConfirm(null), 3000);
    }
  }

  return (
    <>
      <button
        onClick={() => setOpen(!open)}
        className="md:hidden fixed top-3 left-3 z-50 p-2 rounded-lg bg-[#1a1a1a] text-[#ececec]"
      >
        {open ? <X size={18} /> : <Menu size={18} />}
      </button>

      <aside
        className={`${open ? "translate-x-0" : "-translate-x-full"}
          fixed md:relative md:translate-x-0 z-40 flex flex-col h-full w-64
          bg-[#0f0f0f] border-r border-[#1e1e1e] transition-transform duration-200 shrink-0`}
      >
        <div className="flex items-center justify-between px-4 py-4 border-b border-[#1e1e1e]">
          <span className="text-sm font-semibold text-[#ececec]">Cerebras Chat</span>
          <button
            onClick={onNew}
            className="p-1.5 rounded-lg text-[#8e8ea0] hover:text-white hover:bg-[#1e1e1e] transition-colors"
            title="新しいセッション"
          >
            <PenSquare size={16} />
          </button>
        </div>

        <div className="flex-1 overflow-y-auto py-2 space-y-0.5 px-2">
          {sorted.length === 0 && (
            <div className="text-center text-[#555] text-xs py-8">
              セッションがありません
            </div>
          )}
          {sorted.map((session) => (
            <div
              key={session.id}
              onClick={() => { onSelect(session.id); if (window.innerWidth < 768) setOpen(false); }}
              className={`group flex items-center gap-2 px-3 py-2.5 rounded-lg cursor-pointer transition-colors ${
                session.id === activeSessionId
                  ? "bg-[#1e1e1e] text-white"
                  : "text-[#8e8ea0] hover:bg-[#151515] hover:text-[#ececec]"
              }`}
            >
              <MessageSquare size={14} className="shrink-0 opacity-60" />
              <span className="flex-1 text-xs truncate">{session.title}</span>
              <button
                onClick={(e) => handleDelete(session.id, e)}
                className={`shrink-0 p-0.5 rounded transition-colors ${
                  deleteConfirm === session.id
                    ? "text-red-400"
                    : "opacity-0 group-hover:opacity-100 text-[#555] hover:text-red-400"
                }`}
                title={deleteConfirm === session.id ? "もう一度クリックで削除" : "削除"}
              >
                <Trash2 size={13} />
              </button>
            </div>
          ))}
        </div>

        <div className="px-4 py-3 border-t border-[#1e1e1e] flex items-center justify-between">
          <p className="text-[#444] text-xs">{sessions.length} セッション</p>
          {onLogout && (
            <button
              onClick={onLogout}
              className="p-1.5 rounded-lg text-[#555] hover:text-red-400 hover:bg-[#1e1e1e] transition-colors"
              title="ログアウト"
            >
              <LogOut size={14} />
            </button>
          )}
        </div>
      </aside>
    </>
  );
}
