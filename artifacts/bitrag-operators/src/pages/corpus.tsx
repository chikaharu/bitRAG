import { useEffect, useState } from "react";
import { useLocation, useParams } from "wouter";
import { useOperatorsData, getGroupColorClass, getGroupBgClass, Op } from "@/lib/data";
import { Layout } from "@/components/layout";
import { Skeleton } from "@/components/ui/skeleton";
import { Tabs, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { BookOpen, AlertCircle, CheckCircle2 } from "lucide-react";
import {
  BarChart,
  Bar,
  XAxis,
  YAxis,
  CartesianGrid,
  Tooltip,
  ResponsiveContainer,
  LineChart,
  Line,
  Legend,
  ReferenceLine
} from "recharts";
import { Collapsible, CollapsibleContent, CollapsibleTrigger } from "@/components/ui/collapsible";
import { ChevronDown } from "lucide-react";

export default function CorpusPage() {
  const [location, setLocation] = useLocation();
  const params = useParams<{ slug: string }>();
  const slug = params?.slug || "law";

  const { data, isLoading } = useOperatorsData();

  useEffect(() => {
    document.title = `Corpus: ${slug} | bitRAG Operators`;
  }, [slug]);

  if (isLoading || !data) {
    return (
      <Layout>
        <div className="space-y-8">
          <Skeleton className="h-[40px] w-[300px] bg-muted" />
          <Skeleton className="h-[300px] w-full bg-muted" />
        </div>
      </Layout>
    );
  }

  // Handle slug to key mapping
  const corpusKey = slug.replace("-", "_") as keyof typeof data.corpora;
  const corpus = data.corpora[corpusKey];

  if (!corpus) {
    return (
      <Layout>
        <div className="text-center py-12">
          <h2 className="text-2xl font-bold">Corpus not found</h2>
          <p className="text-muted-foreground mt-2">The requested corpus '{slug}' does not exist.</p>
        </div>
      </Layout>
    );
  }

  // Chart data preps
  const majorityChartData = data.operators.map(op => ({
    name: op,
    pct: corpus.majority[op].pct,
    group: data.group_of[op]
  })).sort((a, b) => b.pct - a.pct);

  const offsetChartData = corpus.per_offset.map(row => ({
    name: row.offset,
    ...row.pct
  }));

  const CustomTooltip = ({ active, payload, label }: any) => {
    if (active && payload && payload.length) {
      return (
        <div className="bg-popover border border-border p-3 rounded-md shadow-md text-sm font-mono">
          <p className="font-bold mb-2 border-b border-border pb-1">{label}</p>
          {payload.sort((a: any, b: any) => b.value - a.value).map((entry: any, index: number) => (
            <div key={`item-${index}`} className="flex items-center justify-between gap-4">
              <span style={{ color: entry.color }}>{entry.name}</span>
              <span className="tabular-data">{Number(entry.value).toFixed(1)}%</span>
            </div>
          ))}
        </div>
      );
    }
    return null;
  };

  return (
    <Layout>
      <div className="space-y-8 animate-in fade-in duration-500">
        <div className="flex flex-col md:flex-row items-start md:items-center justify-between gap-4">
          <div>
            <div className="flex items-center gap-2 mb-2">
              <BookOpen className="w-5 h-5 text-primary" />
              <h1 className="text-3xl font-bold tracking-tight">Corpus Detail</h1>
            </div>
            <div className="flex items-center gap-4 text-sm text-muted-foreground font-mono">
              <span className="bg-muted px-2 py-1 rounded">{corpus.meta.n_docs} docs</span>
              <span className="bg-muted px-2 py-1 rounded">{(corpus.meta.chars / 1000).toFixed(1)}k chars</span>
            </div>
          </div>

          <Tabs 
            value={slug} 
            onValueChange={(val) => setLocation(`/corpus/${val}`)}
            className="w-full md:w-auto"
          >
            <TabsList className="w-full grid grid-cols-3 bg-muted/50 p-1">
              <TabsTrigger value="law" className="text-xs">Law</TabsTrigger>
              <TabsTrigger value="github-rust" className="text-xs">GitHub Rust</TabsTrigger>
              <TabsTrigger value="github-mixture" className="text-xs">GH Mixture</TabsTrigger>
            </TabsList>
          </Tabs>
        </div>

        <div className="grid grid-cols-1 lg:grid-cols-3 gap-8">
          <div className="lg:col-span-2 space-y-8">
            <section className="rounded-xl border bg-card p-6">
              <h2 className="text-lg font-semibold mb-4 border-b border-border pb-2">Per-Offset Hit Rate (7 offsets × 10 ops)</h2>
              
              <div className="overflow-x-auto mb-6">
                <table className="w-full text-sm text-left font-mono">
                  <thead className="text-xs uppercase bg-muted/30 border-b">
                    <tr>
                      <th className="px-3 py-2 sticky left-0 bg-card z-10 border-r">Offset</th>
                      {data.operators.map(op => (
                        <th key={op} className={`px-3 py-2 text-right ${getGroupColorClass(data.group_of[op])}`}>
                          {op}
                        </th>
                      ))}
                    </tr>
                  </thead>
                  <tbody className="divide-y">
                    {corpus.per_offset.map((row, i) => (
                      <tr key={row.offset} className={i % 2 === 0 ? "bg-card" : "bg-muted/10"}>
                        <td className="px-3 py-2 font-medium sticky left-0 bg-card border-r z-10">{row.offset}</td>
                        {data.operators.map(op => (
                          <td key={op} className="px-3 py-2 text-right tabular-data">
                            {row.pct[op].toFixed(1)}%
                          </td>
                        ))}
                      </tr>
                    ))}
                    <tr className="bg-primary/5 border-t-2 border-primary/20">
                      <td className="px-3 py-2 font-bold sticky left-0 bg-card border-r z-10">AVG</td>
                      {data.operators.map(op => (
                        <td key={op} className="px-3 py-2 text-right font-bold tabular-data text-primary">
                          {corpus.avg_per_op[op].toFixed(1)}%
                        </td>
                      ))}
                    </tr>
                  </tbody>
                </table>
              </div>

              <div className="h-[300px] w-full mt-8">
                <ResponsiveContainer width="100%" height="100%">
                  <LineChart data={offsetChartData} margin={{ top: 5, right: 20, left: -20, bottom: 0 }}>
                    <CartesianGrid strokeDasharray="3 3" stroke="hsl(var(--border))" vertical={false} />
                    <XAxis dataKey="name" stroke="hsl(var(--muted-foreground))" fontSize={12} tickLine={false} axisLine={false} />
                    <YAxis stroke="hsl(var(--muted-foreground))" fontSize={12} tickLine={false} axisLine={false} domain={[0, 100]} />
                    <Tooltip content={<CustomTooltip />} />
                    
                    {data.operators.map((op, i) => {
                      const group = data.group_of[op];
                      // we want to use the CSS variable directly but recharts needs a valid color string.
                      // Since we're using hsl, we need to extract the raw hsl value or use a fallback.
                      // For simplicity, we'll map the group to a static color just for the chart lines, 
                      // or rely on CSS variables if supported by recharts (which it often is).
                      let color = `hsl(var(--group-${group.toLowerCase().replace('_', '-')}))`;
                      
                      return (
                        <Line 
                          key={op} 
                          type="monotone" 
                          dataKey={op} 
                          stroke={color} 
                          strokeWidth={2}
                          dot={{ r: 3, fill: color, strokeWidth: 0 }}
                          activeDot={{ r: 5, strokeWidth: 0 }}
                        />
                      );
                    })}
                  </LineChart>
                </ResponsiveContainer>
              </div>
            </section>

            <section className="rounded-xl border bg-card p-6">
              <h2 className="text-lg font-semibold mb-4 border-b border-border pb-2">Queries ({corpus.queries.length})</h2>
              
              <div className="space-y-2">
                {corpus.queries.map((q, i) => {
                  const row = corpus.per_query.find(r => r.src_pos === q.src_pos);
                  if (!row) return null;
                  
                  return (
                    <Collapsible key={q.src_pos} className="border rounded-md bg-muted/10">
                      <CollapsibleTrigger className="flex items-center justify-between w-full p-3 hover:bg-muted/30 transition-colors">
                        <div className="flex items-center gap-3 text-sm">
                          <span className="font-mono text-muted-foreground w-16 text-left">{q.tag}</span>
                          <span className="font-mono text-xs bg-muted px-1.5 py-0.5 rounded text-muted-foreground w-20 text-center">{q.src_pos}</span>
                          <span className="truncate max-w-[200px] md:max-w-[400px] text-left">{q.text}</span>
                        </div>
                        <div className="flex items-center gap-3">
                          <div className="flex gap-0.5">
                            {row.hits.split('').map((h, j) => (
                              <span key={j} className={`text-xs w-3 h-3 inline-flex items-center justify-center ${h === '✓' ? 'text-primary' : 'text-muted-foreground/30'}`}>
                                {h === '✓' ? '●' : '○'}
                              </span>
                            ))}
                          </div>
                          <ChevronDown className="w-4 h-4 text-muted-foreground" />
                        </div>
                      </CollapsibleTrigger>
                      <CollapsibleContent className="p-3 border-t bg-card text-sm font-mono overflow-x-auto">
                        <table className="w-full text-left">
                          <thead>
                            <tr className="text-xs text-muted-foreground border-b border-border">
                              <th className="pb-1 font-normal">Operator</th>
                              <th className="pb-1 font-normal text-right">Hit Count (0-7)</th>
                              <th className="pb-1 font-normal text-center">Status</th>
                            </tr>
                          </thead>
                          <tbody className="divide-y divide-border/50">
                            {data.operators.map((op, j) => {
                              const isHit = row.hits[j] === '✓';
                              const count = row.counts[op as Op] || 0;
                              return (
                                <tr key={op} className="hover:bg-muted/20">
                                  <td className={`py-1 ${getGroupColorClass(data.group_of[op])}`}>{op}</td>
                                  <td className="py-1 text-right tabular-data">{count}</td>
                                  <td className="py-1 text-center">
                                    {isHit ? (
                                      <span className="inline-flex text-primary"><CheckCircle2 className="w-4 h-4" /></span>
                                    ) : (
                                      <span className="inline-flex text-muted-foreground/30">—</span>
                                    )}
                                  </td>
                                </tr>
                              );
                            })}
                          </tbody>
                        </table>
                      </CollapsibleContent>
                    </Collapsible>
                  );
                })}
              </div>
            </section>
          </div>

          <div className="space-y-8">
            <section className="rounded-xl border bg-card p-6">
              <h2 className="text-lg font-semibold mb-4 border-b border-border pb-2">Majority Vote %</h2>
              <div className="h-[300px] w-full">
                <ResponsiveContainer width="100%" height="100%">
                  <BarChart data={majorityChartData} layout="vertical" margin={{ top: 0, right: 20, left: 30, bottom: 0 }}>
                    <CartesianGrid strokeDasharray="3 3" stroke="hsl(var(--border))" horizontal={true} vertical={false} />
                    <XAxis type="number" stroke="hsl(var(--muted-foreground))" fontSize={12} tickLine={false} axisLine={false} domain={[0, 100]} />
                    <YAxis dataKey="name" type="category" stroke="hsl(var(--muted-foreground))" fontSize={11} tickLine={false} axisLine={false} width={70} />
                    <Tooltip 
                      cursor={{fill: 'hsl(var(--muted))', opacity: 0.2}}
                      content={({ active, payload }) => {
                        if (active && payload && payload.length) {
                          const data = payload[0].payload;
                          return (
                            <div className="bg-popover border border-border p-2 rounded-md shadow-md text-sm font-mono">
                              <p className="font-bold mb-1">{data.name}</p>
                              <p>Majority: <span className="tabular-data text-primary">{data.pct.toFixed(1)}%</span></p>
                              <p className="text-xs text-muted-foreground mt-1">{data.group}</p>
                            </div>
                          );
                        }
                        return null;
                      }}
                    />
                    <Bar dataKey="pct" radius={[0, 4, 4, 0]}>
                      {majorityChartData.map((entry, index) => (
                        <cell key={`cell-${index}`} fill={`hsl(var(--group-${entry.group.toLowerCase().replace('_', '-')}))`} />
                      ))}
                    </Bar>
                  </BarChart>
                </ResponsiveContainer>
              </div>
            </section>

            <section className="rounded-xl border bg-card p-6">
              <h2 className="text-lg font-semibold mb-4 border-b border-border pb-2">Equivalence Checks</h2>
              <div className="space-y-3">
                {Object.entries(corpus.equiv).map(([check, info]) => {
                  const isMatch = info.match;
                  return (
                    <div key={check} className="flex flex-col p-3 rounded-lg border bg-muted/10">
                      <div className="flex items-center justify-between mb-1">
                        <span className="font-mono text-sm">{check.replace(/_eq_/g, ' = ')}</span>
                        {isMatch ? (
                          <span className="flex items-center gap-1 text-xs text-primary font-medium bg-primary/10 px-2 py-0.5 rounded">
                            <CheckCircle2 className="w-3 h-3" /> PASS
                          </span>
                        ) : (
                          <span className="flex items-center gap-1 text-xs text-destructive font-medium bg-destructive/10 px-2 py-0.5 rounded">
                            <AlertCircle className="w-3 h-3" /> FAIL
                          </span>
                        )}
                      </div>
                      <div className="text-xs text-muted-foreground">{info.note}</div>
                    </div>
                  );
                })}
              </div>
            </section>
          </div>
        </div>
      </div>
    </Layout>
  );
}
