import { Link, useLocation } from "wouter";
import { Cpu, LayoutDashboard, Binary, BookOpen, Fingerprint } from "lucide-react";
import { ReactNode } from "react";

function NavLink({ href, icon: Icon, children }: { href: string; icon: any; children: ReactNode }) {
  const [location] = useLocation();
  const isActive = location === href || (href !== "/" && location.startsWith(href));

  return (
    <Link
      href={href}
      className={`flex items-center gap-2 px-3 py-2 rounded-md text-sm font-medium transition-colors ${
        isActive 
          ? "bg-primary/10 text-primary border border-primary/20" 
          : "text-muted-foreground hover:bg-muted hover:text-foreground"
      }`}
    >
      <Icon className="w-4 h-4" />
      {children}
    </Link>
  );
}

export function Layout({ children }: { children: ReactNode }) {
  return (
    <div className="min-h-[100dvh] flex flex-col">
      <header className="border-b bg-background/95 backdrop-blur supports-[backdrop-filter]:bg-background/60 sticky top-0 z-50">
        <div className="container mx-auto px-4 h-14 flex items-center justify-between">
          <div className="flex items-center gap-2 text-foreground font-bold tracking-tight">
            <Cpu className="w-5 h-5 text-primary" />
            <span>bitRAG <span className="text-muted-foreground font-normal">·</span> Routing Operators</span>
          </div>
          <nav className="flex items-center gap-1">
            <NavLink href="/" icon={LayoutDashboard}>Overview</NavLink>
            <NavLink href="/corpus/law" icon={BookOpen}>Corpora</NavLink>
            <NavLink href="/xor-sweep" icon={Binary}>XOR Sweep</NavLink>
            <NavLink href="/not-and" icon={Fingerprint}>NOT_AND</NavLink>
          </nav>
        </div>
      </header>

      <main className="flex-1 container mx-auto px-4 py-8">
        {children}
      </main>

      <footer className="border-t py-6 bg-muted/20">
        <div className="container mx-auto px-4 text-center text-sm text-muted-foreground font-mono">
          E161/E162 results · 2026-04-24 · 整数演算のみ
        </div>
      </footer>
    </div>
  );
}
