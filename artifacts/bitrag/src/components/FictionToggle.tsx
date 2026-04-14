import { useState } from "react";

interface Props {
  label: string;
  enabled: boolean;
  intensity: number;
  onToggle: (v: boolean) => void;
  onIntensity: (v: number) => void;
  position: "before" | "after";
}

export function FictionToggle({ label, enabled, intensity, onToggle, onIntensity, position }: Props) {
  const posColor = position === "before"
    ? "border-pink-400/60 bg-pink-50 dark:bg-pink-950/30"
    : "border-violet-400/60 bg-violet-50 dark:bg-violet-950/30";

  const toggleColor = enabled
    ? position === "before"
      ? "bg-pink-500"
      : "bg-violet-500"
    : "bg-muted";

  const labelColor = position === "before"
    ? "text-pink-700 dark:text-pink-300"
    : "text-violet-700 dark:text-violet-300";

  return (
    <div className={`rounded-lg border-2 p-3 space-y-2 transition-all duration-200 ${posColor} ${enabled ? "fiction-overlay" : ""}`}
         data-testid={`fiction-toggle-${position}`}>
      <div className="flex items-center justify-between">
        <div className="flex flex-col">
          <span className={`text-xs font-bold uppercase tracking-wider ${labelColor}`}>
            虚構 {position === "before" ? "前" : "後"}
          </span>
          <span className="text-[10px] text-muted-foreground font-mono">{label}</span>
        </div>
        <button
          onClick={() => onToggle(!enabled)}
          data-testid={`fiction-toggle-btn-${position}`}
          className={`relative inline-flex h-5 w-9 flex-shrink-0 cursor-pointer rounded-full border-2 border-transparent transition-colors duration-200 focus:outline-none ${toggleColor}`}
          role="switch"
          aria-checked={enabled}
        >
          <span
            className={`pointer-events-none inline-block h-4 w-4 transform rounded-full bg-white shadow ring-0 transition duration-200 ease-in-out ${enabled ? "translate-x-4" : "translate-x-0"}`}
          />
        </button>
      </div>

      {enabled && (
        <div className="space-y-1.5 animate-in fade-in duration-200">
          <div className="flex items-center justify-between">
            <span className="text-[10px] text-muted-foreground">ノイズ強度</span>
            <span className="font-mono text-[10px] text-muted-foreground">{intensity.toFixed(1)}</span>
          </div>
          <input
            type="range"
            min={0.1}
            max={1.0}
            step={0.1}
            value={intensity}
            onChange={e => onIntensity(parseFloat(e.target.value))}
            data-testid={`fiction-intensity-${position}`}
            className="w-full h-1.5 rounded-full accent-current cursor-pointer"
            style={{ accentColor: position === "before" ? "#ec4899" : "#8b5cf6" }}
          />
          <p className="text-[10px] text-muted-foreground leading-tight">
            {intensity < 0.4 ? "微弱な虚構（軽い歪み）" : intensity < 0.7 ? "中程度の虚構（意味の変形）" : "強い虚構（大幅な再構成）"}
          </p>
        </div>
      )}
    </div>
  );
}
