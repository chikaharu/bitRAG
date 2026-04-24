import { useEffect } from "react";
import { useOperatorsData, getGroupColorClass, getGroupBgClass } from "@/lib/data";
import { Layout } from "@/components/layout";
import { Link } from "wouter";
import { ArrowRight, Activity, Zap, Layers, Fingerprint } from "lucide-react";
import { Skeleton } from "@/components/ui/skeleton";

export default function OverviewPage() {
  useEffect(() => {
    document.title = "Overview | bitRAG Operators";
  }, []);

  const { data, isLoading } = useOperatorsData();

  if (isLoading || !data) {
    return (
      <Layout>
        <div className="space-y-8">
          <Skeleton className="h-[200px] w-full bg-muted" />
          <div className="grid grid-cols-1 md:grid-cols-3 gap-6">
            <Skeleton className="h-[300px] bg-muted" />
            <Skeleton className="h-[300px] bg-muted" />
            <Skeleton className="h-[300px] bg-muted" />
          </div>
        </div>
      </Layout>
    );
  }

  const corporaKeys = ["law", "github_rust", "github_mixture"] as const;

  return (
    <Layout>
      <div className="space-y-12 animate-in fade-in duration-500">
        <section className="relative overflow-hidden rounded-xl border bg-card p-8 md:p-12">
          <div className="absolute top-0 right-0 p-12 opacity-5 pointer-events-none">
            <Activity className="w-64 h-64" />
          </div>
          <div className="relative z-10 max-w-3xl">
            <h1 className="text-4xl font-bold tracking-tight mb-4 text-foreground">
              Boolean Routing Operators Evaluation
            </h1>
            <p className="text-xl text-muted-foreground mb-8">
              Compare 10 boolean and popcount-based routing operators across 3 distinct text corpora to understand density dominance, operator equivalences, and degenerate routing behaviors.
            </p>
            <div className="flex flex-wrap gap-4">
              <Link href="/corpus/law" className="inline-flex items-center justify-center gap-2 rounded-md text-sm font-medium transition-colors focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-ring disabled:pointer-events-none disabled:opacity-50 bg-primary text-primary-foreground shadow hover:bg-primary/90 h-10 px-6 py-2">
                Explore Corpora
                <ArrowRight className="w-4 h-4" />
              </Link>
            </div>
          </div>
        </section>

        <section>
          <div className="flex items-center gap-2 mb-6">
            <Zap className="w-5 h-5 text-primary" />
            <h2 className="text-2xl font-bold">Top Operators by Majority Vote</h2>
          </div>
          
          <div className="grid grid-cols-1 md:grid-cols-3 gap-6">
            {corporaKeys.map((key, idx) => {
              const corpus = data.corpora[key];
              const topOps = Object.entries(corpus.majority)
                .sort((a, b) => b[1].pct - a[1].pct)
                .slice(0, 3);

              return (
                <Link key={key} href={`/corpus/${key.replace('_', '-')}`} className="block group">
                  <div className={`h-full rounded-xl border bg-card p-6 transition-all hover:border-primary/50 hover:bg-accent/10 animate-in slide-in-from-bottom-4 duration-500 fill-mode-both`} style={{ animationDelay: `${idx * 100}ms` }}>
                    <div className="mb-4">
                      <div className="text-xs uppercase tracking-wider text-muted-foreground mb-1 font-mono">Dataset</div>
                      <h3 className="text-lg font-semibold leading-tight line-clamp-1 group-hover:text-primary transition-colors">{corpus.meta.name}</h3>
                      <div className="text-xs text-muted-foreground mt-2 font-mono flex gap-3">
                        <span>{corpus.meta.n_docs} docs</span>
                        <span>{(corpus.meta.chars / 1000).toFixed(1)}k chars</span>
                      </div>
                    </div>
                    
                    <div className="space-y-3 mt-6">
                      {topOps.map(([op, info], rank) => (
                        <div key={op} className="flex items-center justify-between text-sm">
                          <div className="flex items-center gap-3">
                            <span className="text-muted-foreground font-mono tabular-data">{rank + 1}</span>
                            <span className={`font-mono font-medium ${getGroupColorClass(info.group)}`}>{op}</span>
                          </div>
                          <span className="font-mono tabular-data">{info.pct.toFixed(1)}%</span>
                        </div>
                      ))}
                    </div>
                  </div>
                </Link>
              );
            })}
          </div>
        </section>

        <div className="grid grid-cols-1 lg:grid-cols-3 gap-8">
          <section className="lg:col-span-2">
            <div className="flex items-center gap-2 mb-6">
              <Layers className="w-5 h-5 text-primary" />
              <h2 className="text-2xl font-bold">Global Heatmap</h2>
            </div>
            <div className="rounded-xl border bg-card overflow-x-auto">
              <table className="w-full text-sm text-left">
                <thead className="text-xs uppercase bg-muted/50 border-b font-mono">
                  <tr>
                    <th className="px-4 py-3">Operator</th>
                    {corporaKeys.map(k => (
                      <th key={k} className="px-4 py-3 text-right">{k.replace('github_', 'GH ')}</th>
                    ))}
                  </tr>
                </thead>
                <tbody className="divide-y">
                  {data.operators.map(op => {
                    const group = data.group_of[op];
                    return (
                      <tr key={op} className="hover:bg-muted/50 transition-colors">
                        <td className="px-4 py-3 font-mono font-medium flex items-center gap-2">
                          <div className={`w-2 h-2 rounded-full ${getGroupBgClass(group)}`} />
                          <span className={getGroupColorClass(group)}>{op}</span>
                        </td>
                        {corporaKeys.map(k => {
                          const pct = data.corpora[k].majority[op].pct;
                          // Simple heatmap coloring
                          const opacity = pct / 100;
                          return (
                            <td key={k} className="px-4 py-3 text-right font-mono tabular-data">
                              <div className="inline-flex items-center justify-end gap-2 w-full">
                                <div className="w-12 h-1.5 rounded bg-primary" style={{ opacity: Math.max(0.1, opacity) }} />
                                <span className="w-12">{pct.toFixed(1)}%</span>
                              </div>
                            </td>
                          );
                        })}
                      </tr>
                    );
                  })}
                </tbody>
              </table>
            </div>
          </section>

          <section>
            <div className="flex items-center gap-2 mb-6">
              <Fingerprint className="w-5 h-5 text-primary" />
              <h2 className="text-2xl font-bold">Equivalence Classes</h2>
            </div>
            <div className="rounded-xl border bg-card p-6">
              <div className="space-y-4">
                {Object.entries({
                  "GROUP_A": ["AND", "NAND", "NOT_Q"],
                  "GROUP_B": ["OR", "NOR"],
                  "GROUP_C": ["XOR", "XNOR"],
                  "TREE": ["OR_tree", "AND_tree"],
                  "UNIQUE": ["NOT_AND"]
                }).map(([group, ops]) => (
                  <div key={group} className="flex flex-col gap-2">
                    <div className="text-xs font-mono uppercase tracking-wider text-muted-foreground">{group}</div>
                    <div className="flex flex-wrap gap-2">
                      {ops.map(op => (
                        <div key={op} className={`px-2 py-1 rounded-md text-xs font-mono border ${getGroupColorClass(group as Group)} border-current/20 bg-current/10`}>
                          {op}
                        </div>
                      ))}
                    </div>
                  </div>
                ))}
              </div>
            </div>
          </section>
        </div>

      </div>
    </Layout>
  );
}
