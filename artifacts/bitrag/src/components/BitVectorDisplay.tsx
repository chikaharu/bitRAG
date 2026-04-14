import { gramSetToBitArray, bitArrayToString, hammingWeight } from "@/lib/bitVector";
import { gramIdfScore } from "@/lib/corpus";

interface Props {
  label: string;
  tagSet: Set<string>;
  color?: string;
  showFull?: boolean;
}

export function BitVectorDisplay({ label, tagSet, color = "primary", showFull = false }: Props) {
  const FINGERPRINT_SIZE = 64;
  const bits   = gramSetToBitArray(tagSet, FINGERPRINT_SIZE);
  const weight = hammingWeight(bits);

  const colorMap: Record<string, string> = {
    primary:   "bg-purple-500",
    secondary: "bg-emerald-500",
    accent:    "bg-orange-500",
    muted:     "bg-slate-400",
    fiction:   "bg-pink-500",
    result:    "bg-indigo-500",
  };

  const badgeMap: Record<string, string> = {
    primary:   "bg-purple-100 text-purple-800 dark:bg-purple-900/40 dark:text-purple-200",
    secondary: "bg-emerald-100 text-emerald-800 dark:bg-emerald-900/40 dark:text-emerald-200",
    accent:    "bg-orange-100 text-orange-800 dark:bg-orange-900/40 dark:text-orange-200",
    muted:     "bg-slate-100 text-slate-600 dark:bg-slate-800 dark:text-slate-300",
    fiction:   "bg-pink-100 text-pink-800 dark:bg-pink-900/40 dark:text-pink-200",
    result:    "bg-indigo-100 text-indigo-800 dark:bg-indigo-900/40 dark:text-indigo-200",
  };

  const dotColor = colorMap[color] ?? colorMap.primary;
  const badge    = badgeMap[color] ?? badgeMap.primary;

  // IDF降順でgram を並べて上位表示
  const topGrams = Array.from(tagSet)
    .map(g => ({ g, idf: gramIdfScore(g) }))
    .sort((a, b) => b.idf - a.idf)
    .slice(0, showFull ? 30 : 12);

  return (
    <div className="rounded-lg border border-border bg-card p-3 space-y-2" data-testid="bit-vector-display">
      <div className="flex items-center justify-between">
        <span className="text-xs font-medium text-muted-foreground uppercase tracking-wider">{label}</span>
        <span className={`text-xs px-2 py-0.5 rounded-full font-mono font-medium ${badge}`}>
          {tagSet.size} grams / {weight}/{FINGERPRINT_SIZE} bits
        </span>
      </div>

      {/* 64bit ハッシュフィンガープリント */}
      <div className="flex flex-wrap gap-0.5" data-testid="bit-grid">
        {Array.from(bits).map((bit, i) => (
          <div
            key={i}
            className={`w-3 h-3 rounded-sm transition-all duration-300 ${
              bit === 1
                ? `${dotColor} opacity-90 shadow-sm`
                : "bg-muted/50"
            }`}
          />
        ))}
      </div>

      {/* ビット文字列 */}
      <div className="bit-string text-muted-foreground break-all" data-testid="bit-string">
        {bitArrayToString(bits, 64)}
      </div>

      {/* Top-gram チップ（IDF降順） */}
      {topGrams.length > 0 ? (
        <div className="flex flex-wrap gap-1 pt-1">
          {topGrams.map(({ g, idf }) => (
            <span
              key={g}
              title={`IDF: ${idf.toFixed(2)}`}
              className={`tag-chip inline-flex items-center gap-1 px-2 py-0.5 rounded-full text-xs font-medium font-mono ${badge}`}
              data-testid={`tag-${g}`}
            >
              {g}
              <span className="opacity-60 text-[9px]">{idf.toFixed(1)}</span>
            </span>
          ))}
          {!showFull && tagSet.size > 12 && (
            <span className="text-xs text-muted-foreground self-center">+{tagSet.size - 12}</span>
          )}
        </div>
      ) : (
        <p className="text-xs text-muted-foreground italic">空セット（null vector）</p>
      )}
    </div>
  );
}
