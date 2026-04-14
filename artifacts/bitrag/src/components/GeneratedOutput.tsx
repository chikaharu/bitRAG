import { useState } from "react";
import { Copy, Check, AlignLeft, List } from "lucide-react";
import type { ConnectorToken } from "@/lib/corpus";

interface Props {
  lines: string[];
  tokens: ConnectorToken[];
  isAnimating?: boolean;
}

export function GeneratedOutput({ lines, tokens, isAnimating }: Props) {
  const [copied, setCopied]   = useState(false);
  const [mode, setMode]       = useState<"fragment" | "prose">("fragment");

  const prosePlain = tokens.map(t => t.value).join("");

  const handleCopy = async () => {
    const text = mode === "fragment" ? lines.join("\n") : prosePlain;
    await navigator.clipboard.writeText(text);
    setCopied(true);
    setTimeout(() => setCopied(false), 2000);
  };

  const isEmpty = lines.length === 0;

  return (
    <div className="rounded-xl border-2 border-primary/30 bg-card overflow-hidden" data-testid="generated-output">

      {/* Header */}
      <div className="flex items-center justify-between px-4 py-2.5 bg-primary/5 border-b border-primary/20">
        <div className="flex items-center gap-2">
          <div className={`w-2 h-2 rounded-full ${isAnimating ? "bg-green-500 bit-active" : "bg-green-400"}`} />
          <span className="text-xs font-semibold text-primary uppercase tracking-wider">生成テキスト</span>
          <span className="text-[10px] font-mono text-muted-foreground">bitRAG decode</span>
        </div>

        <div className="flex items-center gap-2">
          {/* モード切替 */}
          {!isEmpty && (
            <div className="flex items-center rounded-md border border-border overflow-hidden text-[10px] font-mono">
              <button
                onClick={() => setMode("fragment")}
                className={`flex items-center gap-1 px-2 py-1 transition-colors ${
                  mode === "fragment"
                    ? "bg-primary text-primary-foreground"
                    : "text-muted-foreground hover:text-foreground"
                }`}
                data-testid="mode-fragment"
                title="フラグメント表示"
              >
                <List size={10} />
                断片
              </button>
              <button
                onClick={() => setMode("prose")}
                className={`flex items-center gap-1 px-2 py-1 transition-colors ${
                  mode === "prose"
                    ? "bg-primary text-primary-foreground"
                    : "text-muted-foreground hover:text-foreground"
                }`}
                data-testid="mode-prose"
                title="接続文として表示"
              >
                <AlignLeft size={10} />
                散文
              </button>
            </div>
          )}

          {!isEmpty && (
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
      </div>

      {/* Content */}
      <div className="p-4 min-h-[120px]">
        {isEmpty ? (
          <div className="flex items-center justify-center h-20 text-muted-foreground text-sm">
            <span className="animate-pulse">コンセプトを入力して「生成」を押してください</span>
          </div>

        ) : mode === "fragment" ? (
          /* ── フラグメント表示 ── */
          <div className="space-y-3">
            {lines.map((line, i) => (
              <div
                key={i}
                className="flex gap-3 animate-in fade-in slide-in-from-left-2 duration-300"
                style={{ animationDelay: `${i * 80}ms` }}
                data-testid={`output-line-${i}`}
              >
                <span className="flex-shrink-0 mt-1.5 w-1.5 h-1.5 rounded-full bg-primary/50" />
                <p className="text-jp text-sm text-foreground leading-relaxed">{line}</p>
              </div>
            ))}
          </div>

        ) : (
          /* ── 散文モード：接続詞をハイライト ── */
          <div
            className="animate-in fade-in duration-400"
            data-testid="prose-output"
          >
            {/* 接続詞凡例 */}
            <div className="mb-3 flex flex-wrap gap-1.5">
              {Array.from(new Set(
                tokens.filter(t => t.type === "connector").map(t => t.value)
              )).map(c => (
                <span
                  key={c}
                  className="text-[10px] font-mono px-1.5 py-0.5 rounded bg-amber-100 dark:bg-amber-900/40 text-amber-700 dark:text-amber-300 border border-amber-200 dark:border-amber-700"
                >
                  {c}
                </span>
              ))}
              {tokens.some(t => t.type === "connector") && (
                <span className="text-[10px] text-muted-foreground self-center">← bit演算ルールによる接続詞</span>
              )}
            </div>

            {/* 本文 */}
            <p className="text-jp text-sm text-foreground leading-[2] tracking-wide">
              {tokens.map((tok, i) =>
                tok.type === "connector" ? (
                  <span
                    key={i}
                    className="font-semibold text-amber-600 dark:text-amber-400 font-mono text-[11px]"
                  >
                    {tok.value}
                  </span>
                ) : (
                  <span key={i}>{tok.value}</span>
                )
              )}
            </p>
          </div>
        )}
      </div>

      {/* Footer */}
      {!isEmpty && (
        <div className="px-4 py-2 bg-muted/30 border-t border-border flex items-center gap-4">
          <span className="text-[10px] font-mono text-muted-foreground">{lines.length} フラグメント</span>
          {mode === "prose" && (
            <span className="text-[10px] font-mono text-amber-600 dark:text-amber-400">
              感情極性ルール接続
            </span>
          )}
          <span className="text-[10px] font-mono text-muted-foreground">ニューラルネットワーク不使用</span>
          <span className="text-[10px] font-mono text-muted-foreground">bit演算のみ</span>
        </div>
      )}
    </div>
  );
}
