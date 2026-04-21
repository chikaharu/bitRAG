import { useMemo } from "react";
import type { RoutingOpResult } from "@/lib/corpus";
import { retrieveByAllRoutingOps } from "@/lib/corpus";

interface Props {
  queryGrams: Set<string>;
  show: boolean;
}

const OP_COLORS: Record<string, { bg: string; badge: string; text: string }> = {
  AND:     { bg: "bg-emerald-50 dark:bg-emerald-950/20 border-emerald-300 dark:border-emerald-700", badge: "bg-emerald-500 text-white", text: "text-emerald-700 dark:text-emerald-300" },
  NAND:    { bg: "bg-emerald-50 dark:bg-emerald-950/20 border-emerald-300 dark:border-emerald-700", badge: "bg-emerald-500 text-white", text: "text-emerald-700 dark:text-emerald-300" },
  NOT_Q:   { bg: "bg-emerald-50 dark:bg-emerald-950/20 border-emerald-300 dark:border-emerald-700", badge: "bg-emerald-500 text-white", text: "text-emerald-700 dark:text-emerald-300" },
  OR:      { bg: "bg-blue-50 dark:bg-blue-950/20 border-blue-300 dark:border-blue-700",           badge: "bg-blue-400 text-white",    text: "text-blue-700 dark:text-blue-300" },
  XOR:     { bg: "bg-orange-50 dark:bg-orange-950/20 border-orange-300 dark:border-orange-700",   badge: "bg-orange-400 text-white",  text: "text-orange-700 dark:text-orange-300" },
  XNOR:    { bg: "bg-orange-50 dark:bg-orange-950/20 border-orange-300 dark:border-orange-700",   badge: "bg-orange-400 text-white",  text: "text-orange-700 dark:text-orange-300" },
  NOR:     { bg: "bg-slate-50 dark:bg-slate-800/30 border-slate-300 dark:border-slate-600",       badge: "bg-slate-400 text-white",   text: "text-slate-600 dark:text-slate-400" },
  NOT_AND: { bg: "bg-rose-50 dark:bg-rose-950/20 border-rose-300 dark:border-rose-700",           badge: "bg-rose-400 text-white",    text: "text-rose-700 dark:text-rose-300" },
};

const OP_PERF: Record<string, string> = {
  AND:     "100%相当",
  NAND:    "100%相当",
  NOT_Q:   "100%相当",
  OR:      "12.5%",
  XOR:     "12.5%",
  XNOR:    "12.5%",
  NOR:     "12.5%",
  NOT_AND: "≤12.5%",
};

function ResultCard({ result }: { result: RoutingOpResult }) {
  const colors = OP_COLORS[result.op] ?? OP_COLORS.NOR;
  const perf = OP_PERF[result.op] ?? "";
  const excerpt = result.top?.fragment.text.slice(0, 48) ?? "—";

  return (
    <div
      className={`rounded-lg border p-2.5 space-y-1.5 ${colors.bg}`}
      data-testid={`routing-op-${result.op}`}
    >
      <div className="flex items-center justify-between gap-1">
        <div className="flex items-center gap-1.5">
          <span className={`text-[10px] font-bold px-1.5 py-0.5 rounded ${colors.badge}`}>
            {result.op}
          </span>
          <span className={`font-mono text-[9px] ${colors.text}`}>{result.formula}</span>
        </div>
        <span className={`text-[9px] font-mono font-semibold ${colors.text}`}>{perf}</span>
      </div>
      <p className="text-[10px] text-muted-foreground leading-tight line-clamp-2 font-jp">
        {excerpt}{excerpt.length < (result.top?.fragment.text.length ?? 0) ? "…" : ""}
      </p>
      {result.top?.matchedTags && result.top.matchedTags.length > 0 && (
        <div className="flex flex-wrap gap-0.5">
          {result.top.matchedTags.map(t => (
            <span key={t} className={`text-[9px] font-mono px-1 py-0.5 rounded-sm bg-white/60 dark:bg-black/20 ${colors.text}`}>
              {t}
            </span>
          ))}
        </div>
      )}
    </div>
  );
}

export function RoutingOpsPanel({ queryGrams, show }: Props) {
  const results = useMemo(() => {
    if (!show || queryGrams.size === 0) return [];
    return retrieveByAllRoutingOps(queryGrams, 3);
  }, [queryGrams, show]);

  if (!show) return null;

  return (
    <div className="space-y-3" data-testid="routing-ops-panel">
      <div className="flex items-center justify-between">
        <p className="text-xs font-semibold text-muted-foreground uppercase tracking-wider">
          ルーティング演算子比較
        </p>
        <span className="text-[10px] text-muted-foreground font-mono">E161 実験知見</span>
      </div>

      <div className="rounded-lg border border-border bg-muted/20 px-3 py-2 text-[10px] text-muted-foreground leading-relaxed">
        E161 実験結果: <span className="font-semibold text-emerald-600 dark:text-emerald-400">AND/NAND/NOT_Q</span> が 100% 相当、
        <span className="font-semibold text-orange-500">XOR/XNOR/NOR</span> がランダム (12.5%)、
        <span className="font-semibold text-rose-500">NOT_AND</span> が逆方向で最低。
      </div>

      {queryGrams.size === 0 ? (
        <p className="text-xs text-muted-foreground text-center py-2">コンセプトを入力してください</p>
      ) : (
        <div className="grid grid-cols-1 sm:grid-cols-2 gap-2">
          {results.map(r => (
            <ResultCard key={r.op} result={r} />
          ))}
        </div>
      )}
    </div>
  );
}
