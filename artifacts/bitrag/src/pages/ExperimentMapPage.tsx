import { useMemo, useState } from "react";
import { Map, FlaskConical, X, FileText, AlertCircle, Sigma } from "lucide-react";
import {
  EXPERIMENTS,
  FAMILIES,
  CORPUS_LABEL,
  CORPUS_COLOR,
  type Corpus,
  type Experiment,
} from "@/data/experiments";

type CorpusFilter = Corpus | "all";
type StatusFilter = "all" | "measured" | "pending" | "analytical";

const STATUS_LABEL: Record<Experiment["status"], string> = {
  measured:   "実測",
  pending:    "未実行",
  analytical: "解析",
};

const STATUS_BADGE: Record<Experiment["status"], string> = {
  measured:
    "bg-emerald-100 text-emerald-700 dark:bg-emerald-900/40 dark:text-emerald-300",
  pending:
    "bg-amber-100 text-amber-700 dark:bg-amber-900/40 dark:text-amber-300",
  analytical:
    "bg-violet-100 text-violet-700 dark:bg-violet-900/40 dark:text-violet-300",
};

function pctClass(v: number | null): string {
  if (v == null) return "text-muted-foreground";
  if (v >= 95) return "text-emerald-600 dark:text-emerald-400";
  if (v >= 80) return "text-amber-600 dark:text-amber-400";
  return "text-red-600 dark:text-red-400";
}

function fmtPct(v: number | null): string {
  return v == null ? "—" : `${v.toFixed(1)}%`;
}

function ExperimentCard({
  exp,
  onOpen,
}: {
  exp: Experiment;
  onOpen: (e: Experiment) => void;
}) {
  return (
    <button
      onClick={() => onOpen(exp)}
      data-testid={`exp-card-${exp.id}`}
      className="text-left rounded-lg border border-border bg-card hover:border-primary/60 hover:shadow-md transition-all p-4 space-y-2"
    >
      <div className="flex items-start justify-between gap-2">
        <div className="flex items-center gap-2 min-w-0">
          <span
            className="inline-block h-2.5 w-2.5 rounded-full shrink-0"
            style={{ backgroundColor: CORPUS_COLOR[exp.corpus] }}
            aria-hidden
          />
          <span className="font-mono text-[10px] font-bold text-foreground">
            {exp.family}
          </span>
          <span className="text-[10px] text-muted-foreground truncate">
            {CORPUS_LABEL[exp.corpus]}
          </span>
        </div>
        <span
          className={`text-[9px] font-bold px-1.5 py-0.5 rounded-full whitespace-nowrap ${STATUS_BADGE[exp.status]}`}
        >
          {STATUS_LABEL[exp.status]}
        </span>
      </div>

      <h3 className="text-sm font-semibold text-foreground leading-snug line-clamp-2">
        {exp.title}
      </h3>

      <p className="text-[11px] text-muted-foreground font-mono truncate">
        {exp.method}
      </p>

      <div className="flex items-center gap-3 pt-1">
        <div className="text-[10px]">
          <span className="text-muted-foreground">OR </span>
          <span className={`font-mono font-bold ${pctClass(exp.bestOR)}`}>
            {fmtPct(exp.bestOR)}
          </span>
        </div>
        <div className="text-[10px]">
          <span className="text-muted-foreground">AND </span>
          <span className={`font-mono font-bold ${pctClass(exp.bestAND)}`}>
            {fmtPct(exp.bestAND)}
          </span>
        </div>
      </div>

      <p className="text-[11px] text-foreground/80 leading-relaxed line-clamp-3 pt-1 border-t border-border/60">
        {exp.keyFinding}
      </p>
    </button>
  );
}

function ExperimentDetail({
  exp,
  onClose,
}: {
  exp: Experiment;
  onClose: () => void;
}) {
  return (
    <div
      className="fixed inset-0 z-50 flex items-start sm:items-center justify-center bg-black/50 backdrop-blur-sm p-4"
      onClick={onClose}
      data-testid="exp-detail-backdrop"
    >
      <div
        className="bg-background border border-border rounded-xl max-w-3xl w-full max-h-[90vh] overflow-y-auto shadow-2xl"
        onClick={e => e.stopPropagation()}
        data-testid={`exp-detail-${exp.id}`}
      >
        {/* header */}
        <div className="sticky top-0 z-10 bg-background/95 backdrop-blur-sm border-b border-border px-5 py-3 flex items-start justify-between gap-4">
          <div className="space-y-1 min-w-0">
            <div className="flex items-center gap-2">
              <span className="font-mono text-xs font-bold text-foreground">
                {exp.family}
              </span>
              <span
                className="inline-block h-2 w-2 rounded-full"
                style={{ backgroundColor: CORPUS_COLOR[exp.corpus] }}
              />
              <span className="text-xs text-muted-foreground">
                {CORPUS_LABEL[exp.corpus]}
              </span>
              <span
                className={`text-[9px] font-bold px-1.5 py-0.5 rounded-full ${STATUS_BADGE[exp.status]}`}
              >
                {STATUS_LABEL[exp.status]}
              </span>
            </div>
            <h2 className="text-base font-bold text-foreground leading-tight">
              {exp.title}
            </h2>
            <p className="text-[11px] text-muted-foreground font-mono">
              {exp.method}
            </p>
          </div>
          <button
            onClick={onClose}
            data-testid="exp-detail-close"
            className="p-1.5 rounded-md hover:bg-muted text-muted-foreground transition-colors shrink-0"
            aria-label="閉じる"
          >
            <X size={16} />
          </button>
        </div>

        <div className="p-5 space-y-5">
          {/* Best */}
          <div className="grid grid-cols-2 gap-3">
            <div className="rounded-lg border border-border p-3">
              <p className="text-[10px] uppercase tracking-wider text-muted-foreground font-semibold">
                Best OR
              </p>
              <p className={`text-2xl font-bold font-mono ${pctClass(exp.bestOR)}`}>
                {fmtPct(exp.bestOR)}
              </p>
            </div>
            <div className="rounded-lg border border-border p-3">
              <p className="text-[10px] uppercase tracking-wider text-muted-foreground font-semibold">
                Best AND
              </p>
              <p className={`text-2xl font-bold font-mono ${pctClass(exp.bestAND)}`}>
                {fmtPct(exp.bestAND)}
              </p>
            </div>
          </div>

          {/* Key finding */}
          <div className="rounded-lg border border-primary/30 bg-primary/5 p-3 flex gap-2">
            <Sigma size={14} className="text-primary shrink-0 mt-0.5" />
            <p className="text-[12px] text-foreground leading-relaxed">
              {exp.keyFinding}
            </p>
          </div>

          {/* Params */}
          <div>
            <h4 className="text-[10px] uppercase tracking-wider text-muted-foreground font-semibold mb-2">
              実験設定
            </h4>
            <div className="grid grid-cols-1 sm:grid-cols-2 gap-x-4 gap-y-1.5 rounded-lg border border-border bg-muted/30 p-3">
              {exp.params.map(p => (
                <div
                  key={p.label}
                  className="flex justify-between text-[11px] font-mono gap-2"
                >
                  <span className="text-muted-foreground shrink-0">{p.label}</span>
                  <span className="text-foreground text-right truncate">
                    {p.value}
                  </span>
                </div>
              ))}
            </div>
          </div>

          {/* Tables */}
          {exp.tables.length === 0 ? (
            <div className="flex items-center gap-2 rounded-lg border border-amber-300/50 bg-amber-50 dark:bg-amber-950/20 p-3 text-[11px] text-amber-800 dark:text-amber-300">
              <AlertCircle size={14} />
              <span>結果テーブルなし (実験未実行)。</span>
            </div>
          ) : (
            exp.tables.map((tbl, ti) => (
              <div key={ti}>
                {tbl.caption && (
                  <h4 className="text-[10px] uppercase tracking-wider text-muted-foreground font-semibold mb-2">
                    {tbl.caption}
                  </h4>
                )}
                <div className="overflow-x-auto rounded-lg border border-border">
                  <table className="w-full text-[11px] font-mono">
                    <thead className="bg-muted/50">
                      <tr>
                        {tbl.headers.map((h, hi) => (
                          <th
                            key={hi}
                            className="px-2.5 py-1.5 text-left font-semibold text-muted-foreground whitespace-nowrap"
                          >
                            {h}
                          </th>
                        ))}
                      </tr>
                    </thead>
                    <tbody>
                      {tbl.rows.map((row, ri) => (
                        <tr
                          key={ri}
                          className="border-t border-border hover:bg-muted/30"
                        >
                          {row.map((cell, ci) => (
                            <td
                              key={ci}
                              className="px-2.5 py-1.5 text-foreground whitespace-nowrap"
                            >
                              {String(cell)}
                            </td>
                          ))}
                        </tr>
                      ))}
                    </tbody>
                  </table>
                </div>
              </div>
            ))
          )}

          {/* Notes */}
          {exp.notes && (
            <div className="rounded-lg border border-border bg-muted/20 p-3">
              <p className="text-[11px] text-muted-foreground leading-relaxed">
                <span className="font-semibold text-foreground">注: </span>
                {exp.notes}
              </p>
            </div>
          )}

          {/* README link */}
          <div className="flex items-center gap-2 text-[11px] text-muted-foreground border-t border-border pt-3">
            <FileText size={12} />
            <span className="font-mono">{exp.readmePath}README.md</span>
          </div>
        </div>
      </div>
    </div>
  );
}

export default function ExperimentMapPage() {
  const [corpus, setCorpus] = useState<CorpusFilter>("all");
  const [status, setStatus] = useState<StatusFilter>("all");
  const [family, setFamily] = useState<string>("all");
  const [query, setQuery] = useState("");
  const [active, setActive] = useState<Experiment | null>(null);

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    return EXPERIMENTS.filter(e => {
      if (corpus !== "all" && e.corpus !== corpus) return false;
      if (status !== "all" && e.status !== status) return false;
      if (family !== "all" && e.family !== family) return false;
      if (!q) return true;
      return (
        e.id.toLowerCase().includes(q) ||
        e.title.toLowerCase().includes(q) ||
        e.method.toLowerCase().includes(q) ||
        e.keyFinding.toLowerCase().includes(q)
      );
    });
  }, [corpus, status, family, query]);

  const counts = useMemo(() => {
    return {
      total: EXPERIMENTS.length,
      shown: filtered.length,
      measured: EXPERIMENTS.filter(e => e.status === "measured").length,
      pending: EXPERIMENTS.filter(e => e.status === "pending").length,
    };
  }, [filtered]);

  return (
    <div className="max-w-7xl mx-auto px-4 py-6 space-y-5">
      {/* Header */}
      <div className="flex items-start justify-between gap-4 flex-wrap">
        <div className="flex items-center gap-3">
          <Map size={20} className="text-primary" />
          <div>
            <h2 className="text-base font-bold text-foreground">実験マップ</h2>
            <p className="text-[11px] text-muted-foreground">
              E152〜E161 の実測結果ブラウザ ({counts.shown}/{counts.total} 件表示
              · 実測 {counts.measured} 件 · 未実行 {counts.pending} 件)
            </p>
          </div>
        </div>
      </div>

      {/* Filters */}
      <div className="rounded-lg border border-border bg-card p-3 space-y-3">
        <div className="flex flex-wrap items-center gap-2">
          <span className="text-[10px] font-semibold uppercase tracking-wider text-muted-foreground">
            コーパス
          </span>
          {(["all", "law", "rust", "mixture"] as CorpusFilter[]).map(c => (
            <button
              key={c}
              onClick={() => setCorpus(c)}
              data-testid={`filter-corpus-${c}`}
              className={`text-[10px] font-mono px-2 py-1 rounded border transition-colors flex items-center gap-1.5 ${
                corpus === c
                  ? "bg-primary text-primary-foreground border-primary"
                  : "bg-background text-muted-foreground border-border hover:text-foreground"
              }`}
            >
              {c !== "all" && (
                <span
                  className="inline-block h-2 w-2 rounded-full"
                  style={{ backgroundColor: CORPUS_COLOR[c as Corpus] }}
                />
              )}
              {c === "all" ? "all" : CORPUS_LABEL[c as Corpus]}
            </button>
          ))}
        </div>

        <div className="flex flex-wrap items-center gap-2">
          <span className="text-[10px] font-semibold uppercase tracking-wider text-muted-foreground">
            状態
          </span>
          {(["all", "measured", "pending", "analytical"] as StatusFilter[]).map(
            s => (
              <button
                key={s}
                onClick={() => setStatus(s)}
                data-testid={`filter-status-${s}`}
                className={`text-[10px] font-mono px-2 py-1 rounded border transition-colors ${
                  status === s
                    ? "bg-primary text-primary-foreground border-primary"
                    : "bg-background text-muted-foreground border-border hover:text-foreground"
                }`}
              >
                {s === "all" ? "all" : STATUS_LABEL[s as Experiment["status"]]}
              </button>
            ),
          )}
        </div>

        <div className="flex flex-wrap items-center gap-2">
          <span className="text-[10px] font-semibold uppercase tracking-wider text-muted-foreground">
            実験
          </span>
          <button
            onClick={() => setFamily("all")}
            data-testid="filter-family-all"
            className={`text-[10px] font-mono px-2 py-1 rounded border transition-colors ${
              family === "all"
                ? "bg-primary text-primary-foreground border-primary"
                : "bg-background text-muted-foreground border-border hover:text-foreground"
            }`}
          >
            all
          </button>
          {FAMILIES.map(f => (
            <button
              key={f}
              onClick={() => setFamily(f)}
              data-testid={`filter-family-${f}`}
              className={`text-[10px] font-mono px-2 py-1 rounded border transition-colors ${
                family === f
                  ? "bg-primary text-primary-foreground border-primary"
                  : "bg-background text-muted-foreground border-border hover:text-foreground"
              }`}
            >
              {f}
            </button>
          ))}
        </div>

        <div>
          <input
            type="text"
            value={query}
            onChange={e => setQuery(e.target.value)}
            placeholder="検索: 演算子、コーパス、所見..."
            data-testid="filter-search"
            className="w-full text-xs rounded border border-input bg-background px-3 py-1.5 focus:outline-none focus:ring-2 focus:ring-ring"
          />
        </div>
      </div>

      {/* Grid */}
      {filtered.length === 0 ? (
        <div className="text-center py-12 text-muted-foreground">
          <FlaskConical
            size={32}
            className="mx-auto text-muted-foreground/40 mb-3"
          />
          <p className="text-sm">該当する実験がありません</p>
        </div>
      ) : (
        <div
          className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-3 gap-3"
          data-testid="exp-grid"
        >
          {filtered.map(exp => (
            <ExperimentCard key={exp.id} exp={exp} onOpen={setActive} />
          ))}
        </div>
      )}

      {active && (
        <ExperimentDetail exp={active} onClose={() => setActive(null)} />
      )}
    </div>
  );
}
