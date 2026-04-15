import { useState, useMemo } from "react";
import { Search, Code2, ChevronRight, Hash } from "lucide-react";
import { searchRust, completeRust, RustSearchResult } from "@/lib/rustIndex";

type Mode = "search" | "complete";

const SEARCH_PRESETS = [
  "iterator filter map",
  "struct impl trait",
  "async await tokio",
  "Result Option error handling",
  "match enum pattern",
  "lifetime borrow",
  "Arc Mutex thread",
  "closure move fn",
];

const COMPLETE_PRESETS = [
  `fn process(items: Vec<i32>) -> Vec<i32> {
    items.iter()
        .filter(|&&x| x > 0)`,
  `impl fmt::Display for`,
  `match result {
    Ok(v) =>`,
  `async fn fetch`,
  `use std::collections::HashMap;
let mut map = HashMap::new();`,
];

function BitMatchViz({ queryBits, docBits }: { queryBits: Uint8Array; docBits: Uint8Array }) {
  const size = Math.min(queryBits.length, 64);
  return (
    <div className="flex flex-wrap gap-px mt-1.5">
      {Array.from({ length: size }, (_, i) => {
        const q = queryBits[i];
        const d = docBits[i];
        let cls = "w-2 h-2 rounded-[1px] ";
        if (q && d) cls += "bg-emerald-500";
        else if (q) cls += "bg-blue-400";
        else if (d) cls += "bg-muted-foreground/30";
        else cls += "bg-muted/30";
        return <div key={i} className={cls} title={`bit ${i}: q=${q} d=${d}`} />;
      })}
    </div>
  );
}

function CodeBlock({ code }: { code: string }) {
  const highlighted = useMemo(() => {
    // Simple syntax highlighting via regex replacements
    const keywords = /\b(fn|let|mut|struct|impl|trait|enum|match|use|pub|mod|async|await|return|if|else|while|for|in|loop|break|continue|const|static|type|where|self|Self|crate|super|extern|unsafe|move|ref|dyn|box|true|false|as|Box|Vec|Option|Result|Some|None|Ok|Err|String|str)\b/g;
    const types = /\b(i8|i16|i32|i64|i128|isize|u8|u16|u32|u64|u128|usize|f32|f64|bool|char|String)\b/g;
    const strings = /(\"[^\"]*\")/g;
    const numbers = /\b(\d[\d_]*(?:\.\d+)?(?:u8|u16|u32|u64|usize|i8|i16|i32|i64|isize|f32|f64)?)\b/g;
    const comments = /(\/\/[^\n]*)/g;
    const macros = /\b(\w+!)\s*(?=[(\[{])/g;
    const attrs = /(#\[[^\]]*\])/g;
    const lifetimes = /('(?:[a-z_]+)\b)/g;

    let result = code
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;");

    result = result
      .replace(comments, '<span class="text-muted-foreground/70 italic">$1</span>')
      .replace(attrs, '<span class="text-yellow-600 dark:text-yellow-400">$1</span>')
      .replace(strings, '<span class="text-emerald-600 dark:text-emerald-400">$1</span>')
      .replace(numbers, '<span class="text-blue-600 dark:text-blue-400">$1</span>')
      .replace(lifetimes, '<span class="text-orange-500 dark:text-orange-400">$1</span>')
      .replace(keywords, '<span class="text-violet-600 dark:text-violet-400 font-semibold">$1</span>')
      .replace(types, '<span class="text-cyan-600 dark:text-cyan-400">$1</span>')
      .replace(macros, '<span class="text-rose-600 dark:text-rose-400 font-semibold">$1</span>');

    return result;
  }, [code]);

  return (
    <pre className="text-[11px] leading-relaxed overflow-x-auto font-mono bg-[#1e1e2e] text-[#cdd6f4] rounded-md p-3 mt-2">
      <code dangerouslySetInnerHTML={{ __html: highlighted }} />
    </pre>
  );
}

function SnippetCard({ result, rank }: { result: RustSearchResult; rank: number }) {
  const [expanded, setExpanded] = useState(false);
  const pct = Math.round(result.score * 100);

  return (
    <div className="rounded-lg border border-border bg-card overflow-hidden">
      <div
        className="flex items-start gap-3 p-3 cursor-pointer hover:bg-muted/30 transition-colors"
        onClick={() => setExpanded(v => !v)}
      >
        {/* Rank badge */}
        <div className="flex-shrink-0 w-6 h-6 rounded-full bg-primary/10 text-primary flex items-center justify-center text-[10px] font-bold mt-0.5">
          {rank}
        </div>

        {/* Main info */}
        <div className="flex-1 min-w-0">
          <div className="flex items-center justify-between gap-2">
            <p className="text-xs font-semibold text-foreground truncate">{result.snippet.description}</p>
            <div className="flex items-center gap-1.5 flex-shrink-0">
              {/* Score bar */}
              <div className="relative w-16 h-1.5 bg-muted rounded-full overflow-hidden">
                <div
                  className="absolute inset-y-0 left-0 bg-primary rounded-full transition-all"
                  style={{ width: `${pct}%` }}
                />
              </div>
              <span className="font-mono text-[10px] text-muted-foreground">{pct}%</span>
              <ChevronRight
                size={12}
                className={`text-muted-foreground transition-transform ${expanded ? "rotate-90" : ""}`}
              />
            </div>
          </div>

          {/* Tags */}
          <div className="flex flex-wrap gap-1 mt-1">
            {result.snippet.tags.map(t => (
              <span key={t} className="text-[9px] font-mono px-1.5 py-0.5 rounded bg-muted text-muted-foreground">
                {t}
              </span>
            ))}
          </div>

          {/* Matched grams summary */}
          {result.matchedGrams.length > 0 && (
            <div className="flex items-center gap-1 mt-1">
              <Hash size={9} className="text-muted-foreground" />
              <p className="text-[9px] font-mono text-muted-foreground truncate">
                {result.matchedGrams.slice(0, 6).join(" · ")}
                {result.matchedGrams.length > 6 ? ` +${result.matchedGrams.length - 6}` : ""}
              </p>
            </div>
          )}
        </div>
      </div>

      {/* Expanded: code + bit viz */}
      {expanded && (
        <div className="border-t border-border px-3 pb-3">
          <CodeBlock code={result.snippet.code} />

          {/* Bit match visualization */}
          <div className="mt-2">
            <p className="text-[9px] font-mono text-muted-foreground mb-1">
              ビット一致可視化 (緑=一致 青=クエリのみ 暗=ドキュメントのみ)
            </p>
            <BitMatchViz queryBits={result.queryBits} docBits={result.docBits} />
          </div>

          {/* Matched gram tokens */}
          {result.matchedGrams.length > 0 && (
            <div className="mt-2">
              <p className="text-[9px] font-mono text-muted-foreground mb-1">一致トークン n-gram</p>
              <div className="flex flex-wrap gap-1">
                {result.matchedGrams.map((g, i) => (
                  <span key={i} className="text-[9px] font-mono px-1.5 py-0.5 rounded bg-emerald-100 dark:bg-emerald-900/30 text-emerald-700 dark:text-emerald-300">
                    {g}
                  </span>
                ))}
              </div>
            </div>
          )}
        </div>
      )}
    </div>
  );
}

export default function RustCodePage() {
  const [mode, setMode] = useState<Mode>("search");
  const [searchQuery, setSearchQuery] = useState("iterator filter map collect");
  const [codeFragment, setCodeFragment] = useState(`fn process(items: &[i32]) -> Vec<i32> {
    items.iter()
        .filter(|&&x|`);
  const [topK, setTopK] = useState(6);

  const results = useMemo(() => {
    if (mode === "search") {
      if (!searchQuery.trim()) return [];
      return searchRust(searchQuery, topK);
    } else {
      if (!codeFragment.trim()) return [];
      return completeRust(codeFragment, topK);
    }
  }, [mode, searchQuery, codeFragment, topK]);

  return (
    <div className="max-w-7xl mx-auto px-4 py-6 space-y-6">

      {/* Mode selector + controls */}
      <div className="flex flex-col sm:flex-row gap-3 items-start sm:items-center">
        <div className="flex items-center rounded-lg border border-border overflow-hidden text-[11px] font-medium">
          <button
            onClick={() => setMode("search")}
            data-testid="rust-tab-search"
            className={`flex items-center gap-1.5 px-3 py-1.5 transition-colors ${
              mode === "search"
                ? "bg-primary text-primary-foreground"
                : "text-muted-foreground hover:text-foreground"
            }`}
          >
            <Search size={11} />
            検索モード
          </button>
          <button
            onClick={() => setMode("complete")}
            data-testid="rust-tab-complete"
            className={`flex items-center gap-1.5 px-3 py-1.5 transition-colors ${
              mode === "complete"
                ? "bg-orange-500 text-white"
                : "text-muted-foreground hover:text-foreground"
            }`}
          >
            <Code2 size={11} />
            補完モード
          </button>
        </div>

        {/* Top-K slider */}
        <div className="flex items-center gap-2 ml-auto">
          <label className="text-[10px] text-muted-foreground font-mono">Top-K:</label>
          <input
            type="range" min={3} max={12} step={1} value={topK}
            onChange={e => setTopK(+e.target.value)}
            className="w-20 h-1.5 rounded-full cursor-pointer"
            style={{ accentColor: "hsl(var(--primary))" }}
          />
          <span className="text-[10px] font-mono text-foreground w-4">{topK}</span>
        </div>
      </div>

      <div className="grid grid-cols-1 lg:grid-cols-3 gap-6">

        {/* LEFT: Input */}
        <div className="lg:col-span-1 space-y-4">

          {mode === "search" ? (
            <div className="space-y-3">
              <p className="text-xs font-semibold text-muted-foreground uppercase tracking-wider">
                キーワード検索
              </p>
              <input
                type="text"
                value={searchQuery}
                onChange={e => setSearchQuery(e.target.value)}
                placeholder="例: iterator filter map"
                data-testid="rust-search-input"
                className="w-full rounded-lg border border-input bg-card px-3 py-2 text-sm font-mono placeholder:text-muted-foreground focus:outline-none focus:ring-2 focus:ring-ring transition-shadow"
              />
              <div className="space-y-1.5">
                <p className="text-[10px] text-muted-foreground uppercase tracking-wider">プリセット</p>
                <div className="grid grid-cols-1 gap-1">
                  {SEARCH_PRESETS.map(p => (
                    <button
                      key={p}
                      onClick={() => setSearchQuery(p)}
                      className="text-[10px] font-mono px-2 py-1.5 rounded-md bg-muted/60 hover:bg-muted text-muted-foreground hover:text-foreground transition-colors text-left truncate"
                    >
                      {p}
                    </button>
                  ))}
                </div>
              </div>
            </div>
          ) : (
            <div className="space-y-3">
              <p className="text-xs font-semibold text-muted-foreground uppercase tracking-wider">
                コード断片を入力
              </p>
              <textarea
                value={codeFragment}
                onChange={e => setCodeFragment(e.target.value)}
                placeholder="Rustコードの断片を貼り付け..."
                data-testid="rust-complete-input"
                rows={8}
                className="w-full rounded-lg border border-input bg-[#1e1e2e] text-[#cdd6f4] px-3 py-2 text-[11px] font-mono placeholder:text-muted-foreground focus:outline-none focus:ring-2 focus:ring-ring transition-shadow resize-none leading-relaxed"
              />
              <div className="space-y-1.5">
                <p className="text-[10px] text-muted-foreground uppercase tracking-wider">プリセット断片</p>
                <div className="grid grid-cols-1 gap-1">
                  {COMPLETE_PRESETS.map((p, i) => (
                    <button
                      key={i}
                      onClick={() => setCodeFragment(p)}
                      className="text-[10px] font-mono px-2 py-1.5 rounded-md bg-muted/60 hover:bg-muted text-muted-foreground hover:text-foreground transition-colors text-left truncate"
                    >
                      {p.split("\n")[0].slice(0, 40)}…
                    </button>
                  ))}
                </div>
              </div>
            </div>
          )}

          {/* Stats */}
          <div className="rounded-lg border border-border bg-card p-3 space-y-1.5">
            <p className="text-[10px] font-semibold text-muted-foreground uppercase tracking-wider">インデックス情報</p>
            <div className="space-y-1">
              {[
                ["コーパスサイズ", "62 スニペット"],
                ["ビットベクトル幅", "128 bit"],
                ["n-gram サイズ", "1, 2, 3"],
                ["類似度", "Jaccard + Cosine"],
              ].map(([k, v]) => (
                <div key={k} className="flex items-center justify-between text-[10px] font-mono">
                  <span className="text-muted-foreground">{k}</span>
                  <span className="text-foreground">{v}</span>
                </div>
              ))}
            </div>
          </div>
        </div>

        {/* RIGHT: Results */}
        <div className="lg:col-span-2 space-y-3">
          <div className="flex items-center justify-between">
            <p className="text-xs font-semibold text-muted-foreground uppercase tracking-wider">
              {mode === "search" ? "検索結果" : "類似パターン"}
            </p>
            {results.length > 0 && (
              <span className="text-[10px] font-mono text-muted-foreground">{results.length} 件</span>
            )}
          </div>

          {results.length === 0 ? (
            <div className="rounded-lg border border-dashed border-border bg-muted/20 p-8 text-center">
              <Code2 size={24} className="mx-auto text-muted-foreground/50 mb-2" />
              <p className="text-sm text-muted-foreground">
                {mode === "search"
                  ? "キーワードを入力して検索してください"
                  : "コード断片を入力して類似パターンを探してください"}
              </p>
            </div>
          ) : (
            <div className="space-y-2">
              {results.map((r, i) => (
                <SnippetCard key={r.snippet.id} result={r} rank={i + 1} />
              ))}
            </div>
          )}
        </div>
      </div>
    </div>
  );
}
