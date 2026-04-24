import { useEffect } from "react";
import { Layout } from "@/components/layout";
import { useSweepsData } from "@/lib/data";
import { Skeleton } from "@/components/ui/skeleton";
import { Binary, TrendingDown } from "lucide-react";
import {
  LineChart,
  Line,
  BarChart,
  Bar,
  XAxis,
  YAxis,
  CartesianGrid,
  Tooltip,
  Legend,
  ResponsiveContainer,
  Cell
} from "recharts";

export default function XorSweepPage() {
  useEffect(() => {
    document.title = "XOR Sweep Analysis | bitRAG Operators";
  }, []);

  const { data, isLoading } = useSweepsData();

  if (isLoading || !data) {
    return (
      <Layout>
        <div className="space-y-8">
          <Skeleton className="h-[200px] w-full bg-muted" />
          <div className="grid grid-cols-1 md:grid-cols-2 gap-8">
            <Skeleton className="h-[400px] bg-muted" />
            <Skeleton className="h-[400px] bg-muted" />
          </div>
        </div>
      </Layout>
    );
  }

  // Process data for charts
  const qlenSweepData = data.qlen_sweep.rows.map(r => ({
    ...r,
    gap: r.and_avg - r.xor_avg,
    name: `L=${r.qlen}`
  }));

  const CustomTooltip = ({ active, payload, label }: any) => {
    if (active && payload && payload.length) {
      return (
        <div className="bg-popover border border-border p-3 rounded-md shadow-md text-sm font-mono">
          <p className="font-bold mb-2 border-b border-border pb-1">{label}</p>
          {payload.map((entry: any, index: number) => (
            <div key={`item-${index}`} className="flex items-center justify-between gap-4 py-0.5">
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
        <section className="rounded-xl border bg-card p-6 md:p-8">
          <div className="flex items-center gap-2 mb-4">
            <Binary className="w-6 h-6 text-primary" />
            <h1 className="text-3xl font-bold tracking-tight">XOR Density Failure</h1>
          </div>
          
          <div className="prose prose-invert max-w-none">
            <p className="text-lg text-muted-foreground leading-relaxed">
              XOR (and XNOR) routing fails catastrophically for short queries due to density-dominance. 
              The performance gap between <span className="text-group-a font-mono font-bold">AND</span> and <span className="text-group-c font-mono font-bold">XOR</span> is ≥ 75% at typical query lengths.
            </p>
            <p className="text-muted-foreground leading-relaxed">
              The issue stems from the identity <code>pop(Q ⊕ S) = pop(Q) + pop(S) - 2·pop(Q ∧ S)</code>. 
              When the query is small (<code>pop(Q)</code> is small), the difference in segment densities (<code>pop(S)</code>) 
              is often much larger than the maximum possible overlap term (<code>2·pop(Q ∧ S)</code>). 
              Consequently, argmin(XOR) degenerates into simply selecting the sparsest segment, 
              ignoring the actual query content. The gap only begins to narrow when query density approaches segment density (Qlen ≥ 320).
            </p>
          </div>
        </section>

        <div className="grid grid-cols-1 lg:grid-cols-2 gap-8">
          {/* QLEN Sweep */}
          <section className="rounded-xl border bg-card p-6 flex flex-col">
            <h2 className="text-lg font-semibold mb-6 flex items-center gap-2">
              <TrendingDown className="w-4 h-4 text-primary" />
              Query Length Sweep (fixed N=4)
            </h2>
            <div className="h-[300px] w-full mb-8">
              <ResponsiveContainer width="100%" height="100%">
                <LineChart data={qlenSweepData} margin={{ top: 5, right: 20, left: -20, bottom: 0 }}>
                  <CartesianGrid strokeDasharray="3 3" stroke="hsl(var(--border))" vertical={false} />
                  <XAxis dataKey="name" stroke="hsl(var(--muted-foreground))" fontSize={12} tickLine={false} axisLine={false} />
                  <YAxis stroke="hsl(var(--muted-foreground))" fontSize={12} tickLine={false} axisLine={false} domain={[0, 100]} />
                  <Tooltip content={<CustomTooltip />} />
                  <Legend wrapperStyle={{ fontSize: '12px', fontFamily: 'monospace' }} />
                  <Line type="monotone" dataKey="and_avg" name="AND Avg %" stroke="hsl(var(--group-a))" strokeWidth={3} dot={{ r: 4 }} activeDot={{ r: 6 }} />
                  <Line type="monotone" dataKey="xor_avg" name="XOR Avg %" stroke="hsl(var(--group-c))" strokeWidth={3} dot={{ r: 4 }} activeDot={{ r: 6 }} />
                </LineChart>
              </ResponsiveContainer>
            </div>

            <h3 className="text-sm font-semibold text-muted-foreground uppercase tracking-wider mb-4 font-mono">AND − XOR Performance Gap</h3>
            <div className="h-[150px] w-full mt-auto">
              <ResponsiveContainer width="100%" height="100%">
                <BarChart data={qlenSweepData} margin={{ top: 0, right: 20, left: -20, bottom: 0 }}>
                  <CartesianGrid strokeDasharray="3 3" stroke="hsl(var(--border))" vertical={false} />
                  <XAxis dataKey="name" stroke="hsl(var(--muted-foreground))" fontSize={12} tickLine={false} axisLine={false} />
                  <YAxis stroke="hsl(var(--muted-foreground))" fontSize={12} tickLine={false} axisLine={false} domain={[0, 100]} />
                  <Tooltip 
                    cursor={{fill: 'hsl(var(--muted))', opacity: 0.2}}
                    content={({ active, payload }) => {
                      if (active && payload && payload.length) {
                        return (
                          <div className="bg-popover border border-border p-2 rounded-md shadow-md text-sm font-mono">
                            <p className="font-bold">{payload[0].payload.name}</p>
                            <p className="text-destructive mt-1">Gap: <span className="tabular-data">{Number(payload[0].value).toFixed(1)}%</span></p>
                          </div>
                        );
                      }
                      return null;
                    }}
                  />
                  <Bar dataKey="gap" radius={[4, 4, 0, 0]}>
                    {qlenSweepData.map((entry, index) => (
                      <Cell key={`cell-${index}`} fill={entry.gap > 50 ? "hsl(var(--destructive))" : "hsl(var(--muted-foreground))"} />
                    ))}
                  </Bar>
                </BarChart>
              </ResponsiveContainer>
            </div>
          </section>

          <div className="space-y-8 flex flex-col">
            {/* N-Gram Sweep L=40 */}
            <section className="rounded-xl border bg-card p-6 flex-1">
              <h2 className="text-lg font-semibold mb-6 flex items-center gap-2">
                N-Gram Sweep (fixed Qlen=40)
              </h2>
              <div className="h-[250px] w-full">
                <ResponsiveContainer width="100%" height="100%">
                  <LineChart data={data.ngram_sweep.rows.map(r => ({...r, name: `N=${r.n}`}))} margin={{ top: 5, right: 20, left: -20, bottom: 0 }}>
                    <CartesianGrid strokeDasharray="3 3" stroke="hsl(var(--border))" vertical={false} />
                    <XAxis dataKey="name" stroke="hsl(var(--muted-foreground))" fontSize={12} tickLine={false} axisLine={false} />
                    <YAxis stroke="hsl(var(--muted-foreground))" fontSize={12} tickLine={false} axisLine={false} domain={[0, 100]} />
                    <Tooltip content={<CustomTooltip />} />
                    <Legend wrapperStyle={{ fontSize: '12px', fontFamily: 'monospace' }} />
                    <Line type="monotone" dataKey="and_avg" name="AND Avg %" stroke="hsl(var(--group-a))" strokeWidth={2} dot={{ r: 4 }} />
                    <Line type="monotone" dataKey="xor_avg" name="XOR Avg %" stroke="hsl(var(--group-c))" strokeWidth={2} dot={{ r: 4 }} />
                  </LineChart>
                </ResponsiveContainer>
              </div>
            </section>

            {/* N-Gram Sweep L=160 */}
            <section className="rounded-xl border bg-card p-6 flex-1">
              <h2 className="text-lg font-semibold mb-6 flex items-center gap-2">
                N-Gram Sweep (fixed Qlen=160)
              </h2>
              <div className="h-[250px] w-full">
                <ResponsiveContainer width="100%" height="100%">
                  <LineChart data={data.ngram_sweep_qlen160.rows.map(r => ({...r, name: `N=${r.n}`}))} margin={{ top: 5, right: 20, left: -20, bottom: 0 }}>
                    <CartesianGrid strokeDasharray="3 3" stroke="hsl(var(--border))" vertical={false} />
                    <XAxis dataKey="name" stroke="hsl(var(--muted-foreground))" fontSize={12} tickLine={false} axisLine={false} />
                    <YAxis stroke="hsl(var(--muted-foreground))" fontSize={12} tickLine={false} axisLine={false} domain={[0, 100]} />
                    <Tooltip content={<CustomTooltip />} />
                    <Legend wrapperStyle={{ fontSize: '12px', fontFamily: 'monospace' }} />
                    <Line type="monotone" dataKey="and_avg" name="AND Avg %" stroke="hsl(var(--group-a))" strokeWidth={2} dot={{ r: 4 }} />
                    <Line type="monotone" dataKey="xor_avg" name="XOR Avg %" stroke="hsl(var(--group-c))" strokeWidth={2} dot={{ r: 4 }} />
                  </LineChart>
                </ResponsiveContainer>
              </div>
            </section>
          </div>
        </div>

      </div>
    </Layout>
  );
}
