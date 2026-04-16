import type { MessageRecord } from "@/lib/cerebras";
import { User, Bot } from "lucide-react";

interface Props {
  message: MessageRecord;
}

function formatContent(content: string) {
  const codeBlockRegex = /```(\w+)?\n?([\s\S]*?)```/g;
  const parts: React.ReactNode[] = [];
  let lastIdx = 0;
  let match: RegExpExecArray | null;
  let key = 0;

  while ((match = codeBlockRegex.exec(content)) !== null) {
    if (match.index > lastIdx) {
      parts.push(<span key={key++} className="whitespace-pre-wrap">{content.slice(lastIdx, match.index)}</span>);
    }
    const lang = match[1] ?? "";
    const code = match[2].trim();
    parts.push(
      <div key={key++} className="my-2 rounded-lg overflow-hidden border border-[#2a2a2a]">
        {lang && (
          <div className="bg-[#1a1a1a] px-3 py-1 text-xs text-[#8e8ea0] border-b border-[#2a2a2a]">{lang}</div>
        )}
        <pre className="bg-[#111] px-4 py-3 text-xs text-[#e0e0e0] overflow-x-auto leading-relaxed">
          <code>{code}</code>
        </pre>
      </div>
    );
    lastIdx = match.index + match[0].length;
  }

  if (lastIdx < content.length) {
    parts.push(<span key={key++} className="whitespace-pre-wrap">{content.slice(lastIdx)}</span>);
  }
  return parts.length > 0 ? parts : <span className="whitespace-pre-wrap">{content}</span>;
}

export function MessageBubble({ message }: Props) {
  const isUser = message.role === "user";

  if (isUser) {
    return (
      <div className="flex justify-end mb-4">
        <div className="max-w-[75%] flex items-end gap-2">
          <div className="bg-[#1e1e1e] text-[#ececec] rounded-2xl rounded-tr-sm px-4 py-3 text-sm leading-relaxed">
            <span className="whitespace-pre-wrap">{message.content}</span>
          </div>
          <div className="shrink-0 w-7 h-7 rounded-full bg-[#2a2a2a] flex items-center justify-center mb-0.5">
            <User size={14} className="text-[#8e8ea0]" />
          </div>
        </div>
      </div>
    );
  }

  return (
    <div className="flex justify-start mb-4">
      <div className="max-w-[85%] flex items-start gap-2">
        <div className="shrink-0 w-7 h-7 rounded-full bg-[#19c37d]/20 flex items-center justify-center mt-0.5">
          <Bot size={14} className="text-[#19c37d]" />
        </div>
        <div className="text-[#ececec] text-sm leading-relaxed pt-0.5">
          {formatContent(message.content)}
        </div>
      </div>
    </div>
  );
}

export function TypingIndicator() {
  return (
    <div className="flex justify-start mb-4">
      <div className="flex items-start gap-2">
        <div className="shrink-0 w-7 h-7 rounded-full bg-[#19c37d]/20 flex items-center justify-center mt-0.5">
          <Bot size={14} className="text-[#19c37d]" />
        </div>
        <div className="flex items-center gap-1 pt-2 px-1">
          <span className="w-1.5 h-1.5 bg-[#8e8ea0] rounded-full animate-bounce" style={{ animationDelay: "0ms" }} />
          <span className="w-1.5 h-1.5 bg-[#8e8ea0] rounded-full animate-bounce" style={{ animationDelay: "150ms" }} />
          <span className="w-1.5 h-1.5 bg-[#8e8ea0] rounded-full animate-bounce" style={{ animationDelay: "300ms" }} />
        </div>
      </div>
    </div>
  );
}
