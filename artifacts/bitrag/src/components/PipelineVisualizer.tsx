import type { OpType } from "@/lib/corpus";

interface StepProps {
  label: string;
  value: string;
  color: string;
  active?: boolean;
}

function Step({ label, value, color, active }: StepProps) {
  return (
    <div className={`flex flex-col items-center gap-1 transition-all duration-300 ${active ? "scale-105" : "opacity-70"}`}>
      <div className={`rounded-lg px-3 py-1.5 text-center min-w-[80px] border-2 ${color} ${active ? "shadow-md" : ""}`}>
        <div className="text-[9px] uppercase tracking-wider font-semibold opacity-70 mb-0.5">{label}</div>
        <div className="font-mono text-xs font-bold break-all">{value}</div>
      </div>
    </div>
  );
}

function Arrow({ label }: { label: string }) {
  return (
    <div className="flex flex-col items-center gap-0.5 flex-shrink-0">
      <div className="text-[9px] font-mono text-muted-foreground font-medium">{label}</div>
      <div className="text-muted-foreground text-base">→</div>
    </div>
  );
}

interface Props {
  concepts: string[];
  op: OpType;
  fictBefore: boolean;
  fictAfter: boolean;
  resultSize: number;
  inputSizes: number[];
  fictBeforeSize: number;
  fictAfterSize: number;
  isGenerated: boolean;
}

export function PipelineVisualizer({
  concepts,
  op,
  fictBefore,
  fictAfter,
  resultSize,
  inputSizes,
  fictBeforeSize,
  fictAfterSize,
  isGenerated,
}: Props) {
  const opColors: Record<OpType, string> = {
    OR:  "border-purple-400 bg-purple-50 dark:bg-purple-900/20 text-purple-700 dark:text-purple-300",
    AND: "border-emerald-400 bg-emerald-50 dark:bg-emerald-900/20 text-emerald-700 dark:text-emerald-300",
    XOR: "border-orange-400 bg-orange-50 dark:bg-orange-900/20 text-orange-700 dark:text-orange-300",
    SUB: "border-rose-400 bg-rose-50 dark:bg-rose-900/20 text-rose-700 dark:text-rose-300",
  };

  return (
    <div className="rounded-lg border border-border bg-muted/20 p-3" data-testid="pipeline-visualizer">
      <p className="text-[10px] font-semibold uppercase tracking-wider text-muted-foreground mb-3">
        パイプライン構造 — 虚構×データ×データ×虚構
      </p>

      <div className="flex flex-wrap items-center gap-1.5 overflow-x-auto">
        {/* Input concepts */}
        <div className="flex flex-col gap-1">
          {concepts.filter(c => c.trim()).map((c, i) => (
            <Step
              key={i}
              label={`入力 ${i + 1}`}
              value={`${c.slice(0, 8)} (${inputSizes[i] ?? 0}b)`}
              color="border-slate-400 bg-slate-50 dark:bg-slate-900/20 text-slate-700 dark:text-slate-300"
              active={!!c.trim()}
            />
          ))}
        </div>

        {fictBefore && (
          <>
            <Arrow label="虚構前" />
            <Step
              label="虚構 前"
              value={`${fictBeforeSize}b`}
              color="border-pink-400 bg-pink-50 dark:bg-pink-900/20 text-pink-700 dark:text-pink-300"
              active
            />
          </>
        )}

        <Arrow label={op} />

        {/* Operation result */}
        <Step
          label={`${op} 結果`}
          value={`${fictAfter ? fictAfterSize : resultSize}b`}
          color={opColors[op]}
          active={isGenerated}
        />

        {fictAfter && (
          <>
            <Arrow label="虚構後" />
            <Step
              label="虚構 後"
              value={`${fictAfterSize}b`}
              color="border-violet-400 bg-violet-50 dark:bg-violet-900/20 text-violet-700 dark:text-violet-300"
              active
            />
          </>
        )}

        <Arrow label="検索" />

        {/* Output */}
        <Step
          label="テキスト"
          value={isGenerated ? "生成済" : "未生成"}
          color={`border-indigo-400 ${isGenerated ? "bg-indigo-50 dark:bg-indigo-900/20 text-indigo-700 dark:text-indigo-300" : "bg-muted/30 text-muted-foreground"}`}
          active={isGenerated}
        />
      </div>
    </div>
  );
}
