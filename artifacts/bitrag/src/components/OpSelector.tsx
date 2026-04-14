import type { OpType } from "@/lib/corpus";

interface Props {
  value: OpType;
  onChange: (op: OpType) => void;
  label?: string;
}

const OPS: { op: OpType; symbol: string; desc: string; color: string }[] = [
  { op: "OR",  symbol: "A ∪ B",  desc: "和集合：両方の意味を取り込む",    color: "border-purple-400 bg-purple-50 dark:bg-purple-900/20 text-purple-700 dark:text-purple-300" },
  { op: "XOR", symbol: "A △ B",  desc: "対称差：共通しない部分のみ",       color: "border-orange-400 bg-orange-50 dark:bg-orange-900/20 text-orange-700 dark:text-orange-300" },
  { op: "AND", symbol: "A ∩ B",  desc: "積集合：共通の意味だけ抽出",       color: "border-emerald-400 bg-emerald-50 dark:bg-emerald-900/20 text-emerald-700 dark:text-emerald-300" },
  { op: "SUB", symbol: "A \\ B", desc: "差集合：Aの意味からBを除く",       color: "border-rose-400 bg-rose-50 dark:bg-rose-900/20 text-rose-700 dark:text-rose-300" },
];

export function OpSelector({ value, onChange, label = "演算" }: Props) {
  return (
    <div className="space-y-2" data-testid="op-selector">
      {label && (
        <label className="text-xs font-semibold text-muted-foreground uppercase tracking-wider">{label}</label>
      )}
      <div className="grid grid-cols-2 gap-2 sm:grid-cols-4">
        {OPS.map(({ op, symbol, desc, color }) => (
          <button
            key={op}
            onClick={() => onChange(op)}
            data-testid={`op-${op}`}
            className={`
              relative flex flex-col items-center gap-1 rounded-lg border-2 px-3 py-2.5 text-center
              transition-all duration-200 cursor-pointer
              ${value === op
                ? `${color} shadow-md scale-[1.03]`
                : "border-border bg-muted/30 text-muted-foreground hover:bg-muted/60"
              }
            `}
          >
            <span className="font-mono text-sm font-bold">{symbol}</span>
            <span className="font-bold text-xs">{op}</span>
            <span className="text-[10px] leading-tight opacity-75 hidden sm:block">{desc}</span>
          </button>
        ))}
      </div>
    </div>
  );
}
