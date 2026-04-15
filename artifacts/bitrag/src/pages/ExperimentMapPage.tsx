import { useState, useMemo, useRef } from "react";
import {
  EXPERIMENTS,
  LAYERS,
  STATUS_COLORS,
  STATUS_LABELS,
  type Experiment,
} from "@/data/experiments";

const NODE_W = 170;
const NODE_H = 68;
const GAP_X = 30;
const GAP_Y = 24;
const LAYER_PAD = 18;
const LAYER_HEADER = 30;

function layoutNodes() {
  const byLayer: Record<number, Experiment[]> = {};
  for (const e of EXPERIMENTS) {
    (byLayer[e.layer] ??= []).push(e);
  }

  const positions: Record<string, { x: number; y: number }> = {};
  let currentY = 12;

  const layerRanges: Record<number, { y: number; h: number; maxX: number }> = {};

  for (const layer of LAYERS) {
    const items = byLayer[layer.id] ?? [];
    if (!items.length) continue;

    const cols = Math.min(items.length, 6);
    const rows = Math.ceil(items.length / cols);

    const layerStartY = currentY;
    const contentStartY = layerStartY + LAYER_HEADER + LAYER_PAD;

    let maxX = 0;
    items.forEach((exp, i) => {
      const col = i % cols;
      const row = Math.floor(i / cols);
      const x = LAYER_PAD + col * (NODE_W + GAP_X);
      const y = contentStartY + row * (NODE_H + GAP_Y);
      positions[exp.id] = { x, y };
      maxX = Math.max(maxX, x + NODE_W + LAYER_PAD);
    });

    const layerH = LAYER_HEADER + LAYER_PAD * 2 + rows * (NODE_H + GAP_Y) - GAP_Y + LAYER_PAD;
    layerRanges[layer.id] = { y: layerStartY, h: layerH, maxX };
    currentY = layerStartY + layerH + 12;
  }

  return { positions, layerRanges, totalH: currentY };
}

function buildEdges(positions: Record<string, { x: number; y: number }>) {
  const edges: { from: string; to: string; path: string }[] = [];
  for (const exp of EXPERIMENTS) {
    for (const dep of exp.deps) {
      const src = positions[dep];
      const tgt = positions[exp.id];
      if (!src || !tgt) continue;

      const x1 = src.x + NODE_W / 2;
      const y1 = src.y + NODE_H;
      const x2 = tgt.x + NODE_W / 2;
      const y2 = tgt.y;

      const dy = y2 - y1;
      const cp = Math.max(Math.abs(dy) * 0.4, 30);

      edges.push({
        from: dep,
        to: exp.id,
        path: `M${x1},${y1} C${x1},${y1 + cp} ${x2},${y2 - cp} ${x2},${y2}`,
      });
    }
  }
  return edges;
}

function NodeCard({
  exp,
  x,
  y,
  selected,
  highlighted,
  onSelect,
}: {
  exp: Experiment;
  x: number;
  y: number;
  selected: boolean;
  highlighted: boolean;
  onSelect: () => void;
}) {
  const borderColor = selected
    ? "#fff"
    : highlighted
    ? STATUS_COLORS[exp.status]
    : "transparent";

  const layer = LAYERS.find((l) => l.id === exp.layer);
  const accentColor = layer?.color ?? "#888";

  return (
    <foreignObject x={x} y={y} width={NODE_W} height={NODE_H}>
      <div
        onClick={onSelect}
        style={{
          width: NODE_W,
          height: NODE_H,
          border: `2px solid ${borderColor}`,
          borderLeft: `4px solid ${accentColor}`,
          boxShadow: selected
            ? `0 0 12px ${accentColor}66`
            : "0 1px 3px rgba(0,0,0,0.25)",
          cursor: "pointer",
          transition: "all 0.15s",
          opacity: highlighted || selected ? 1 : 0.45,
        }}
        className="rounded-lg bg-card p-2 flex flex-col justify-between overflow-hidden"
      >
        <div className="flex items-start justify-between gap-1">
          <span
            className="text-[10px] font-bold font-mono shrink-0"
            style={{ color: accentColor }}
          >
            {exp.id}
          </span>
          <span
            className="text-[8px] px-1 py-0.5 rounded font-bold shrink-0"
            style={{
              backgroundColor: STATUS_COLORS[exp.status] + "25",
              color: STATUS_COLORS[exp.status],
            }}
          >
            {STATUS_LABELS[exp.status]}
          </span>
        </div>
        <p className="text-[9px] font-semibold text-foreground leading-tight line-clamp-2 mt-0.5">
          {exp.title}
        </p>
        {exp.metric && (
          <p className="text-[8px] text-muted-foreground font-mono truncate mt-auto">
            {exp.metric}
          </p>
        )}
      </div>
    </foreignObject>
  );
}

function DetailPanel({ exp, onClose }: { exp: Experiment; onClose: () => void }) {
  const layer = LAYERS.find((l) => l.id === exp.layer);

  return (
    <div className="w-[340px] shrink-0 border-l border-border bg-card overflow-y-auto">
      <div className="p-4 border-b border-border flex items-center justify-between">
        <div className="flex items-center gap-2">
          <span
            className="text-xs font-bold font-mono px-2 py-0.5 rounded"
            style={{
              backgroundColor: (layer?.color ?? "#888") + "20",
              color: layer?.color,
            }}
          >
            {exp.id}
          </span>
          <span
            className="text-[10px] px-1.5 py-0.5 rounded font-bold"
            style={{
              backgroundColor: STATUS_COLORS[exp.status] + "25",
              color: STATUS_COLORS[exp.status],
            }}
          >
            {STATUS_LABELS[exp.status]}
          </span>
        </div>
        <button
          onClick={onClose}
          className="text-muted-foreground hover:text-foreground text-lg leading-none"
        >
          ×
        </button>
      </div>

      <div className="p-4 space-y-4">
        <div>
          <h3 className="text-sm font-bold text-foreground">{exp.title}</h3>
          {layer && (
            <p className="text-[10px] mt-1" style={{ color: layer.color }}>
              層{layer.id}: {layer.label}
            </p>
          )}
        </div>

        {exp.hypothesis && (
          <div>
            <p className="text-[10px] font-bold text-muted-foreground uppercase tracking-wider mb-1">
              仮説
            </p>
            <p className="text-xs text-foreground/90 leading-relaxed bg-muted/40 rounded p-2">
              {exp.hypothesis}
            </p>
          </div>
        )}

        {exp.finding && (
          <div>
            <p className="text-[10px] font-bold text-muted-foreground uppercase tracking-wider mb-1">
              主要発見
            </p>
            <p className="text-xs text-foreground leading-relaxed">{exp.finding}</p>
          </div>
        )}

        {exp.metric && (
          <div>
            <p className="text-[10px] font-bold text-muted-foreground uppercase tracking-wider mb-1">
              指標
            </p>
            <p className="text-sm font-mono font-bold" style={{ color: layer?.color }}>
              {exp.metric}
            </p>
          </div>
        )}

        {exp.deps.length > 0 && (
          <div>
            <p className="text-[10px] font-bold text-muted-foreground uppercase tracking-wider mb-1">
              依存元
            </p>
            <div className="flex flex-wrap gap-1">
              {exp.deps.map((d) => {
                const dep = EXPERIMENTS.find((e) => e.id === d);
                return (
                  <span key={d} className="text-[10px] font-mono bg-muted px-1.5 py-0.5 rounded">
                    {d}
                    {dep ? `: ${dep.title}` : ""}
                  </span>
                );
              })}
            </div>
          </div>
        )}

        {(() => {
          const children = EXPERIMENTS.filter((e) => e.deps.includes(exp.id));
          if (!children.length) return null;
          return (
            <div>
              <p className="text-[10px] font-bold text-muted-foreground uppercase tracking-wider mb-1">
                後続実験
              </p>
              <div className="flex flex-wrap gap-1">
                {children.map((c) => (
                  <span key={c.id} className="text-[10px] font-mono bg-muted px-1.5 py-0.5 rounded">
                    {c.id}: {c.title}
                  </span>
                ))}
              </div>
            </div>
          );
        })()}
      </div>
    </div>
  );
}

export default function ExperimentMapPage() {
  const [selected, setSelected] = useState<string | null>(null);
  const svgRef = useRef<SVGSVGElement>(null);
  const containerRef = useRef<HTMLDivElement>(null);

  const { positions, layerRanges, totalH } = useMemo(() => layoutNodes(), []);
  const edges = useMemo(() => buildEdges(positions), [positions]);

  const maxX = useMemo(() => {
    return Math.max(...Object.values(layerRanges).map((r) => r.maxX), 900);
  }, [layerRanges]);

  const highlightedSet = useMemo(() => {
    if (!selected) return new Set(EXPERIMENTS.map((e) => e.id));

    const set = new Set<string>();
    set.add(selected);

    function addAncestors(id: string) {
      const exp = EXPERIMENTS.find((e) => e.id === id);
      if (!exp) return;
      for (const dep of exp.deps) {
        if (!set.has(dep)) {
          set.add(dep);
          addAncestors(dep);
        }
      }
    }

    function addDescendants(id: string) {
      for (const exp of EXPERIMENTS) {
        if (exp.deps.includes(id) && !set.has(exp.id)) {
          set.add(exp.id);
          addDescendants(exp.id);
        }
      }
    }

    addAncestors(selected);
    addDescendants(selected);
    return set;
  }, [selected]);

  const selectedExp = EXPERIMENTS.find((e) => e.id === selected);

  const stats = useMemo(() => {
    const total = EXPERIMENTS.length;
    const adopted = EXPERIMENTS.filter((e) => e.status === "adopted").length;
    const rejected = EXPERIMENTS.filter((e) => e.status === "rejected").length;
    const partial = EXPERIMENTS.filter((e) => e.status === "partial").length;
    return { total, adopted, rejected, partial };
  }, []);

  return (
    <div className="flex h-[calc(100vh-52px)]">
      <div className="flex-1 flex flex-col overflow-hidden">
        <div className="px-4 py-2 border-b border-border flex items-center justify-between bg-muted/30">
          <div className="flex items-center gap-3">
            <h2 className="text-xs font-bold text-foreground">実験因果マップ</h2>
            <span className="text-[10px] text-muted-foreground font-mono">
              E11〜E54 · {stats.total}実験
            </span>
          </div>
          <div className="flex items-center gap-3 text-[10px]">
            <span className="flex items-center gap-1">
              <span className="w-2 h-2 rounded-full" style={{ backgroundColor: STATUS_COLORS.adopted }} />
              採択 {stats.adopted}
            </span>
            <span className="flex items-center gap-1">
              <span className="w-2 h-2 rounded-full" style={{ backgroundColor: STATUS_COLORS.rejected }} />
              棄却 {stats.rejected}
            </span>
            <span className="flex items-center gap-1">
              <span className="w-2 h-2 rounded-full" style={{ backgroundColor: STATUS_COLORS.partial }} />
              部分 {stats.partial}
            </span>
            {selected && (
              <button
                onClick={() => setSelected(null)}
                className="px-2 py-0.5 rounded bg-muted text-foreground hover:bg-muted/80"
              >
                全表示
              </button>
            )}
          </div>
        </div>

        <div ref={containerRef} className="flex-1 overflow-auto bg-background">
          <svg
            ref={svgRef}
            width={maxX + 20}
            height={totalH + 20}
            className="select-none"
          >
            <defs>
              <marker
                id="arrow"
                viewBox="0 0 10 10"
                refX="10"
                refY="5"
                markerWidth="6"
                markerHeight="6"
                orient="auto-start-reverse"
              >
                <path d="M 0 0 L 10 5 L 0 10 z" fill="currentColor" className="text-muted-foreground/40" />
              </marker>
            </defs>

            {LAYERS.map((layer) => {
              const range = layerRanges[layer.id];
              if (!range) return null;
              return (
                <g key={layer.id}>
                  <rect
                    x={4}
                    y={range.y}
                    width={maxX - 8}
                    height={range.h}
                    rx={8}
                    fill={layer.bgColor}
                    stroke={layer.color}
                    strokeWidth={0.5}
                    strokeOpacity={0.3}
                  />
                  <text
                    x={LAYER_PAD}
                    y={range.y + 20}
                    fontSize={11}
                    fontWeight={700}
                    fill={layer.color}
                  >
                    層{layer.id}: {layer.label}
                  </text>
                </g>
              );
            })}

            {edges.map((edge, i) => {
              const show =
                highlightedSet.has(edge.from) && highlightedSet.has(edge.to);
              return (
                <path
                  key={i}
                  d={edge.path}
                  fill="none"
                  stroke="currentColor"
                  className="text-muted-foreground/30"
                  strokeWidth={show ? 1.5 : 0.5}
                  opacity={show ? 0.7 : 0.15}
                  markerEnd="url(#arrow)"
                />
              );
            })}

            {EXPERIMENTS.map((exp) => {
              const pos = positions[exp.id];
              if (!pos) return null;
              return (
                <NodeCard
                  key={exp.id}
                  exp={exp}
                  x={pos.x}
                  y={pos.y}
                  selected={selected === exp.id}
                  highlighted={highlightedSet.has(exp.id)}
                  onSelect={() =>
                    setSelected((prev) => (prev === exp.id ? null : exp.id))
                  }
                />
              );
            })}
          </svg>
        </div>
      </div>

      {selectedExp && (
        <DetailPanel exp={selectedExp} onClose={() => setSelected(null)} />
      )}
    </div>
  );
}
