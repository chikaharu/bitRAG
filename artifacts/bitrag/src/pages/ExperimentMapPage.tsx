import { Map } from "lucide-react";

export default function ExperimentMapPage() {
  return (
    <div className="max-w-7xl mx-auto px-4 py-12 text-center">
      <Map size={32} className="mx-auto text-muted-foreground/50 mb-3" />
      <p className="text-sm text-muted-foreground">実験マップ（準備中）</p>
    </div>
  );
}
