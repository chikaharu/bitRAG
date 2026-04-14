import type { ScoredFragment } from "@/lib/corpus";
import { idfScore } from "@/lib/corpus";

interface Props {
  results: ScoredFragment[];
  tagSet: Set<string>;
}

export function ScorePanel({ results, tagSet }: Props) {
  const maxScore = Math.max(...results.map(r => r.score), 0.001);

  return (
    <div className="space-y-3" data-testid="score-panel">
      <div className="flex items-center gap-2">
        <span className="text-xs font-semibold uppercase tracking-wider text-muted-foreground">Top-k スコアリング</span>
        <span className="text-[10px] font-mono bg-muted px-1.5 py-0.5 rounded text-muted-foreground">IDF重み付き</span>
      </div>

      {/* IDF weight legend */}
      {tagSet.size > 0 && (
        <div className="bg-muted/40 rounded-lg p-2 space-y-1">
          <p className="text-[10px] font-semibold text-muted-foreground mb-1.5">アクティブタグのIDF重み</p>
          <div className="flex flex-wrap gap-1.5">
            {Array.from(tagSet).slice(0, 12).map(tag => {
              const idf = idfScore(tag);
              const maxIdf = 4;
              const pct = Math.min(idf / maxIdf, 1);
              return (
                <span
                  key={tag}
                  className="inline-flex items-center gap-1 px-1.5 py-0.5 rounded text-[10px] font-mono bg-card border border-border"
                  data-testid={`idf-tag-${tag}`}
                >
                  <span>{tag}</span>
                  <span
                    className="inline-block h-1.5 rounded-full bg-indigo-400"
                    style={{ width: `${Math.max(pct * 24, 4)}px` }}
                  />
                  <span className="text-muted-foreground">{idf.toFixed(2)}</span>
                </span>
              );
            })}
          </div>
        </div>
      )}

      {/* Fragment scores */}
      {results.length === 0 ? (
        <div className="text-center py-8 text-muted-foreground text-sm">
          <p>マッチするフラグメントがありません</p>
          <p className="text-xs mt-1">コンセプトを入力して演算を実行してください</p>
        </div>
      ) : (
        <div className="space-y-2">
          {results.map((r, i) => (
            <div
              key={r.fragment.id}
              className="rounded-lg border border-border bg-card p-2.5 space-y-1.5"
              data-testid={`score-item-${r.fragment.id}`}
            >
              <div className="flex items-start justify-between gap-2">
                <div className="flex items-center gap-1.5">
                  <span className={`
                    inline-flex h-5 w-5 items-center justify-center rounded-full text-[10px] font-bold
                    ${i === 0 ? "bg-yellow-400 text-yellow-900" :
                      i === 1 ? "bg-slate-300 text-slate-700" :
                      i === 2 ? "bg-amber-600/80 text-amber-100" :
                      "bg-muted text-muted-foreground"}
                  `}>
                    {i + 1}
                  </span>
                  <span className="text-[10px] font-mono text-muted-foreground">{r.fragment.id}</span>
                </div>
                <span className="font-mono text-xs text-indigo-600 dark:text-indigo-400 font-semibold whitespace-nowrap">
                  {r.score.toFixed(3)}
                </span>
              </div>

              {/* Score bar */}
              <div className="h-1 bg-muted rounded-full overflow-hidden">
                <div
                  className="h-full rounded-full bg-gradient-to-r from-indigo-500 to-purple-500 score-bar"
                  style={{ width: `${(r.score / maxScore) * 100}%` }}
                />
              </div>

              {/* Fragment text */}
              <p className="text-jp text-xs text-foreground leading-relaxed line-clamp-2">
                {r.fragment.text}
              </p>

              {/* Matched tags */}
              <div className="flex flex-wrap gap-1">
                {r.matchedTags.map(t => (
                  <span key={t} className="inline-flex items-center px-1.5 py-0.5 rounded-full text-[10px] bg-indigo-100 text-indigo-700 dark:bg-indigo-900/40 dark:text-indigo-300">
                    {t}
                  </span>
                ))}
              </div>
            </div>
          ))}
        </div>
      )}
    </div>
  );
}
