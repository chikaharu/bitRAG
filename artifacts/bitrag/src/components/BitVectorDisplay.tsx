import { ALL_TAG_LIST, setToBitArray, bitArrayToString, hammingWeight } from "@/lib/bitVector";

interface Props {
  label: string;
  tagSet: Set<string>;
  color?: string;
  showFull?: boolean;
}

export function BitVectorDisplay({ label, tagSet, color = "primary", showFull = false }: Props) {
  const bits = setToBitArray(tagSet);
  const allTags = ALL_TAG_LIST();
  const weight = hammingWeight(bits);

  const colorMap: Record<string, string> = {
    primary: "bg-purple-500",
    secondary: "bg-emerald-500",
    accent: "bg-orange-500",
    muted: "bg-slate-400",
    fiction: "bg-pink-500",
    result: "bg-indigo-500",
  };

  const badgeMap: Record<string, string> = {
    primary: "bg-purple-100 text-purple-800 dark:bg-purple-900/40 dark:text-purple-200",
    secondary: "bg-emerald-100 text-emerald-800 dark:bg-emerald-900/40 dark:text-emerald-200",
    accent: "bg-orange-100 text-orange-800 dark:bg-orange-900/40 dark:text-orange-200",
    muted: "bg-slate-100 text-slate-600 dark:bg-slate-800 dark:text-slate-300",
    fiction: "bg-pink-100 text-pink-800 dark:bg-pink-900/40 dark:text-pink-200",
    result: "bg-indigo-100 text-indigo-800 dark:bg-indigo-900/40 dark:text-indigo-200",
  };

  const dotColor = colorMap[color] ?? colorMap.primary;
  const badge = badgeMap[color] ?? badgeMap.primary;
  const displayBits = showFull ? bits : bits.slice(0, 40);

  return (
    <div className="rounded-lg border border-border bg-card p-3 space-y-2" data-testid="bit-vector-display">
      <div className="flex items-center justify-between">
        <span className="text-xs font-medium text-muted-foreground uppercase tracking-wider">{label}</span>
        <span className={`text-xs px-2 py-0.5 rounded-full font-mono font-medium ${badge}`}>
          {weight}/{allTags.length} bits
        </span>
      </div>

      {/* Bit grid visualization */}
      <div className="flex flex-wrap gap-0.5" data-testid="bit-grid">
        {Array.from(displayBits).map((bit, i) => (
          <div
            key={i}
            title={bit === 1 ? allTags[i] : undefined}
            className={`w-3 h-3 rounded-sm transition-all duration-300 ${
              bit === 1
                ? `${dotColor} opacity-90 shadow-sm`
                : "bg-muted/50"
            }`}
          />
        ))}
        {!showFull && bits.length > 40 && (
          <span className="text-xs text-muted-foreground self-end ml-1">+{bits.length - 40}</span>
        )}
      </div>

      {/* Bit string */}
      <div className="bit-string text-muted-foreground break-all" data-testid="bit-string">
        {bitArrayToString(bits, 48)}
      </div>

      {/* Active tags */}
      {tagSet.size > 0 && (
        <div className="flex flex-wrap gap-1 pt-1">
          {Array.from(tagSet).map(tag => (
            <span
              key={tag}
              className={`tag-chip inline-flex items-center px-2 py-0.5 rounded-full text-xs font-medium ${badge}`}
              data-testid={`tag-${tag}`}
            >
              {tag}
            </span>
          ))}
        </div>
      )}

      {tagSet.size === 0 && (
        <p className="text-xs text-muted-foreground italic">空セット（null vector）</p>
      )}
    </div>
  );
}
