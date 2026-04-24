import { useEffect } from "react";
import { Layout } from "@/components/layout";
import { useNotAndMarkdown } from "@/lib/data";
import { Skeleton } from "@/components/ui/skeleton";
import { Fingerprint } from "lucide-react";
import ReactMarkdown from "react-markdown";
import remarkGfm from "remark-gfm";

export default function NotAndPage() {
  useEffect(() => {
    document.title = "NOT_AND Degeneracy | bitRAG Operators";
  }, []);

  const { data: markdown, isLoading } = useNotAndMarkdown();

  if (isLoading || !markdown) {
    return (
      <Layout>
        <div className="space-y-8">
          <Skeleton className="h-[150px] w-full bg-muted" />
          <Skeleton className="h-[500px] w-full bg-muted" />
        </div>
      </Layout>
    );
  }

  return (
    <Layout>
      <div className="max-w-4xl mx-auto space-y-8 animate-in fade-in duration-500">
        
        <section className="rounded-xl border bg-card p-6 md:p-8 relative overflow-hidden">
          <div className="absolute top-0 right-0 p-8 opacity-5 pointer-events-none">
            <Fingerprint className="w-48 h-48" />
          </div>
          <div className="relative z-10">
            <div className="flex items-center gap-2 mb-4">
              <Fingerprint className="w-6 h-6 text-group-unique" />
              <h1 className="text-3xl font-bold tracking-tight">NOT_AND Degeneracy</h1>
            </div>
            
            <p className="text-muted-foreground mb-8 text-lg">
              The <code className="text-group-unique font-bold bg-group-unique/10 px-2 py-0.5 rounded">NOT_AND</code> operator consistently fails to route correctly due to an inherent mathematical property that turns it into a simple density ranker.
            </p>

            <div className="bg-muted/30 border border-border rounded-lg p-6 font-mono text-center shadow-inner">
              <div className="text-sm text-muted-foreground mb-2 uppercase tracking-widest">Mathematical Identity</div>
              <div className="text-xl md:text-2xl font-bold text-foreground">
                pop(¬Q ∧ S) = pop(S) − pop(Q ∧ S)
              </div>
            </div>
          </div>
        </section>

        <section className="rounded-xl border-2 border-primary/40 bg-primary/5 p-6 md:p-8">
          <div className="flex items-center gap-2 mb-4">
            <span className="px-2 py-0.5 text-xs font-mono uppercase tracking-wider bg-primary/20 text-primary rounded">Post-#52 finding</span>
            <h2 className="text-2xl font-bold">NAND Anti-Symmetry: 0% means perfect inverse</h2>
          </div>
          <p className="text-muted-foreground mb-4">
            NAND が 全 corpus で 0% 一致 ─ ランダム (12.5%) を大きく下回るのは <strong className="text-foreground">情報量がフル</strong>に存在し、向きが完全に反転していることを示す。
          </p>
          <div className="bg-muted/30 border border-border rounded-lg p-5 font-mono text-center mb-4">
            <div className="text-xs text-muted-foreground mb-2 uppercase tracking-widest">Identity</div>
            <div className="text-lg md:text-xl font-bold">
              argmax<sub>i</sub> pop(¬(Q ∧ S<sub>i</sub>)) ≡ argmin<sub>i</sub> pop(Q ∧ S<sub>i</sub>)
            </div>
            <div className="text-sm text-muted-foreground mt-2">= AND の <span className="text-destructive">真逆 segment</span> を確定的に選ぶ</div>
          </div>

          <div className="overflow-x-auto">
            <table className="w-full text-sm font-mono tabular-nums border border-border rounded">
              <caption className="caption-top text-left text-xs text-muted-foreground mb-2 px-2">
                Law / k=0 / src=42817 / 正解 t1 = leaf 0
              </caption>
              <thead className="bg-muted/40">
                <tr>
                  <th className="px-3 py-2 text-left">leaf</th>
                  <th className="px-3 py-2 text-right">AND</th>
                  <th className="px-3 py-2 text-right">NAND (= 65536 − AND)</th>
                  <th className="px-3 py-2 text-left">routing</th>
                </tr>
              </thead>
              <tbody>
                <tr className="border-t border-border bg-primary/10">
                  <td className="px-3 py-1.5">0</td>
                  <td className="px-3 py-1.5 text-right text-primary font-bold">37 ← max</td>
                  <td className="px-3 py-1.5 text-right text-primary font-bold">65499 ← min</td>
                  <td className="px-3 py-1.5 text-primary">argmax AND / argmin NAND → t1 ✓</td>
                </tr>
                <tr className="border-t border-border"><td className="px-3 py-1.5">1</td><td className="px-3 py-1.5 text-right">12</td><td className="px-3 py-1.5 text-right">65524</td><td/></tr>
                <tr className="border-t border-border"><td className="px-3 py-1.5">2</td><td className="px-3 py-1.5 text-right">23</td><td className="px-3 py-1.5 text-right">65513</td><td/></tr>
                <tr className="border-t border-border"><td className="px-3 py-1.5">3</td><td className="px-3 py-1.5 text-right">19</td><td className="px-3 py-1.5 text-right">65517</td><td/></tr>
                <tr className="border-t border-border"><td className="px-3 py-1.5">4</td><td className="px-3 py-1.5 text-right">19</td><td className="px-3 py-1.5 text-right">65517</td><td/></tr>
                <tr className="border-t border-border"><td className="px-3 py-1.5">5</td><td className="px-3 py-1.5 text-right">14</td><td className="px-3 py-1.5 text-right">65522</td><td/></tr>
                <tr className="border-t border-border bg-destructive/10">
                  <td className="px-3 py-1.5">6</td>
                  <td className="px-3 py-1.5 text-right text-destructive font-bold">11 ← min</td>
                  <td className="px-3 py-1.5 text-right text-destructive font-bold">65525 ← max</td>
                  <td className="px-3 py-1.5 text-destructive">現実装 (argmax NAND) → t7 ✗</td>
                </tr>
                <tr className="border-t border-border"><td className="px-3 py-1.5">7</td><td className="px-3 py-1.5 text-right">13</td><td className="px-3 py-1.5 text-right">65523</td><td/></tr>
              </tbody>
            </table>
          </div>

          <div className="mt-5 p-4 bg-muted/20 border border-border rounded-lg space-y-2 text-sm">
            <div><strong className="text-primary">含意</strong>: 0% 一致は情報の喪失ではなく<strong>完全な負相関</strong>。<code className="text-primary bg-primary/10 px-1.5 py-0.5 rounded">specs.NAND</code> を <code>argmax</code> から <code>argmin</code> に反転すれば AND と完全等価 (Law 87.5%, Rust 100%, Mixture 93.8%)。</div>
            <div className="text-muted-foreground">実装では <code>score_nand(q,s) = TOTAL_BITS − score_and(q,s)</code> (line 61), spec <code>("NAND", true)</code> (line 151) が argmax 指定 ─ これにより AND の最小 segment を選ぶ "anti-routing" が生じる。コメント line 11 (「argmin」) と spec が矛盾しており、修正は spec 側。</div>
          </div>
        </section>

        <section className="rounded-xl border bg-card p-6 md:p-8">
          <div className="prose prose-invert prose-pre:bg-muted/50 prose-pre:border prose-pre:border-border max-w-none prose-headings:text-foreground prose-a:text-primary hover:prose-a:text-primary/80 prose-code:text-primary prose-code:bg-primary/10 prose-code:px-1.5 prose-code:py-0.5 prose-code:rounded prose-code:before:content-none prose-code:after:content-none">
            <ReactMarkdown remarkPlugins={[remarkGfm]}>
              {markdown}
            </ReactMarkdown>
          </div>
        </section>

      </div>
    </Layout>
  );
}
