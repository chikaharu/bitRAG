import {
  BarChart,
  Bar,
  XAxis,
  YAxis,
  CartesianGrid,
  Tooltip,
  Legend,
  Cell,
  ResponsiveContainer,
  ReferenceLine,
} from "recharts";

const MAJORITY_VOTE: {
  op: string;
  score: string;
  direction: string;
  routing: string;
  law: number;
  rust: number;
  mixture: number;
  group: "A" | "B" | "C";
}[] = [
  { op: "NAND",    score: "pop(~(Q&S))",  direction: "min", routing: "flat scan",      law: 100.0, rust: 100.0, mixture: 100.0, group: "A" },
  { op: "NOT_Q",   score: "pop(Q&~S)",    direction: "min", routing: "flat scan",      law: 100.0, rust: 100.0, mixture: 100.0, group: "A" },
  { op: "AND",     score: "pop(Q&S)",     direction: "max", routing: "AND-tree greedy",law:  56.2, rust:  56.2, mixture:  62.5, group: "B" },
  { op: "OR",      score: "pop(Q|S)",     direction: "min", routing: "OR-tree greedy", law:  12.5, rust:  12.5, mixture:  12.5, group: "C" },
  { op: "XOR",     score: "pop(Q^S)",     direction: "min", routing: "flat scan",      law:  12.5, rust:  12.5, mixture:  12.5, group: "C" },
  { op: "XNOR",   score: "pop(~(Q^S))",  direction: "max", routing: "flat scan",      law:  12.5, rust:  12.5, mixture:  12.5, group: "C" },
  { op: "NOR",     score: "pop(~(Q|S))", direction: "max", routing: "flat scan",      law:  12.5, rust:  12.5, mixture:  12.5, group: "C" },
  { op: "NOT_AND", score: "pop(~Q&S)",   direction: "max", routing: "flat scan",      law:  12.5, rust:  12.5, mixture:  12.5, group: "C" },
];

const PER_OFFSET: {
  op: string;
  routing: string;
  law: number;
  rust: number;
  mixture: number;
  group: "A" | "B" | "C";
}[] = [
  { op: "NAND",    routing: "flat scan",      law:  97.3, rust: 100.0, mixture: 100.0, group: "A" },
  { op: "NOT_Q",   routing: "flat scan",      law:  97.3, rust: 100.0, mixture: 100.0, group: "A" },
  { op: "AND",     routing: "AND-tree greedy",law:  53.6, rust:  55.4, mixture:  65.2, group: "B" },
  { op: "OR",      routing: "OR-tree greedy", law:  12.5, rust:  12.5, mixture:  12.5, group: "C" },
  { op: "XOR",     routing: "flat scan",      law:  12.5, rust:  12.5, mixture:  12.5, group: "C" },
  { op: "XNOR",   routing: "flat scan",      law:  12.5, rust:  12.5, mixture:  12.5, group: "C" },
  { op: "NOR",     routing: "flat scan",      law:  12.5, rust:  12.5, mixture:  12.5, group: "C" },
  { op: "NOT_AND", routing: "flat scan",      law:  12.5, rust:   8.9, mixture:  12.5, group: "C" },
];

const HYPOTHESES: { hyp: string; result: "✓ 確認" | "✗ 否定"; detail: string }[] = [
  { hyp: "XOR は AND と相補的な失敗パターン", result: "✓ 確認", detail: "Hamming 近傍 ≠ overlap 近傍" },
  { hyp: "XNOR は AND とほぼ同等",            result: "✗ 否定", detail: "XNOR は XOR (flat) と等価 = 12.5%" },
  { hyp: "NOR は法律コーパスで機能しない",    result: "✓ 確認", detail: "全コーパスで同様 = 普遍的失敗" },
  { hyp: "NOT_AND は文体的補語として機能する",result: "✗ 否定", detail: "12.5% 以下" },
  { hyp: "AND-tree greedy = AND flat scan",   result: "✗ 否定", detail: "Tree greedy 56〜62%、flat scan 100%" },
  { hyp: "NAND/NOT_Q は AND flat と等価",     result: "✓ 確認", detail: "全コーパスで 100%" },
];

const GROUP_COLOR: Record<"A" | "B" | "C", { bar: string; badge: string; label: string }> = {
  A: { bar: "#22c55e", badge: "bg-emerald-100 text-emerald-700 dark:bg-emerald-900/40 dark:text-emerald-300", label: "100%" },
  B: { bar: "#f59e0b", badge: "bg-amber-100 text-amber-700 dark:bg-amber-900/40 dark:text-amber-300",   label: "56〜62%" },
  C: { bar: "#ef4444", badge: "bg-red-100 text-red-700 dark:bg-red-900/40 dark:text-red-300",           label: "~12.5%" },
};

const CORPUS_COLOR = {
  law:     "#818cf8",
  rust:    "#f97316",
  mixture: "#06b6d4",
};

function GroupBadge({ group }: { group: "A" | "B" | "C" }) {
  const g = GROUP_COLOR[group];
  return (
    <span className={`inline-block rounded-full px-1.5 py-0.5 text-[9px] font-bold ${g.badge}`}>
      G-{group}
    </span>
  );
}

function pct(v: number) {
  return v === 100 ? "100%" : v.toFixed(1) + "%";
}

function Cell100({ v }: { v: number }) {
  const isFull = v === 100;
  const isRand = v <= 12.5;
  return (
    <td
      className={`py-1.5 px-2 font-mono text-[11px] text-center ${
        isFull ? "text-emerald-600 dark:text-emerald-400 font-bold" :
        isRand ? "text-red-500 dark:text-red-400" :
        "text-amber-600 dark:text-amber-400 font-semibold"
      }`}
    >
      {pct(v)}
    </td>
  );
}

export default function E161Page() {
  const barData = MAJORITY_VOTE.map((r) => ({
    op: r.op,
    法律: r.law,
    GitHubRust: r.rust,
    混合: r.mixture,
    group: r.group,
  }));

  return (
    <div className="max-w-5xl mx-auto px-4 py-6 space-y-6">
      {/* Header */}
      <div className="space-y-1">
        <div className="flex items-center gap-2">
          <div className="flex h-6 w-6 items-center justify-center rounded bg-primary text-primary-foreground text-[10px] font-bold">
            161
          </div>
          <h2 className="text-sm font-bold text-foreground">
            E161: 全論理演算子ルーティング比較 — 3コーパス統合結果
          </h2>
        </div>
        <p className="text-[10px] text-muted-foreground font-mono">
          8演算子 × 3コーパス 多数決一致率 (≥4/7)｜NSEG=8, K=7, クエリ数=16/コーパス
        </p>
      </div>

      {/* Group summary cards */}
      <div className="grid grid-cols-1 sm:grid-cols-3 gap-3">
        <div className="rounded-xl border-2 border-emerald-200 dark:border-emerald-800 bg-emerald-50/40 dark:bg-emerald-900/10 p-3 space-y-1">
          <p className="text-[9px] font-bold text-emerald-600 dark:text-emerald-400 uppercase tracking-wide">グループ A — flat scan 100%</p>
          <p className="text-[13px] font-bold text-foreground font-mono">NAND, NOT_Q</p>
          <p className="text-[10px] text-muted-foreground">AND flat と数学的等価。全コーパス 100%。</p>
        </div>
        <div className="rounded-xl border-2 border-amber-200 dark:border-amber-800 bg-amber-50/40 dark:bg-amber-900/10 p-3 space-y-1">
          <p className="text-[9px] font-bold text-amber-600 dark:text-amber-400 uppercase tracking-wide">グループ B — tree greedy 56〜62%</p>
          <p className="text-[13px] font-bold text-foreground font-mono">AND</p>
          <p className="text-[10px] text-muted-foreground">スコア関数は同一だが tree の greedy 降下で精度低下。</p>
        </div>
        <div className="rounded-xl border-2 border-red-200 dark:border-red-800 bg-red-50/40 dark:bg-red-900/10 p-3 space-y-1">
          <p className="text-[9px] font-bold text-red-600 dark:text-red-400 uppercase tracking-wide">グループ C — ほぼランダム</p>
          <p className="text-[13px] font-bold text-foreground font-mono">OR, XOR, XNOR, NOR, NOT_AND</p>
          <p className="text-[10px] text-muted-foreground">n-gram overlap と相関しない基準。~12.5%。</p>
        </div>
      </div>

      {/* Bar Chart */}
      <div className="rounded-xl border border-border bg-card p-4 space-y-3">
        <p className="text-[11px] font-bold text-foreground">多数決一致率 — 演算子 × コーパス比較チャート</p>
        <p className="text-[10px] text-muted-foreground">各バーはコーパスごとの多数決一致率 (%). 破線 = ランダムベースライン 12.5%</p>
        <ResponsiveContainer width="100%" height={260}>
          <BarChart
            data={barData}
            margin={{ top: 8, right: 8, left: 0, bottom: 4 }}
            barCategoryGap="20%"
            barGap={2}
          >
            <CartesianGrid strokeDasharray="3 3" stroke="currentColor" strokeOpacity={0.1} />
            <XAxis
              dataKey="op"
              tick={{ fontSize: 10, fontFamily: "monospace" }}
              axisLine={{ stroke: "currentColor", strokeOpacity: 0.2 }}
              tickLine={false}
            />
            <YAxis
              domain={[0, 100]}
              tickFormatter={(v) => `${v}%`}
              tick={{ fontSize: 9 }}
              axisLine={false}
              tickLine={false}
              width={36}
            />
            <Tooltip
              formatter={(val: number, name: string) => [`${val.toFixed(1)}%`, name]}
              contentStyle={{ fontSize: 11, fontFamily: "monospace" }}
            />
            <Legend wrapperStyle={{ fontSize: 10 }} />
            <ReferenceLine y={12.5} stroke="#ef4444" strokeDasharray="4 3" strokeOpacity={0.6} label={{ value: "Random 12.5%", position: "right", fontSize: 9, fill: "#ef4444" }} />
            <Bar dataKey="法律" fill={CORPUS_COLOR.law} radius={[2, 2, 0, 0]}>
              {barData.map((entry, idx) => (
                <Cell key={idx} fill={GROUP_COLOR[entry.group].bar} fillOpacity={0.85} />
              ))}
            </Bar>
            <Bar dataKey="GitHubRust" fill={CORPUS_COLOR.rust} radius={[2, 2, 0, 0]} />
            <Bar dataKey="混合" fill={CORPUS_COLOR.mixture} radius={[2, 2, 0, 0]} />
          </BarChart>
        </ResponsiveContainer>
        <p className="text-[9px] text-muted-foreground italic">
          ※ 法律バーの色はグループ分類を示す (緑=A, 橙=B, 赤=C)。GitHubRust・混合バーは凡例色。
        </p>
      </div>

      {/* Majority vote table */}
      <div className="rounded-xl border border-border bg-card overflow-hidden">
        <div className="px-4 py-3 border-b border-border">
          <p className="text-[11px] font-bold text-foreground">8演算子 × 3コーパス 多数決一致率 (≥4/7)</p>
        </div>
        <div className="overflow-x-auto">
          <table className="w-full text-[11px] border-collapse">
            <thead>
              <tr className="border-b border-border bg-muted/30">
                <th className="text-left py-2 px-3 font-semibold text-muted-foreground">演算子</th>
                <th className="text-left py-2 px-3 font-semibold text-muted-foreground font-mono">スコア式</th>
                <th className="text-center py-2 px-3 font-semibold text-muted-foreground">方向</th>
                <th className="text-left py-2 px-3 font-semibold text-muted-foreground">ルーティング</th>
                <th className="text-center py-2 px-2 font-semibold text-muted-foreground">法律</th>
                <th className="text-center py-2 px-2 font-semibold text-muted-foreground">GitHubRust</th>
                <th className="text-center py-2 px-2 font-semibold text-muted-foreground">混合</th>
                <th className="text-center py-2 px-2 font-semibold text-muted-foreground">Group</th>
              </tr>
            </thead>
            <tbody>
              {MAJORITY_VOTE.map((row, i) => (
                <tr key={row.op} className={`border-b border-border/50 ${i % 2 === 0 ? "" : "bg-muted/10"} hover:bg-muted/20 transition-colors`}>
                  <td className="py-1.5 px-3 font-mono font-bold text-foreground">{row.op}</td>
                  <td className="py-1.5 px-3 font-mono text-primary text-[10px]">{row.score}</td>
                  <td className="py-1.5 px-3 text-center font-mono text-muted-foreground">{row.direction}</td>
                  <td className="py-1.5 px-3 text-muted-foreground text-[10px]">{row.routing}</td>
                  <Cell100 v={row.law} />
                  <Cell100 v={row.rust} />
                  <Cell100 v={row.mixture} />
                  <td className="py-1.5 px-2 text-center">
                    <GroupBadge group={row.group} />
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      </div>

      {/* Per-offset average table */}
      <div className="rounded-xl border border-border bg-card overflow-hidden">
        <div className="px-4 py-3 border-b border-border">
          <p className="text-[11px] font-bold text-foreground">per-offset 平均一致率</p>
        </div>
        <div className="overflow-x-auto">
          <table className="w-full text-[11px] border-collapse">
            <thead>
              <tr className="border-b border-border bg-muted/30">
                <th className="text-left py-2 px-3 font-semibold text-muted-foreground">演算子</th>
                <th className="text-left py-2 px-3 font-semibold text-muted-foreground">ルーティング</th>
                <th className="text-center py-2 px-2 font-semibold text-muted-foreground">法律 平均%</th>
                <th className="text-center py-2 px-2 font-semibold text-muted-foreground">GitHubRust 平均%</th>
                <th className="text-center py-2 px-2 font-semibold text-muted-foreground">混合 平均%</th>
                <th className="text-center py-2 px-2 font-semibold text-muted-foreground">Group</th>
              </tr>
            </thead>
            <tbody>
              {PER_OFFSET.map((row, i) => (
                <tr key={row.op} className={`border-b border-border/50 ${i % 2 === 0 ? "" : "bg-muted/10"} hover:bg-muted/20 transition-colors`}>
                  <td className="py-1.5 px-3 font-mono font-bold text-foreground">{row.op}</td>
                  <td className="py-1.5 px-3 text-muted-foreground text-[10px]">{row.routing}</td>
                  <Cell100 v={row.law} />
                  <Cell100 v={row.rust} />
                  <Cell100 v={row.mixture} />
                  <td className="py-1.5 px-2 text-center">
                    <GroupBadge group={row.group} />
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      </div>

      {/* Key finding */}
      <div className="rounded-xl border-2 border-primary/30 bg-primary/5 p-4 space-y-2">
        <p className="text-[11px] font-bold text-primary">主要発見: AND-tree greedy ≠ AND flat scan</p>
        <p className="text-[11px] text-foreground leading-relaxed">
          NAND/NOT_Q (flat scan) が全コーパスで <strong>100%</strong> を達成する一方、AND (AND-tree greedy) は
          <strong>56〜62%</strong> にとどまる。同一スコア関数を持ちながら木のgreedy降下が
          suboptimal近似になるためで、この発見は E155 の設計判断
          (<code className="font-mono text-[10px]">best_leaf_and</code> = flat scan) を事後的に正当化する。
        </p>
      </div>

      {/* Hypothesis verification table */}
      <div className="rounded-xl border border-border bg-card overflow-hidden">
        <div className="px-4 py-3 border-b border-border">
          <p className="text-[11px] font-bold text-foreground">仮説検証サマリー</p>
        </div>
        <div className="overflow-x-auto">
          <table className="w-full text-[11px] border-collapse">
            <thead>
              <tr className="border-b border-border bg-muted/30">
                <th className="text-left py-2 px-3 font-semibold text-muted-foreground">仮説</th>
                <th className="text-center py-2 px-3 font-semibold text-muted-foreground">結果</th>
                <th className="text-left py-2 px-3 font-semibold text-muted-foreground">詳細</th>
              </tr>
            </thead>
            <tbody>
              {HYPOTHESES.map((row, i) => (
                <tr key={i} className={`border-b border-border/50 ${i % 2 === 0 ? "" : "bg-muted/10"}`}>
                  <td className="py-1.5 px-3 text-foreground">{row.hyp}</td>
                  <td className={`py-1.5 px-3 text-center font-bold ${row.result.startsWith("✓") ? "text-emerald-600 dark:text-emerald-400" : "text-red-500 dark:text-red-400"}`}>
                    {row.result}
                  </td>
                  <td className="py-1.5 px-3 text-muted-foreground text-[10px]">{row.detail}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      </div>

      {/* Footer */}
      <div className="rounded-xl border border-border bg-muted/20 p-4">
        <p className="text-[10px] font-mono text-muted-foreground">
          データソース:{" "}
          <code>experiment-161-github-rust/RESULTS_COMBINED.md</code> ·{" "}
          <code>experiment-161-law/results/out.txt</code> ·{" "}
          <code>experiment-161-github-mixture/results/out.txt</code>
        </p>
      </div>
    </div>
  );
}
