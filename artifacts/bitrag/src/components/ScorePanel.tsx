import type { ScoredFragment } from "@/lib/corpus";
import { gramIdfScore } from "@/lib/corpus";

interface Props {
  results: ScoredFragment[];
  tagSet: Set<string>;
}

export function ScorePanel({ results, tagSet }: Props) {
  const maxScore = Math.max(...results.map(r => r.score), 0.001);

  // IDF凡例: アクティブgramのうち上位8件（IDF降順）
  const topGramsForLegend = Array.from(tagSet)
    .map(g => ({ g, idf: gramIdfScore(g) }))
    .sort((a, b) => b.idf - a.idf)
    .slice(0, 8);

  // IDF最大値（バーのスケール）
  const maxIdf = Math.max(...topGramsForLegend.map(x => x.idf), 1);

  return (
    <div className="space-y-3" data-testid="score-panel">
      <div className="flex items-center gap-2">
        <span className="text-xs font-semibold uppercase tracking-wider text-muted-foreground">Top-k スコアリング</span>
        <span className="text-[10px] font-mono bg-muted px-1.5 py-0.5 rounded text-muted-foreground">n-gram IDF重み</span>
      </div>

      {/* IDF重み凡例（上位gram） */}
      {topGramsForLegend.length > 0 && (
        <div className="bg-muted/40 rounded-lg p-2 space-y-1">
          <p className="text-[10px] font-semibold text-muted-foreground mb-1.5">
            アクティブgram の IDF重み（上位{topGramsForLegend.length}件）
          </p>
          <div className="flex flex-wrap gap-1.5">
            {topGramsForLegend.map(({ g, idf }) => {
              const pct = Math.min(idf / maxIdf, 1);
              return (
                <span
                  key={g}
                  className="inline-flex items-center gap-1 px-1.5 py-0.5 rounded text-[10px] font-mono bg-card border border-border"
                  data-testid={`idf-tag-${g}`}
                >
                  <span>{g}</span>
                  <span
                    className="inline-block h-1.5 rounded-full bg-indigo-400"
                    style={{ width: `${Math.max(pct * 28, 4)}px` }}
                  />
                  <span className="text-muted-foreground">{idf.toFixed(2)}</span>
                </span>
              );
            })}
          </div>
        </div>
      )}

      {/* Fragment スコア一覧 */}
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

              {/* スコアバー */}
              <div className="h-1 bg-muted rounded-full overflow-hidden">
                <div
                  className="h-full rounded-full bg-gradient-to-r from-indigo-500 to-purple-500 score-bar"
                  style={{ width: `${(r.score / maxScore) * 100}%` }}
                />
              </div>

              {/* フラグメントテキスト */}
              <p className="text-jp text-xs text-foreground leading-relaxed line-clamp-2">
                {r.fragment.text}
              </p>

              {/* マッチgramチップ（IDF降順 top-5） */}
              {r.matchedTags.length > 0 && (
                <div className="flex flex-wrap gap-1">
                  {r.matchedTags.map(g => (
                    <span
                      key={g}
                      className="inline-flex items-center gap-0.5 px-1.5 py-0.5 rounded-full text-[10px] font-mono bg-indigo-100 text-indigo-700 dark:bg-indigo-900/40 dark:text-indigo-300"
                    >
                      {g}
                      <span className="opacity-50">{gramIdfScore(g).toFixed(1)}</span>
                    </span>
                  ))}
                </div>
              )}

              {/* セマンティックタグ（コーパス由来） */}
              {r.fragment.tags.length > 0 && (
                <div className="flex flex-wrap gap-1">
                  {r.fragment.tags.map(t => (
                    <span
                      key={t}
                      className="inline-flex items-center px-1.5 py-0.5 rounded text-[9px] bg-slate-100 text-slate-500 dark:bg-slate-800 dark:text-slate-400"
                    >
                      {t}
                    </span>
                  ))}
                </div>
              )}
            </div>
          ))}
        </div>
      )}
    </div>
  );
}
