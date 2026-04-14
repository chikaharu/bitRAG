import { useState, useMemo } from "react";
import { Search, CheckCircle, XCircle, Clock, ChevronDown, ChevronUp } from "lucide-react";
import { EXPERIMENTS, RAW_EXPERIMENTS, decodeEntry, type ExpEntry } from "@/data/experimentCorpus";

// ── n-gram ベース検索 (bigram + trigram) ───────────────────────────────
function ngrams(text: string, n: number): Set<string> {
  const s = new Set<string>();
  for (let i = 0; i <= text.length - n; i++) s.add(text.slice(i, i + n));
  return s;
}

function gramSet(text: string): Set<string> {
  const s = new Set<string>();
  for (const g of ngrams(text, 2)) s.add(g);
  for (const g of ngrams(text, 3)) s.add(g);
  return s;
}

function jaccardScore(a: Set<string>, b: Set<string>): number {
  let inter = 0;
  for (const g of a) if (b.has(g)) inter++;
  const union = a.size + b.size - inter;
  return union === 0 ? 0 : inter / union;
}

function searchExperiments(query: string): Array<{ entry: ExpEntry; score: number }> {
  const qg = gramSet(query);
  return EXPERIMENTS.map(entry => ({
    entry,
    score: jaccardScore(qg, gramSet(entry.raw)),
  }))
    .filter(r => r.score > 0)
    .sort((a, b) => b.score - a.score);
}

// ── デコーダーカード ───────────────────────────────────────────────────
const VERDICT_STYLES: Record<ExpEntry["verdict"], { icon: React.ReactNode; cls: string; label: string }> = {
  採択:  { icon: <CheckCircle size={12} />, cls: "text-emerald-600 bg-emerald-50 dark:bg-emerald-950 dark:text-emerald-400 border-emerald-200 dark:border-emerald-800", label: "採択" },
  棄却:  { icon: <XCircle size={12} />,    cls: "text-rose-600 bg-rose-50 dark:bg-rose-950 dark:text-rose-400 border-rose-200 dark:border-rose-800",       label: "棄却" },
  保留:  { icon: <Clock size={12} />,      cls: "text-amber-600 bg-amber-50 dark:bg-amber-950 dark:text-amber-400 border-amber-200 dark:border-amber-800",    label: "保留" },
  "採択△": { icon: <CheckCircle size={12} />, cls: "text-teal-600 bg-teal-50 dark:bg-teal-950 dark:text-teal-400 border-teal-200 dark:border-teal-800", label: "採択△" },
};

function VerdictBadge({ verdict }: { verdict: ExpEntry["verdict"] }) {
  const st = VERDICT_STYLES[verdict] ?? VERDICT_STYLES["保留"];
  return (
    <span className={`inline-flex items-center gap-1 px-1.5 py-0.5 rounded border text-[10px] font-semibold ${st.cls}`}>
      {st.icon}{st.label}
    </span>
  );
}

function RawLine({ raw }: { raw: string }) {
  const [open, setOpen] = useState(false);
  return (
    <div className="mt-2">
      <button
        onClick={() => setOpen(o => !o)}
        className="flex items-center gap-1 text-[9px] text-muted-foreground hover:text-foreground font-mono transition-colors"
      >
        {open ? <ChevronUp size={10} /> : <ChevronDown size={10} />}
        RAW
      </button>
      {open && (
        <pre className="mt-1 text-[9px] font-mono bg-muted/50 rounded px-2 py-1.5 overflow-x-auto whitespace-pre-wrap break-all text-muted-foreground leading-relaxed">
          {raw}
        </pre>
      )}
    </div>
  );
}

function ExpCard({ entry, score }: { entry: ExpEntry; score?: number }) {
  return (
    <div className="rounded-lg border border-border bg-card p-3 space-y-2 hover:border-primary/40 transition-colors">
      {/* ヘッダー */}
      <div className="flex items-center justify-between gap-2 flex-wrap">
        <div className="flex items-center gap-2">
          <span className="font-mono text-[10px] text-muted-foreground font-bold">{entry.id}</span>
          <span className="text-xs font-semibold text-foreground">{entry.title}</span>
        </div>
        <div className="flex items-center gap-1.5">
          {score !== undefined && score > 0 && (
            <span className="text-[9px] font-mono text-muted-foreground">{(score * 100).toFixed(1)}%</span>
          )}
          <VerdictBadge verdict={entry.verdict} />
        </div>
      </div>

      {/* フィールド */}
      <dl className="grid grid-cols-[3rem_1fr] gap-x-2 gap-y-1 text-[11px]">
        <dt className="text-muted-foreground font-mono text-right text-[10px] pt-0.5">仮説</dt>
        <dd className="text-foreground leading-snug">{entry.hypothesis}</dd>

        <dt className="text-muted-foreground font-mono text-right text-[10px] pt-0.5">結果</dt>
        <dd className="font-mono text-[10px] text-primary leading-snug">{entry.result}</dd>

        <dt className="text-muted-foreground font-mono text-right text-[10px] pt-0.5">考察</dt>
        <dd className="text-muted-foreground leading-snug">{entry.analysis}</dd>
      </dl>

      <RawLine raw={entry.raw} />
    </div>
  );
}

// ── メインページ ──────────────────────────────────────────────────────
export default function ExperimentsPage() {
  const [query, setQuery] = useState("");

  const results = useMemo(() => {
    const q = query.trim();
    if (!q) return EXPERIMENTS.map(e => ({ entry: e, score: 0 }));
    return searchExperiments(q);
  }, [query]);

  const stats = useMemo(() => {
    const adopted = EXPERIMENTS.filter(e => e.verdict.startsWith("採択")).length;
    const rejected = EXPERIMENTS.filter(e => e.verdict === "棄却").length;
    const pending = EXPERIMENTS.filter(e => e.verdict === "保留").length;
    return { adopted, rejected, pending, total: EXPERIMENTS.length };
  }, []);

  return (
    <div className="max-w-3xl mx-auto px-4 py-6 space-y-5">
      {/* ヘッダー */}
      <div className="space-y-1">
        <div className="flex items-center justify-between flex-wrap gap-2">
          <h2 className="text-sm font-bold text-foreground">実験ログ</h2>
          <div className="flex items-center gap-2 text-[10px] font-mono">
            <span className="text-emerald-600">{stats.adopted}採択</span>
            <span className="text-rose-500">{stats.rejected}棄却</span>
            <span className="text-amber-500">{stats.pending}保留</span>
            <span className="text-muted-foreground">/ {stats.total}件</span>
          </div>
        </div>
        <p className="text-[10px] text-muted-foreground font-mono">
          bitRAGフォーマット — E番号|タイトル|仮説|結果|考察|採否
        </p>
      </div>

      {/* 検索 */}
      <div className="relative">
        <Search size={13} className="absolute left-3 top-1/2 -translate-y-1/2 text-muted-foreground" />
        <input
          type="text"
          value={query}
          onChange={e => setQuery(e.target.value)}
          placeholder="n-gram検索: 例) 相転移  IDF  xcorr  OOV"
          className="w-full pl-8 pr-3 py-2 text-xs rounded-lg border border-border bg-background focus:outline-none focus:border-primary/60 font-mono placeholder:text-muted-foreground/60"
        />
        {query && (
          <button
            onClick={() => setQuery("")}
            className="absolute right-3 top-1/2 -translate-y-1/2 text-muted-foreground hover:text-foreground text-[10px]"
          >
            ✕
          </button>
        )}
      </div>

      {/* 結果カウント */}
      {query && (
        <p className="text-[10px] text-muted-foreground font-mono">
          {results.length > 0
            ? `${results.length}件マッチ (n-gram類似度順)`
            : "マッチなし — クエリを変えてください"}
        </p>
      )}

      {/* カードリスト */}
      <div className="space-y-3">
        {results.map(({ entry, score }) => (
          <ExpCard key={entry.id} entry={entry} score={score} />
        ))}
      </div>

      {/* フォーマット説明 */}
      <details className="rounded-lg border border-border">
        <summary className="px-3 py-2 text-[10px] font-mono text-muted-foreground cursor-pointer hover:text-foreground select-none">
          bitRAGフォーマット仕様
        </summary>
        <div className="px-3 pb-3 space-y-2">
          <pre className="text-[9px] font-mono bg-muted/50 rounded p-2 overflow-x-auto whitespace-pre-wrap text-muted-foreground leading-relaxed">
{`E番号|タイトル|仮説:...|結果:...|考察:...|採否

フィールド:
  E番号   実験識別子 (E11〜E24)
  タイトル 実験の短タイトル
  仮説    検証した仮説 (仮説: プレフィックス)
  結果    主要数値・メトリクス (結果: プレフィックス)
  考察    メカニズムの解釈 (考察: プレフィックス)
  採否    採択 / 棄却 / 保留 / 採択△

例:
  E21|shift+popcount高速化|仮説:trailing_zeros走査でBTreeSet比高速|結果:19.7×速度向上 誤差1.6e-9|考察:u64配列とビット走査がキャッシュ効率でBTreeSetを圧倒|採択

検索:
  bigram + trigram による Jaccard 類似度
  クエリ → n-gram集合 → 全エントリと比較 → 降順ランキング`}
          </pre>
          <div className="space-y-1">
            <p className="text-[9px] text-muted-foreground font-mono font-bold">全RAWエントリ ({RAW_EXPERIMENTS.length}件)</p>
            {RAW_EXPERIMENTS.map((raw, i) => (
              <pre key={i} className="text-[8.5px] font-mono text-muted-foreground/70 leading-relaxed whitespace-pre-wrap break-all">
                {raw}
              </pre>
            ))}
          </div>
        </div>
      </details>
    </div>
  );
}
