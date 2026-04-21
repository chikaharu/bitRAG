import { useState, useCallback } from "react";
import { Plus, Trash2, Zap, Moon, Sun, BookOpen } from "lucide-react";
import type { OpType } from "@/lib/corpus";
import {
  buildGramSet,
  applyOp,
  applyFiction,
  retrieveTopK,
  generateText,
  connectFragments,
  buildVirtualSpace,
} from "@/lib/corpus";
import { gramSetToBitArray, hammingWeight } from "@/lib/bitVector";
import { BitVectorDisplay } from "@/components/BitVectorDisplay";
import { OpSelector } from "@/components/OpSelector";
import { FictionToggle } from "@/components/FictionToggle";
import { ScorePanel } from "@/components/ScorePanel";
import { GeneratedOutput } from "@/components/GeneratedOutput";
import { ExplainerPanel } from "@/components/ExplainerPanel";
import { PipelineVisualizer } from "@/components/PipelineVisualizer";
import { RoutingOpsPanel } from "@/components/RoutingOpsPanel";

const PRESET_CONCEPTS = ["悲しみ", "後悔", "失恋", "孤独", "愛", "記憶", "西遊記", "夢", "自然", "月", "死", "芥川"];

const PRESET_COMBOS = [
  { concepts: ["悲しみ", "愛"], op: "OR" as OpType, label: "悲しみ ∪ 愛" },
  { concepts: ["孤独", "夜"], op: "AND" as OpType, label: "孤独 ∩ 夜" },
  { concepts: ["後悔", "記憶"], op: "XOR" as OpType, label: "後悔 △ 記憶" },
  { concepts: ["文学", "死"], op: "SUB" as OpType, label: "文学 \\ 死" },
  { concepts: ["西遊記", "幻想"], op: "OR" as OpType, label: "西遊記 ∪ 幻想" },
  { concepts: ["愛", "失恋", "月"], op: "OR" as OpType, label: "愛 ∪ 失恋 ∪ 月" },
];

interface ConceptEntry {
  id: number;
  text: string;
}

let _id = 0;
const newEntry = (text = ""): ConceptEntry => ({ id: ++_id, text });

export default function BitRagPage({ hideHeader = false }: { hideHeader?: boolean }) {
  const [concepts, setConcepts] = useState<ConceptEntry[]>([
    newEntry("悲しみ"),
    newEntry("愛"),
  ]);
  const [op, setOp] = useState<OpType>("OR");
  const [fictBefore, setFictBefore] = useState(false);
  const [fictBeforeIntensity, setFictBeforeIntensity] = useState(0.3);
  const [fictAfter, setFictAfter] = useState(false);
  const [fictAfterIntensity, setFictAfterIntensity] = useState(0.3);
  const [topK, setTopK] = useState(6);
  const [outputCount, setOutputCount] = useState(5);
  const [isDark, setIsDark] = useState(false);
  const [showExplainer, setShowExplainer] = useState(false);
  const [showRoutingOps, setShowRoutingOps] = useState(false);
  const [isGenerated, setIsGenerated] = useState(false);

  // ── 構造モード (虚構×データ×データ×虚構) ──────────────────────────
  const [structuredMode, setStructuredMode] = useState(false);
  const [vsF1, setVsF1] = useState("後悔 失恋");
  const [vsD1, setVsD1] = useState("西遊記");
  const [vsD2, setVsD2] = useState("愛読書 思い出");
  const [vsNoise, setVsNoise] = useState("楽しい 冒険");
  const [vsF2, setVsF2] = useState("孤独 虚無");

  // Derived computation
  const conceptTexts = concepts.map(c => c.text.trim()).filter(Boolean);

  const rawTagSets = conceptTexts.map(buildGramSet);

  const fictTagSets = rawTagSets.map(s =>
    fictBefore ? applyFiction(s, fictBeforeIntensity) : s
  );

  let combined: Set<string>;
  if (fictTagSets.length === 0) {
    combined = new Set();
  } else if (fictTagSets.length === 1) {
    combined = fictTagSets[0];
  } else {
    combined = fictTagSets.slice(1).reduce(
      (acc, s) => applyOp(acc, s, op),
      fictTagSets[0]
    );
  }

  const finalSet = fictAfter ? applyFiction(combined, fictAfterIntensity) : combined;

  // 構造モード: 仮想空間計算
  const vsResult = buildVirtualSpace({ f1: vsF1, d1: vsD1, d2: vsD2, f2: vsF2, noise: vsNoise });
  const activeFinalSet = structuredMode ? vsResult.tagSet : finalSet;

  const scored = retrieveTopK(activeFinalSet, topK);
  const generated      = isGenerated ? generateText(scored, outputCount) : [];
  const connectedTokens = isGenerated ? connectFragments(scored, outputCount) : [];

  const handleGenerate = useCallback(() => {
    setIsGenerated(true);
  }, []);

  const handleReset = useCallback(() => {
    setIsGenerated(false);
  }, []);

  const addConcept = () => {
    if (concepts.length < 4) {
      setConcepts(c => [...c, newEntry()]);
      setIsGenerated(false);
    }
  };

  const removeConcept = (id: number) => {
    setConcepts(c => c.filter(x => x.id !== id));
    setIsGenerated(false);
  };

  const updateConcept = (id: number, text: string) => {
    setConcepts(c => c.map(x => x.id === id ? { ...x, text } : x));
    setIsGenerated(false);
  };

  const applyPreset = (combo: typeof PRESET_COMBOS[0]) => {
    setConcepts(combo.concepts.map(t => newEntry(t)));
    setOp(combo.op);
    setIsGenerated(false);
  };

  const toggleDark = () => {
    setIsDark(d => {
      const next = !d;
      document.documentElement.classList.toggle("dark", next);
      return next;
    });
  };

  const inputSizes = rawTagSets.map(s => s.size);
  const fictBitSets = rawTagSets.map(s => applyFiction(s, fictBeforeIntensity));
  const fictBeforeSize = fictTagSets.reduce((sum, s) => sum + s.size, 0);
  const resultSize = combined.size;
  const fictAfterSize = finalSet.size;

  return (
    <div className={hideHeader ? "" : "min-h-screen bg-background text-foreground"}>
      {/* Header — only when rendered standalone */}
      {!hideHeader && (
        <header className="sticky top-0 z-40 border-b border-border bg-background/90 backdrop-blur-sm">
          <div className="max-w-7xl mx-auto px-4 py-3 flex items-center justify-between">
            <div className="flex items-center gap-3">
              <div className="flex h-8 w-8 items-center justify-center rounded-lg bg-primary text-primary-foreground text-sm font-bold">
                b
              </div>
              <div>
                <h1 className="text-sm font-bold text-foreground leading-tight">bitRAG</h1>
                <p className="text-[10px] text-muted-foreground font-mono">芥川龍之介作品集コーパス × bit演算</p>
              </div>
            </div>
            <div className="flex items-center gap-2">
              <div className="flex items-center rounded-lg border border-border overflow-hidden text-[10px] font-mono">
                <button
                  onClick={() => { setStructuredMode(false); setIsGenerated(false); }}
                  data-testid="mode-free"
                  className={`px-2.5 py-1.5 transition-colors ${!structuredMode ? "bg-primary text-primary-foreground" : "text-muted-foreground hover:text-foreground"}`}
                >自由</button>
                <button
                  onClick={() => { setStructuredMode(true); setIsGenerated(false); }}
                  data-testid="mode-structured"
                  className={`px-2.5 py-1.5 transition-colors ${structuredMode ? "bg-orange-500 text-white" : "text-muted-foreground hover:text-foreground"}`}
                >虚構×D×D×虚構</button>
              </div>
              <button
                onClick={() => setShowExplainer(v => !v)}
                data-testid="toggle-explainer"
                className={`flex items-center gap-1.5 px-3 py-1.5 rounded-lg text-xs font-medium transition-colors
                  ${showExplainer ? "bg-primary/10 text-primary" : "bg-muted/60 text-muted-foreground hover:bg-muted"}`}
              >
                <BookOpen size={13} />
                仕組み
              </button>
              <button
                onClick={() => setShowRoutingOps(v => !v)}
                data-testid="toggle-routing-ops"
                className={`flex items-center gap-1.5 px-3 py-1.5 rounded-lg text-xs font-medium transition-colors
                  ${showRoutingOps ? "bg-purple-500/10 text-purple-600 dark:text-purple-400" : "bg-muted/60 text-muted-foreground hover:bg-muted"}`}
              >
                演算子比較
              </button>
              <button
                onClick={toggleDark}
                data-testid="toggle-dark"
                className="p-2 rounded-lg bg-muted/60 text-muted-foreground hover:bg-muted transition-colors"
              >
                {isDark ? <Sun size={14} /> : <Moon size={14} />}
              </button>
            </div>
          </div>
        </header>
      )}

      {/* Sub-header controls when embedded in AppShell */}
      {hideHeader && (
        <div className="border-b border-border bg-background/90 backdrop-blur-sm">
          <div className="max-w-7xl mx-auto px-4 py-2 flex items-center gap-2">
            <div className="flex items-center rounded-lg border border-border overflow-hidden text-[10px] font-mono">
              <button
                onClick={() => { setStructuredMode(false); setIsGenerated(false); }}
                data-testid="mode-free"
                className={`px-2.5 py-1.5 transition-colors ${!structuredMode ? "bg-primary text-primary-foreground" : "text-muted-foreground hover:text-foreground"}`}
              >自由</button>
              <button
                onClick={() => { setStructuredMode(true); setIsGenerated(false); }}
                data-testid="mode-structured"
                className={`px-2.5 py-1.5 transition-colors ${structuredMode ? "bg-orange-500 text-white" : "text-muted-foreground hover:text-foreground"}`}
              >虚構×D×D×虚構</button>
            </div>
            <button
              onClick={() => setShowExplainer(v => !v)}
              data-testid="toggle-explainer"
              className={`flex items-center gap-1.5 px-3 py-1.5 rounded-lg text-xs font-medium transition-colors
                ${showExplainer ? "bg-primary/10 text-primary" : "bg-muted/60 text-muted-foreground hover:bg-muted"}`}
            >
              <BookOpen size={13} />
              仕組み
            </button>
            <button
              onClick={() => setShowRoutingOps(v => !v)}
              data-testid="toggle-routing-ops"
              className={`flex items-center gap-1.5 px-3 py-1.5 rounded-lg text-xs font-medium transition-colors
                ${showRoutingOps ? "bg-purple-500/10 text-purple-600 dark:text-purple-400" : "bg-muted/60 text-muted-foreground hover:bg-muted"}`}
            >
              演算子比較
            </button>
          </div>
        </div>
      )}

      <main className="max-w-7xl mx-auto px-4 py-6 space-y-6">

        {/* Pipeline visualizer */}
        <PipelineVisualizer
          mode={structuredMode ? "structured" : "free"}
          concepts={conceptTexts} op={op}
          fictBefore={fictBefore} fictAfter={fictAfter}
          resultSize={resultSize} inputSizes={inputSizes}
          fictBeforeSize={fictBeforeSize} fictAfterSize={fictAfterSize}
          vsF1={vsF1} vsD1={vsD1} vsD2={vsD2} vsF2={vsF2} vsNoise={vsNoise}
          vsSteps={vsResult.steps} vsFinalSize={vsResult.tagSet.size}
          isGenerated={isGenerated}
        />

        <div className="grid grid-cols-1 lg:grid-cols-3 gap-6">

          {/* LEFT: Input + Controls */}
          <div className="lg:col-span-1 space-y-4">

            {!structuredMode ? (
              <>
                {/* Preset quick starts */}
                <div className="space-y-2">
                  <p className="text-xs font-semibold text-muted-foreground uppercase tracking-wider">プリセット</p>
                  <div className="grid grid-cols-2 gap-1.5 sm:grid-cols-3">
                    {PRESET_COMBOS.map(combo => (
                      <button
                        key={combo.label}
                        onClick={() => applyPreset(combo)}
                        data-testid={`preset-${combo.label}`}
                        className="text-[10px] font-mono px-2 py-1.5 rounded-md bg-muted/60 hover:bg-muted text-muted-foreground hover:text-foreground transition-colors text-left truncate"
                      >
                        {combo.label}
                      </button>
                    ))}
                  </div>
                </div>

                {/* Concept inputs */}
                <div className="space-y-2">
                  <div className="flex items-center justify-between">
                    <p className="text-xs font-semibold text-muted-foreground uppercase tracking-wider">コンセプト入力</p>
                    {concepts.length < 4 && (
                      <button
                        onClick={addConcept}
                        data-testid="add-concept"
                        className="flex items-center gap-1 text-[10px] text-primary hover:text-primary/80 transition-colors"
                      >
                        <Plus size={11} /> 追加
                      </button>
                    )}
                  </div>
                  <div className="space-y-2">
                    {concepts.map((c, i) => (
                      <div key={c.id} className="relative" data-testid={`concept-wrapper-${i}`}>
                        <input
                          type="text"
                          value={c.text}
                          onChange={e => updateConcept(c.id, e.target.value)}
                          placeholder={PRESET_CONCEPTS[i % PRESET_CONCEPTS.length]}
                          data-testid={`concept-input-${i}`}
                          className="w-full rounded-lg border border-input bg-card px-3 py-2 text-sm text-jp placeholder:text-muted-foreground focus:outline-none focus:ring-2 focus:ring-ring pr-8 transition-shadow"
                        />
                        {concepts.length > 1 && (
                          <button
                            onClick={() => removeConcept(c.id)}
                            data-testid={`remove-concept-${i}`}
                            className="absolute right-2 top-1/2 -translate-y-1/2 text-muted-foreground hover:text-destructive transition-colors"
                          >
                            <Trash2 size={12} />
                          </button>
                        )}
                      </div>
                    ))}
                  </div>
                </div>

                {/* Operation selector */}
                <OpSelector value={op} onChange={v => { setOp(v); setIsGenerated(false); }} />

                {/* Fiction toggles */}
                <div className="space-y-2">
                  <p className="text-xs font-semibold text-muted-foreground uppercase tracking-wider">
                    虚構レイヤー <span className="font-mono text-[10px]">虚構×データ×データ×虚構</span>
                  </p>
                  <FictionToggle
                    label="入力前に適用"
                    enabled={fictBefore}
                    intensity={fictBeforeIntensity}
                    onToggle={v => { setFictBefore(v); setIsGenerated(false); }}
                    onIntensity={v => { setFictBeforeIntensity(v); setIsGenerated(false); }}
                    position="before"
                  />
                  <FictionToggle
                    label="演算後に適用"
                    enabled={fictAfter}
                    intensity={fictAfterIntensity}
                    onToggle={v => { setFictAfter(v); setIsGenerated(false); }}
                    onIntensity={v => { setFictAfterIntensity(v); setIsGenerated(false); }}
                    position="after"
                  />
                </div>
              </>
            ) : (
              /* ── 構造モード: 4スロット入力 ── */
              <div className="space-y-3">
                <p className="text-xs font-semibold text-muted-foreground uppercase tracking-wider">
                  虚構×データ×データ×虚構
                </p>
                <p className="text-[10px] text-muted-foreground leading-relaxed">
                  演算順: <span className="font-mono">OR(D1,D2) → XOR(F1) → SUB(noise) → XOR(F2)</span>
                </p>

                {/* F1 */}
                <div className="space-y-1">
                  <label className="text-[10px] font-semibold text-orange-600 dark:text-orange-400 uppercase tracking-wider">
                    🔴 F1 — 虚構1（方向づけ）
                  </label>
                  <input
                    type="text" value={vsF1}
                    onChange={e => { setVsF1(e.target.value); setIsGenerated(false); }}
                    placeholder="例: 後悔 失恋"
                    data-testid="vs-f1"
                    className="w-full rounded-lg border-2 border-orange-300 dark:border-orange-700 bg-orange-50 dark:bg-orange-950/20 px-3 py-2 text-sm text-jp placeholder:text-muted-foreground focus:outline-none focus:ring-2 focus:ring-orange-400"
                  />
                </div>

                {/* D1 */}
                <div className="space-y-1">
                  <label className="text-[10px] font-semibold text-blue-600 dark:text-blue-400 uppercase tracking-wider">
                    🔵 D1 — データ1
                  </label>
                  <input
                    type="text" value={vsD1}
                    onChange={e => { setVsD1(e.target.value); setIsGenerated(false); }}
                    placeholder="例: 西遊記"
                    data-testid="vs-d1"
                    className="w-full rounded-lg border-2 border-blue-300 dark:border-blue-700 bg-blue-50 dark:bg-blue-950/20 px-3 py-2 text-sm text-jp placeholder:text-muted-foreground focus:outline-none focus:ring-2 focus:ring-blue-400"
                  />
                </div>

                {/* D2 */}
                <div className="space-y-1">
                  <label className="text-[10px] font-semibold text-blue-600 dark:text-blue-400 uppercase tracking-wider">
                    🔵 D2 — データ2
                  </label>
                  <input
                    type="text" value={vsD2}
                    onChange={e => { setVsD2(e.target.value); setIsGenerated(false); }}
                    placeholder="例: 愛読書 思い出"
                    data-testid="vs-d2"
                    className="w-full rounded-lg border-2 border-blue-300 dark:border-blue-700 bg-blue-50 dark:bg-blue-950/20 px-3 py-2 text-sm text-jp placeholder:text-muted-foreground focus:outline-none focus:ring-2 focus:ring-blue-400"
                  />
                </div>

                {/* Noise (optional) */}
                <div className="space-y-1">
                  <label className="text-[10px] font-semibold text-rose-600 dark:text-rose-400 uppercase tracking-wider">
                    ✂ noise — ノイズ除去（任意）
                  </label>
                  <input
                    type="text" value={vsNoise}
                    onChange={e => { setVsNoise(e.target.value); setIsGenerated(false); }}
                    placeholder="例: 楽しい 冒険（空白で無効）"
                    data-testid="vs-noise"
                    className="w-full rounded-lg border-2 border-rose-200 dark:border-rose-800 bg-rose-50 dark:bg-rose-950/20 px-3 py-2 text-sm text-jp placeholder:text-muted-foreground focus:outline-none focus:ring-2 focus:ring-rose-400"
                  />
                </div>

                {/* F2 */}
                <div className="space-y-1">
                  <label className="text-[10px] font-semibold text-violet-600 dark:text-violet-400 uppercase tracking-wider">
                    🟣 F2 — 虚構2（余韻）
                  </label>
                  <input
                    type="text" value={vsF2}
                    onChange={e => { setVsF2(e.target.value); setIsGenerated(false); }}
                    placeholder="例: 孤独 虚無"
                    data-testid="vs-f2"
                    className="w-full rounded-lg border-2 border-violet-300 dark:border-violet-700 bg-violet-50 dark:bg-violet-950/20 px-3 py-2 text-sm text-jp placeholder:text-muted-foreground focus:outline-none focus:ring-2 focus:ring-violet-400"
                  />
                </div>

                {/* 中間ステップ表示 */}
                {vsResult.steps.length > 0 && (
                  <div className="rounded-lg border border-border bg-muted/20 p-3 space-y-1.5">
                    <p className="text-[10px] font-semibold uppercase tracking-wider text-muted-foreground">中間演算結果</p>
                    {vsResult.steps.map((s, i) => (
                      <div key={i} className="flex items-center justify-between text-[10px] font-mono">
                        <span className="text-muted-foreground">{s.label}</span>
                        <span className="text-foreground font-semibold">{s.size}b</span>
                      </div>
                    ))}
                    <div className="border-t border-border pt-1 flex items-center justify-between text-[10px] font-mono">
                      <span className="text-muted-foreground">最終タグ数</span>
                      <span className="text-orange-500 font-bold">{vsResult.tagSet.size}b</span>
                    </div>
                    <div className="mt-1 flex flex-wrap gap-1">
                      {Array.from(vsResult.tagSet).map(t => (
                        <span key={t} className="text-[10px] font-mono px-1.5 py-0.5 rounded bg-orange-100 dark:bg-orange-900/30 text-orange-700 dark:text-orange-300">
                          {t}
                        </span>
                      ))}
                    </div>
                  </div>
                )}
              </div>
            )}

            {/* Parameters */}
            <div className="space-y-3 rounded-lg border border-border bg-card p-3">
              <p className="text-xs font-semibold text-muted-foreground uppercase tracking-wider">パラメータ</p>
              <div className="space-y-2">
                <div className="flex items-center justify-between">
                  <label className="text-xs text-muted-foreground">Top-k 検索数</label>
                  <span className="font-mono text-xs text-foreground">{topK}</span>
                </div>
                <input
                  type="range" min={3} max={12} step={1} value={topK}
                  onChange={e => { setTopK(+e.target.value); setIsGenerated(false); }}
                  data-testid="topk-slider"
                  className="w-full h-1.5 rounded-full cursor-pointer"
                  style={{ accentColor: "hsl(var(--primary))" }}
                />
              </div>
              <div className="space-y-2">
                <div className="flex items-center justify-between">
                  <label className="text-xs text-muted-foreground">出力フラグメント数</label>
                  <span className="font-mono text-xs text-foreground">{outputCount}</span>
                </div>
                <input
                  type="range" min={1} max={8} step={1} value={outputCount}
                  onChange={e => { setOutputCount(+e.target.value); setIsGenerated(false); }}
                  data-testid="output-count-slider"
                  className="w-full h-1.5 rounded-full cursor-pointer"
                  style={{ accentColor: "hsl(var(--primary))" }}
                />
              </div>
            </div>

            {/* Generate button */}
            <button
              onClick={isGenerated ? handleReset : handleGenerate}
              disabled={structuredMode ? (!vsD1.trim() && !vsD2.trim()) : conceptTexts.length === 0}
              data-testid="generate-button"
              className={`
                w-full flex items-center justify-center gap-2 rounded-lg px-4 py-3 text-sm font-semibold
                transition-all duration-200
                ${(structuredMode ? (!vsD1.trim() && !vsD2.trim()) : conceptTexts.length === 0)
                  ? "bg-muted text-muted-foreground cursor-not-allowed"
                  : isGenerated
                    ? "bg-muted text-muted-foreground hover:bg-muted/80"
                    : "bg-primary text-primary-foreground hover:opacity-90 shadow-md primary-glow"
                }
              `}
            >
              <Zap size={15} className={isGenerated ? "" : "text-yellow-300"} />
              {isGenerated ? "リセット" : "テキスト生成"}
            </button>

          </div>

          {/* MIDDLE: Bit vector visualization */}
          <div className="lg:col-span-1 space-y-3">
            <p className="text-xs font-semibold text-muted-foreground uppercase tracking-wider">ビットベクトル可視化</p>

            {structuredMode ? (
              /* ── 構造モード: 各ステップのビットベクトルを表示 ── */
              <>
                <BitVectorDisplay label="F1 虚構1（方向）" tagSet={vsResult.inputs.f1} color="primary" />
                <BitVectorDisplay label="D1 データ1" tagSet={vsResult.inputs.d1} color="secondary" />
                <BitVectorDisplay label="D2 データ2" tagSet={vsResult.inputs.d2} color="accent" />
                {vsResult.inputs.noise.size > 0 && (
                  <BitVectorDisplay label="noise ノイズ" tagSet={vsResult.inputs.noise} color="muted" />
                )}
                <BitVectorDisplay label="F2 虚構2（余韻）" tagSet={vsResult.inputs.f2} color="primary" />

                <div className="flex flex-col gap-1.5">
                  {vsResult.steps.map((s, i) => (
                    <div key={i} className="flex items-center gap-2">
                      <div className="text-[9px] font-mono font-bold text-muted-foreground w-16 shrink-0">{s.op}</div>
                      <BitVectorDisplay label={s.label} tagSet={s.tagSet} color="result" />
                    </div>
                  ))}
                </div>
              </>
            ) : (
              /* ── 自由モード: 従来表示 ── */
              <>
                {conceptTexts.map((c, i) => (
                  <BitVectorDisplay
                    key={i}
                    label={`入力 ${i + 1}: ${c}`}
                    tagSet={fictBefore ? (fictBitSets[i] ?? rawTagSets[i]) : rawTagSets[i]}
                    color={i === 0 ? "primary" : i === 1 ? "secondary" : i === 2 ? "accent" : "muted"}
                  />
                ))}

                {conceptTexts.length >= 2 && (
                  <div className="flex items-center justify-center py-1">
                    <div className="flex items-center gap-2 px-4 py-1.5 rounded-full border border-border bg-muted/40 text-xs font-mono font-bold text-muted-foreground">
                      <span>{op}</span>
                      <span className="text-muted-foreground/50">
                        {op === "OR" ? "A ∪ B" : op === "AND" ? "A ∩ B" : op === "XOR" ? "A △ B" : "A \\ B"}
                      </span>
                    </div>
                  </div>
                )}

                <BitVectorDisplay
                  label={fictAfter ? `${op} 結果 + 虚構後` : `${op} 結果`}
                  tagSet={finalSet}
                  color="result"
                />

                {conceptTexts.length >= 2 && (
                  <div className="rounded-lg border border-border bg-muted/20 p-3 space-y-2">
                    <p className="text-[10px] font-semibold uppercase tracking-wider text-muted-foreground">演算統計</p>
                    {rawTagSets.map((s, i) => (
                      <div key={i} className="flex items-center justify-between text-[10px] font-mono">
                        <span className="text-muted-foreground">入力{i + 1} ビット数</span>
                        <span className="text-foreground font-semibold">{s.size}</span>
                      </div>
                    ))}
                    <div className="border-t border-border pt-1 flex items-center justify-between text-[10px] font-mono">
                      <span className="text-muted-foreground">結果ビット数</span>
                      <span className="text-primary font-bold">{fictAfterSize}</span>
                    </div>
                  </div>
                )}
              </>
            )}
          </div>

          {/* RIGHT: Scores + Output */}
          <div className="lg:col-span-1 space-y-4">
            <ScorePanel results={scored} tagSet={activeFinalSet} />
            <GeneratedOutput lines={generated} tokens={connectedTokens} isAnimating={isGenerated} />
            {showRoutingOps && (
              <div className="animate-in fade-in slide-in-from-bottom-4 duration-300 rounded-xl border border-border bg-card p-4 shadow-sm">
                <RoutingOpsPanel queryGrams={activeFinalSet} show={showRoutingOps} />
              </div>
            )}
          </div>
        </div>

        {/* Explainer panel */}
        {showExplainer && (
          <div className="animate-in fade-in slide-in-from-bottom-4 duration-300">
            <ExplainerPanel />
          </div>
        )}
      </main>
    </div>
  );
}
