import { useState } from "react";
import { Copy, Check } from "lucide-react";

interface Props {
  lines: string[];
  isAnimating?: boolean;
}

export function GeneratedOutput({ lines, isAnimating }: Props) {
  const [copied, setCopied] = useState(false);

  const handleCopy = async () => {
    await navigator.clipboard.writeText(lines.join("\n"));
    setCopied(true);
    setTimeout(() => setCopied(false), 2000);
  };

  return (
    <div className="rounded-xl border-2 border-primary/30 bg-card overflow-hidden" data-testid="generated-output">
      {/* Header */}
      <div className="flex items-center justify-between px-4 py-2.5 bg-primary/5 border-b border-primary/20">
        <div className="flex items-center gap-2">
          <div className={`w-2 h-2 rounded-full ${isAnimating ? "bg-green-500 bit-active" : "bg-green-400"}`} />
          <span className="text-xs font-semibold text-primary uppercase tracking-wider">生成テキスト</span>
          <span className="text-[10px] font-mono text-muted-foreground">bitRAG decode</span>
        </div>
        {lines.length > 0 && (
          <button
            onClick={handleCopy}
            className="flex items-center gap-1 text-[10px] text-muted-foreground hover:text-foreground transition-colors"
            data-testid="copy-output"
          >
            {copied ? <Check size={11} className="text-green-500" /> : <Copy size={11} />}
            {copied ? "コピー済み" : "コピー"}
          </button>
        )}
      </div>

      {/* Content */}
      <div className="p-4 space-y-3 min-h-[120px]">
        {lines.length === 0 ? (
          <div className="flex items-center justify-center h-20 text-muted-foreground text-sm">
            <span className="animate-pulse">コンセプトを入力して「生成」を押してください</span>
          </div>
        ) : (
          lines.map((line, i) => (
            <div
              key={i}
              className="flex gap-3 animate-in fade-in slide-in-from-left-2 duration-300"
              style={{ animationDelay: `${i * 80}ms` }}
              data-testid={`output-line-${i}`}
            >
              <span className="flex-shrink-0 mt-1 w-1.5 h-1.5 rounded-full bg-primary/50" />
              <p className="text-jp text-sm text-foreground leading-relaxed">{line}</p>
            </div>
          ))
        )}
      </div>

      {/* Footer metadata */}
      {lines.length > 0 && (
        <div className="px-4 py-2 bg-muted/30 border-t border-border flex items-center gap-4">
          <span className="text-[10px] font-mono text-muted-foreground">{lines.length} フラグメント</span>
          <span className="text-[10px] font-mono text-muted-foreground">ニューラルネットワーク不使用</span>
          <span className="text-[10px] font-mono text-muted-foreground">bit演算のみ</span>
        </div>
      )}
    </div>
  );
}
