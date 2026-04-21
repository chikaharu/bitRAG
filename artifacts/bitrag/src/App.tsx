import { useState } from "react";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { Toaster } from "@/components/ui/toaster";
import { TooltipProvider } from "@/components/ui/tooltip";
import BitRagPage from "@/pages/BitRagPage";
import HypothesisGraphPage from "@/pages/HypothesisGraphPage";
import ExperimentMapPage from "@/pages/ExperimentMapPage";
import RustCodePage from "@/pages/RustCodePage";
import E34Page from "@/pages/E34Page";
import E57Page from "@/pages/E57Page";
import E161Page from "@/pages/E161Page";
import { GitBranch, Cpu, Moon, Sun, Map, Code2, FlaskConical, Hash, BarChart2 } from "lucide-react";

const queryClient = new QueryClient();

type Page = "bitrag" | "hypothesis" | "experiments" | "rust" | "e34" | "e57" | "e161";

function AppShell() {
  const [page, setPage] = useState<Page>("bitrag");
  const [isDark, setIsDark] = useState(false);

  const toggleDark = () => {
    setIsDark(d => {
      const next = !d;
      document.documentElement.classList.toggle("dark", next);
      return next;
    });
  };

  return (
    <div className="min-h-screen bg-background text-foreground">
      {/* Shared top nav */}
      <header className="sticky top-0 z-40 border-b border-border bg-background/90 backdrop-blur-sm">
        <div className="max-w-7xl mx-auto px-4 py-3 flex items-center justify-between">
          {/* Logo */}
          <div className="flex items-center gap-3">
            <div className="flex h-8 w-8 items-center justify-center rounded-lg bg-primary text-primary-foreground text-sm font-bold">
              b
            </div>
            <div>
              <h1 className="text-sm font-bold text-foreground leading-tight">bitRAG</h1>
              <p className="text-[10px] text-muted-foreground font-mono">芥川龍之介作品集コーパス × bit演算</p>
            </div>
          </div>

          {/* Tab navigation */}
          <div className="flex items-center gap-2">
            <div className="flex items-center rounded-lg border border-border overflow-hidden text-[11px] font-medium">
              <button
                onClick={() => setPage("bitrag")}
                data-testid="tab-bitrag"
                className={`flex items-center gap-1.5 px-3 py-1.5 transition-colors ${
                  page === "bitrag"
                    ? "bg-primary text-primary-foreground"
                    : "text-muted-foreground hover:text-foreground"
                }`}
              >
                <Cpu size={12} />
                ビットRAG
              </button>
              <button
                onClick={() => setPage("hypothesis")}
                data-testid="tab-hypothesis"
                className={`flex items-center gap-1.5 px-3 py-1.5 transition-colors ${
                  page === "hypothesis"
                    ? "bg-primary text-primary-foreground"
                    : "text-muted-foreground hover:text-foreground"
                }`}
              >
                <GitBranch size={12} />
                仮説グラフ
              </button>
              <button
                onClick={() => setPage("experiments")}
                data-testid="tab-experiments"
                className={`flex items-center gap-1.5 px-3 py-1.5 transition-colors ${
                  page === "experiments"
                    ? "bg-primary text-primary-foreground"
                    : "text-muted-foreground hover:text-foreground"
                }`}
              >
                <Map size={12} />
                実験マップ
              </button>
              <button
                onClick={() => setPage("rust")}
                data-testid="tab-rust"
                className={`flex items-center gap-1.5 px-3 py-1.5 transition-colors ${
                  page === "rust"
                    ? "bg-orange-500 text-white"
                    : "text-muted-foreground hover:text-foreground"
                }`}
              >
                <Code2 size={12} />
                Rust
              </button>
              <button
                onClick={() => setPage("e34")}
                data-testid="tab-e34"
                className={`flex items-center gap-1.5 px-3 py-1.5 transition-colors ${
                  page === "e34"
                    ? "bg-violet-600 text-white"
                    : "text-muted-foreground hover:text-foreground"
                }`}
              >
                <FlaskConical size={12} />
                E34
              </button>
              <button
                onClick={() => setPage("e57")}
                data-testid="tab-e57"
                className={`flex items-center gap-1.5 px-3 py-1.5 transition-colors ${
                  page === "e57"
                    ? "bg-cyan-600 text-white"
                    : "text-muted-foreground hover:text-foreground"
                }`}
              >
                <Hash size={12} />
                E57
              </button>
              <button
                onClick={() => setPage("e161")}
                data-testid="tab-e161"
                className={`flex items-center gap-1.5 px-3 py-1.5 transition-colors ${
                  page === "e161"
                    ? "bg-emerald-600 text-white"
                    : "text-muted-foreground hover:text-foreground"
                }`}
              >
                <BarChart2 size={12} />
                E161
              </button>
            </div>

            <button
              onClick={toggleDark}
              data-testid="toggle-dark-global"
              className="p-2 rounded-lg bg-muted/60 text-muted-foreground hover:bg-muted transition-colors"
            >
              {isDark ? <Sun size={14} /> : <Moon size={14} />}
            </button>
          </div>
        </div>
      </header>

      {page === "bitrag" && <BitRagPage hideHeader />}
      {page === "hypothesis" && <HypothesisGraphPage />}
      {page === "experiments" && <ExperimentMapPage />}
      {page === "rust" && <RustCodePage />}
      {page === "e34" && <E34Page />}
      {page === "e57" && <E57Page />}
      {page === "e161" && <E161Page />}
    </div>
  );
}

function App() {
  return (
    <QueryClientProvider client={queryClient}>
      <TooltipProvider>
        <AppShell />
        <Toaster />
      </TooltipProvider>
    </QueryClientProvider>
  );
}

export default App;
