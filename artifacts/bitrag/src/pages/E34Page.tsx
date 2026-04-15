import { useState, useCallback } from "react";
import {
  BarChart, Bar, XAxis, YAxis, CartesianGrid, Tooltip, Legend, ResponsiveContainer,
  ReferenceLine,
} from "recharts";
import { FlaskConical, Search, Zap, Scale, ChevronDown, ChevronUp, TrendingUp } from "lucide-react";

const API_BASE = import.meta.env.BASE_URL.replace(/\/$/, "");

const PRESET_QUERIES = [
  "西遊記の比喩について芥川はどう語ったか",
  "失恋と後悔の感情を表現した場面",
  "子供の頃の思い出と愛読書",
  "芥川龍之介の死に対する考え方",
  "友人との別れと孤独",
];

interface DocEntry {
  text: string;
  score: number;
  rank: number;
}

interface ConditionResult {
  context: DocEntry[];
  total_score: number;
  response: string;
  faithfulness: number;
  relevance: number;
  judge_reason: string;
}

interface EvalResult {
  query: string;
  fiction_alpha: number;
  plain: ConditionResult;
  fiction: ConditionResult;
}

interface HistoryEntry {
  query: string;
  plain_faithfulness: number;
  plain_relevance: number;
  fiction_faithfulness: number;
  fiction_relevance: number;
  faith_delta: number;
  rel_delta: number;
}

function ScoreBar({ value, label }: { value: number; label: string }) {
  const pct = Math.round(value * 100);
  const color = pct >= 80 ? "bg-emerald-500" : pct >= 60 ? "bg-amber-400" : "bg-red-400";
  return (
    <div className="space-y-0.5">
      <div className="flex items-center justify-between">
        <span className="text-[10px] font-mono text-muted-foreground">{label}</span>
        <span className="text-[10px] font-mono font-semibold text-foreground">{pct}%</span>
      </div>
      <div className="h-1.5 w-full bg-muted rounded-full overflow-hidden">
        <div className={`h-full rounded-full transition-all ${color}`} style={{ width: `${pct}%` }} />
      </div>
    </div>
  );
}

function ContextDocs({ docs, expanded }: { docs: DocEntry[]; expanded: boolean }) {
  if (!expanded) return null;
  return (
    <div className="mt-2 space-y-1.5">
      {docs.map((d) => (
        <div key={d.rank} className="rounded-md border border-border bg-muted/30 p-2">
          <div className="flex items-center gap-1.5 mb-1">
            <span className="text-[9px] font-mono font-bold text-muted-foreground">#{d.rank}</span>
            <span className="text-[9px] font-mono text-muted-foreground">score={d.score.toFixed(2)}</span>
          </div>
          <p className="text-[10px] leading-relaxed text-foreground">{d.text}</p>
        </div>
      ))}
    </div>
  );
}

function ResultCard({
  title,
  result,
  accent,
}: {
  title: string;
  result: ConditionResult;
  accent: string;
}) {
  const [showContext, setShowContext] = useState(false);
  return (
    <div className={`rounded-xl border-2 ${accent} bg-card overflow-hidden`}>
      <div className={`px-4 py-2.5 border-b border-border`}>
        <h3 className="text-xs font-bold text-foreground">{title}</h3>
        <p className="text-[10px] font-mono text-muted-foreground mt-0.5">
          検索スコア合計: {result.total_score.toFixed(2)}
        </p>
      </div>

      <div className="p-4 space-y-4">
        <div className="space-y-2">
          <ScoreBar value={result.faithfulness} label="忠実度 (Faithfulness)" />
          <ScoreBar value={result.relevance} label="関連性 (Relevance)" />
          {result.judge_reason && (
            <p className="text-[9px] italic text-muted-foreground pt-0.5 border-t border-border">
              {result.judge_reason}
            </p>
          )}
        </div>

        <div>
          <p className="text-[10px] font-semibold text-muted-foreground uppercase tracking-wider mb-1.5">
            LLM 応答
          </p>
          <p className="text-[11px] leading-relaxed text-foreground bg-muted/40 rounded-md p-2.5">
            {result.response}
          </p>
        </div>

        <div>
          <button
            onClick={() => setShowContext((v) => !v)}
            className="flex items-center gap-1 text-[10px] font-mono text-muted-foreground hover:text-foreground transition-colors"
          >
            {showContext ? <ChevronUp size={10} /> : <ChevronDown size={10} />}
            参照文書 ({result.context.length}件) を{showContext ? "閉じる" : "展開"}
          </button>
          <ContextDocs docs={result.context} expanded={showContext} />
        </div>
      </div>
    </div>
  );
}

function DeltaBadge({ value }: { value: number }) {
  const pct = Math.round(value * 100);
  const positive = pct > 0;
  const zero = pct === 0;
  return (
    <span
      className={`text-[9px] font-mono px-1.5 py-0.5 rounded font-semibold ${
        zero
          ? "bg-muted text-muted-foreground"
          : positive
          ? "bg-emerald-100 dark:bg-emerald-900/30 text-emerald-700 dark:text-emerald-300"
          : "bg-red-100 dark:bg-red-900/30 text-red-700 dark:text-red-300"
      }`}
    >
      {positive ? "+" : ""}{pct}%
    </span>
  );
}

export default function E34Page() {
  const [query, setQuery] = useState("");
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [result, setResult] = useState<EvalResult | null>(null);
  const [history, setHistory] = useState<HistoryEntry[]>([]);

  const evaluate = useCallback(async (q: string) => {
    if (!q.trim()) return;
    setLoading(true);
    setError(null);
    try {
      const res = await fetch(`${API_BASE}/api/e34/evaluate`, {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ query: q.trim() }),
      });
      if (!res.ok) {
        const data = await res.json() as { error?: string };
        throw new Error(data.error ?? `HTTP ${res.status}`);
      }
      const data = await res.json() as EvalResult;
      setResult(data);
      setHistory((prev) => [
        ...prev,
        {
          query: data.query.length > 20 ? data.query.slice(0, 20) + "…" : data.query,
          plain_faithfulness: data.plain.faithfulness,
          plain_relevance: data.plain.relevance,
          fiction_faithfulness: data.fiction.faithfulness,
          fiction_relevance: data.fiction.relevance,
          faith_delta: data.fiction.faithfulness - data.plain.faithfulness,
          rel_delta: data.fiction.relevance - data.plain.relevance,
        },
      ]);
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setLoading(false);
    }
  }, []);

  const handleSubmit = (e: React.FormEvent) => {
    e.preventDefault();
    void evaluate(query);
  };

  const chartData = history.map((h) => ({
    name: h.query,
    "Plain 忠実度": Math.round(h.plain_faithfulness * 100),
    "Fiction 忠実度": Math.round(h.fiction_faithfulness * 100),
    "Plain 関連性": Math.round(h.plain_relevance * 100),
    "Fiction 関連性": Math.round(h.fiction_relevance * 100),
  }));

  return (
    <div className="max-w-7xl mx-auto px-4 py-6 space-y-6">

      <div className="space-y-1">
        <div className="flex items-center gap-2">
          <FlaskConical size={16} className="text-primary" />
          <h2 className="text-sm font-bold text-foreground">E34: 虚構挿入主体のLLM応答精度評価</h2>
        </div>
        <p className="text-[10px] text-muted-foreground font-mono">
          Plain RAG vs Fiction-inserted RAG (α=0.70) — LLM-as-Judge による faithfulness · relevance スコア比較
        </p>
      </div>

      <form onSubmit={handleSubmit} className="flex gap-2">
        <div className="flex-1 relative">
          <Search size={13} className="absolute left-3 top-1/2 -translate-y-1/2 text-muted-foreground" />
          <input
            type="text"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder="評価クエリを入力 例: 西遊記の比喩について芥川はどう語ったか"
            data-testid="e34-query-input"
            className="w-full rounded-lg border border-input bg-card pl-8 pr-3 py-2 text-sm placeholder:text-muted-foreground focus:outline-none focus:ring-2 focus:ring-ring transition-shadow"
          />
        </div>
        <button
          type="submit"
          disabled={loading || !query.trim()}
          data-testid="e34-evaluate-btn"
          className="flex items-center gap-1.5 px-4 py-2 rounded-lg bg-primary text-primary-foreground text-xs font-semibold disabled:opacity-50 transition-opacity"
        >
          <Zap size={12} />
          {loading ? "評価中…" : "評価開始"}
        </button>
      </form>

      <div className="flex flex-wrap gap-1.5">
        {PRESET_QUERIES.map((q) => (
          <button
            key={q}
            onClick={() => { setQuery(q); void evaluate(q); }}
            disabled={loading}
            className="text-[10px] font-mono px-2 py-1 rounded-md bg-muted/60 hover:bg-muted text-muted-foreground hover:text-foreground transition-colors disabled:opacity-40"
          >
            {q.slice(0, 22)}{q.length > 22 ? "…" : ""}
          </button>
        ))}
      </div>

      {error && (
        <div className="rounded-lg border border-red-200 dark:border-red-800 bg-red-50 dark:bg-red-900/20 p-3">
          <p className="text-xs text-red-700 dark:text-red-300 font-mono">{error}</p>
        </div>
      )}

      {loading && (
        <div className="rounded-lg border border-dashed border-border bg-muted/20 p-8 text-center">
          <div className="w-6 h-6 border-2 border-primary border-t-transparent rounded-full animate-spin mx-auto mb-2" />
          <p className="text-xs text-muted-foreground">
            Rust コンテキスト生成 → LLM応答 × 2 → LLM-as-Judge × 2…
          </p>
        </div>
      )}

      {result && !loading && (
        <div className="space-y-4">
          <div className="flex items-center justify-between">
            <div className="flex items-center gap-2">
              <Scale size={13} className="text-muted-foreground" />
              <span className="text-xs font-semibold text-foreground">比較結果</span>
            </div>
            <div className="flex items-center gap-2 text-[10px] font-mono text-muted-foreground">
              <span>虚構挿入 α={result.fiction_alpha.toFixed(2)}</span>
              <span className="text-border">|</span>
              <span>忠実度 Δ <DeltaBadge value={result.fiction.faithfulness - result.plain.faithfulness} /></span>
              <span>関連性 Δ <DeltaBadge value={result.fiction.relevance - result.plain.relevance} /></span>
            </div>
          </div>

          <div className="grid grid-cols-1 lg:grid-cols-2 gap-4">
            <ResultCard
              title="Plain RAG（虚構挿入なし）"
              result={result.plain}
              accent="border-blue-200 dark:border-blue-800"
            />
            <ResultCard
              title={`Fiction-inserted RAG（α=${result.fiction_alpha.toFixed(2)}）`}
              result={result.fiction}
              accent="border-violet-200 dark:border-violet-800"
            />
          </div>
        </div>
      )}

      {history.length > 0 && (
        <div className="space-y-3">
          <div className="flex items-center gap-2">
            <TrendingUp size={13} className="text-muted-foreground" />
            <span className="text-xs font-semibold text-foreground">集計チャート</span>
            <span className="text-[10px] font-mono text-muted-foreground">({history.length} クエリ)</span>
          </div>

          {/* 平均スコアサマリー */}
          {(() => {
            const n = history.length;
            const avgPlainF = history.reduce((s, h) => s + h.plain_faithfulness, 0) / n;
            const avgFictF  = history.reduce((s, h) => s + h.fiction_faithfulness, 0) / n;
            const avgPlainR = history.reduce((s, h) => s + h.plain_relevance, 0) / n;
            const avgFictR  = history.reduce((s, h) => s + h.fiction_relevance, 0) / n;
            const avgFaithDelta = avgFictF - avgPlainF;
            const avgRelDelta   = avgFictR - avgPlainR;
            return (
              <div className="rounded-xl border border-border bg-card p-4 space-y-3">
                <p className="text-[10px] font-semibold text-muted-foreground uppercase tracking-wider">
                  平均スコア集計 ({n}クエリ)
                </p>
                <div className="grid grid-cols-2 gap-4">
                  <div className="space-y-2">
                    <p className="text-[9px] font-semibold text-blue-500 uppercase tracking-wider">Plain RAG 平均</p>
                    <ScoreBar value={avgPlainF} label="忠実度 avg" />
                    <ScoreBar value={avgPlainR} label="関連性 avg" />
                  </div>
                  <div className="space-y-2">
                    <p className="text-[9px] font-semibold text-violet-500 uppercase tracking-wider">Fiction RAG 平均</p>
                    <ScoreBar value={avgFictF} label="忠実度 avg" />
                    <ScoreBar value={avgFictR} label="関連性 avg" />
                  </div>
                </div>
                <div className="flex items-center gap-4 pt-1 border-t border-border">
                  <div className="flex items-center gap-2">
                    <span className="text-[10px] text-muted-foreground font-mono">忠実度 Δ平均:</span>
                    <DeltaBadge value={avgFaithDelta} />
                  </div>
                  <div className="flex items-center gap-2">
                    <span className="text-[10px] text-muted-foreground font-mono">関連性 Δ平均:</span>
                    <DeltaBadge value={avgRelDelta} />
                  </div>
                </div>
              </div>
            );
          })()}

          {/* 差分チャート (Fiction - Plain) */}
          {(() => {
            const deltaData = history.map(h => ({
              name: h.query,
              "忠実度Δ": Math.round(h.faith_delta * 100),
              "関連性Δ": Math.round(h.rel_delta * 100),
            }));
            return (
              <div className="rounded-xl border border-border bg-card p-4">
                <p className="text-[10px] font-semibold text-muted-foreground uppercase tracking-wider mb-3">
                  差分チャート (Fiction − Plain, %)
                </p>
                <ResponsiveContainer width="100%" height={160}>
                  <BarChart data={deltaData} margin={{ top: 4, right: 8, bottom: 4, left: 0 }}>
                    <CartesianGrid strokeDasharray="3 3" stroke="hsl(var(--border))" />
                    <XAxis dataKey="name" tick={{ fontSize: 9, fill: "hsl(var(--muted-foreground))" }} axisLine={false} tickLine={false} />
                    <YAxis tick={{ fontSize: 9, fill: "hsl(var(--muted-foreground))" }} axisLine={false} tickLine={false} width={28} />
                    <ReferenceLine y={0} stroke="hsl(var(--border))" strokeWidth={2} />
                    <Tooltip
                      contentStyle={{ background: "hsl(var(--popover))", border: "1px solid hsl(var(--border))", borderRadius: "8px", fontSize: "11px" }}
                      formatter={(v: number) => [`${v > 0 ? "+" : ""}${v}%`]}
                    />
                    <Legend wrapperStyle={{ fontSize: "10px", paddingTop: "8px" }} />
                    <Bar dataKey="忠実度Δ" fill="#a78bfa" radius={[3, 3, 0, 0]} />
                    <Bar dataKey="関連性Δ" fill="#f59e0b" radius={[3, 3, 0, 0]} />
                  </BarChart>
                </ResponsiveContainer>
              </div>
            );
          })()}

          {/* クエリ別スコアチャート */}
          <div className="rounded-xl border border-border bg-card p-4">
            <p className="text-[10px] font-semibold text-muted-foreground uppercase tracking-wider mb-3">
              クエリ別スコア (%) — Plain vs Fiction
            </p>
            <ResponsiveContainer width="100%" height={240}>
              <BarChart data={chartData} margin={{ top: 4, right: 8, bottom: 4, left: 0 }}>
                <CartesianGrid strokeDasharray="3 3" stroke="hsl(var(--border))" />
                <XAxis
                  dataKey="name"
                  tick={{ fontSize: 9, fill: "hsl(var(--muted-foreground))" }}
                  axisLine={false}
                  tickLine={false}
                />
                <YAxis
                  domain={[0, 100]}
                  tick={{ fontSize: 9, fill: "hsl(var(--muted-foreground))" }}
                  axisLine={false}
                  tickLine={false}
                  width={28}
                />
                <Tooltip
                  contentStyle={{
                    background: "hsl(var(--popover))",
                    border: "1px solid hsl(var(--border))",
                    borderRadius: "8px",
                    fontSize: "11px",
                  }}
                  formatter={(v: number) => [`${v}%`]}
                />
                <Legend
                  wrapperStyle={{ fontSize: "10px", paddingTop: "8px" }}
                />
                <Bar dataKey="Plain 忠実度" fill="#60a5fa" radius={[3, 3, 0, 0]} />
                <Bar dataKey="Fiction 忠実度" fill="#a78bfa" radius={[3, 3, 0, 0]} />
                <Bar dataKey="Plain 関連性" fill="#34d399" radius={[3, 3, 0, 0]} />
                <Bar dataKey="Fiction 関連性" fill="#f59e0b" radius={[3, 3, 0, 0]} />
              </BarChart>
            </ResponsiveContainer>
          </div>

          {/* 詳細テーブル */}
          <div className="rounded-xl border border-border bg-card overflow-hidden">
            <table className="w-full text-[10px] font-mono">
              <thead className="bg-muted/40 border-b border-border">
                <tr>
                  <th className="text-left px-3 py-2 text-muted-foreground font-semibold">クエリ</th>
                  <th className="text-center px-2 py-2 text-blue-500 font-semibold">Plain 忠実</th>
                  <th className="text-center px-2 py-2 text-violet-500 font-semibold">Fiction 忠実</th>
                  <th className="text-center px-2 py-2 text-muted-foreground font-semibold">Δ忠実</th>
                  <th className="text-center px-2 py-2 text-blue-500 font-semibold">Plain 関連</th>
                  <th className="text-center px-2 py-2 text-violet-500 font-semibold">Fiction 関連</th>
                  <th className="text-center px-2 py-2 text-muted-foreground font-semibold">Δ関連</th>
                </tr>
              </thead>
              <tbody>
                {history.map((h, i) => (
                  <tr key={i} className="border-t border-border hover:bg-muted/20 transition-colors">
                    <td className="px-3 py-1.5 text-foreground truncate max-w-[140px]">{h.query}</td>
                    <td className="px-2 py-1.5 text-center text-foreground">{Math.round(h.plain_faithfulness * 100)}%</td>
                    <td className="px-2 py-1.5 text-center text-foreground">{Math.round(h.fiction_faithfulness * 100)}%</td>
                    <td className="px-2 py-1.5 text-center"><DeltaBadge value={h.faith_delta} /></td>
                    <td className="px-2 py-1.5 text-center text-foreground">{Math.round(h.plain_relevance * 100)}%</td>
                    <td className="px-2 py-1.5 text-center text-foreground">{Math.round(h.fiction_relevance * 100)}%</td>
                    <td className="px-2 py-1.5 text-center"><DeltaBadge value={h.rel_delta} /></td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </div>
      )}

      {history.length === 0 && !loading && !result && (
        <div className="rounded-xl border border-dashed border-border bg-muted/20 p-10 text-center">
          <FlaskConical size={28} className="mx-auto text-muted-foreground/50 mb-2" />
          <p className="text-sm text-muted-foreground mb-1">クエリを入力して評価を開始してください</p>
          <p className="text-[10px] font-mono text-muted-foreground/70">
            Rust がコンテキストを生成 → Claude が両条件で回答 → LLM-as-Judge がスコアリング
          </p>
        </div>
      )}
    </div>
  );
}
