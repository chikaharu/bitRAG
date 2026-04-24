import { Switch, Route, Router as WouterRouter } from "wouter";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { Toaster } from "@/components/ui/toaster";
import { TooltipProvider } from "@/components/ui/tooltip";
import NotFound from "@/pages/not-found";

// Pages
import OverviewPage from "@/pages/index";
import CorpusPage from "@/pages/corpus";
import XorSweepPage from "@/pages/xor-sweep";
import NotAndPage from "@/pages/not-and";

const queryClient = new QueryClient();

function Router() {
  return (
    <Switch>
      <Route path="/" component={OverviewPage} />
      <Route path="/corpus/:slug" component={CorpusPage} />
      <Route path="/xor-sweep" component={XorSweepPage} />
      <Route path="/not-and" component={NotAndPage} />
      <Route component={NotFound} />
    </Switch>
  );
}

function App() {
  return (
    <QueryClientProvider client={queryClient}>
      <TooltipProvider>
        <WouterRouter base={import.meta.env.BASE_URL.replace(/\/$/, "")}>
          <Router />
        </WouterRouter>
        <Toaster />
      </TooltipProvider>
    </QueryClientProvider>
  );
}

export default App;
