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
