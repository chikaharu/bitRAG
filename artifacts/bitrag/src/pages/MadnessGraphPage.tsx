import { useRef, useEffect, useState, useCallback } from "react";
import { EXPERIMENTS, STATUS_COLORS, type Experiment } from "@/data/experiments";

const LAYER_COLORS: Record<number, string> = {
  1: "#22c55e",
  2: "#3b82f6",
  3: "#f59e0b",
  4: "#8b5cf6",
  5: "#ef4444",
  6: "#06b6d4",
};

interface Node {
  id: string;
  exp: Experiment;
  x: number;
  y: number;
  vx: number;
  vy: number;
  r: number;
  color: string;
  glowColor: string;
  pulse: number;
}

interface Edge {
  from: string;
  to: string;
}

function seededRandom(seed: number) {
  let s = seed;
  return () => {
    s = (s * 1664525 + 1013904223) & 0xffffffff;
    return (s >>> 0) / 0xffffffff;
  };
}

function buildGraph(width: number, height: number) {
  const rng = seededRandom(42);

  const nodes: Node[] = EXPERIMENTS.map((exp, i) => {
    const layerCount = 6;
    const layerIdx = exp.layer - 1;
    const angle = (layerIdx / layerCount) * Math.PI * 2;
    const radii = [0.18, 0.30, 0.38, 0.44, 0.34, 0.42];
    const r = (radii[layerIdx] ?? 0.35) * Math.min(width, height);
    const spreadAngle = angle + (rng() - 0.5) * 0.8;
    const spreadR = r + (rng() - 0.5) * r * 0.5;

    const x = width / 2 + Math.cos(spreadAngle) * spreadR;
    const y = height / 2 + Math.sin(spreadAngle) * spreadR;

    const statusColor = STATUS_COLORS[exp.status];
    const layerColor = LAYER_COLORS[exp.layer] ?? "#888";

    return {
      id: exp.id,
      exp,
      x,
      y,
      vx: (rng() - 0.5) * 0.5,
      vy: (rng() - 0.5) * 0.5,
      r: exp.status === "adopted" ? 18 : exp.status === "rejected" ? 12 : 15,
      color: statusColor,
      glowColor: layerColor,
      pulse: rng() * Math.PI * 2,
    };
  });

  const edges: Edge[] = [];
  for (const exp of EXPERIMENTS) {
    for (const dep of exp.deps) {
      if (EXPERIMENTS.find(e => e.id === dep)) {
        edges.push({ from: dep, to: exp.id });
      }
    }
  }

  return { nodes, edges };
}

function drawGlowText(
  ctx: CanvasRenderingContext2D,
  text: string,
  x: number,
  y: number,
  color: string,
  fontSize: number,
  bold = false
) {
  ctx.save();
  ctx.font = `${bold ? "bold " : ""}${fontSize}px monospace`;
  ctx.shadowBlur = 6;
  ctx.shadowColor = color;
  ctx.fillStyle = color;
  ctx.textAlign = "center";
  ctx.textBaseline = "middle";
  ctx.fillText(text, x, y);
  ctx.restore();
}

export default function MadnessGraphPage() {
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const animRef = useRef<number>(0);
  const nodesRef = useRef<Node[]>([]);
  const edgesRef = useRef<Edge[]>([]);
  const hoveredRef = useRef<string | null>(null);
  const [hovered, setHovered] = useState<Experiment | null>(null);
  const [mousePos, setMousePos] = useState({ x: 0, y: 0 });
  const sizeRef = useRef({ w: 0, h: 0 });
  const timeRef = useRef(0);

  const initGraph = useCallback((w: number, h: number) => {
    const { nodes, edges } = buildGraph(w, h);
    nodesRef.current = nodes;
    edgesRef.current = edges;
    sizeRef.current = { w, h };
  }, []);

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;

    const resize = () => {
      const rect = canvas.parentElement!.getBoundingClientRect();
      canvas.width = rect.width;
      canvas.height = rect.height;
      initGraph(rect.width, rect.height);
    };

    resize();
    window.addEventListener("resize", resize);
    return () => window.removeEventListener("resize", resize);
  }, [initGraph]);

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const ctx = canvas.getContext("2d")!;

    const repulsion = 2800;
    const springK = 0.03;
    const restLen = 80;
    const damping = 0.88;
    const centerForce = 0.004;

    const step = () => {
      timeRef.current += 0.016;
      const t = timeRef.current;
      const { w, h } = sizeRef.current;
      const nodes = nodesRef.current;
      const edges = edgesRef.current;

      if (!w || !h || !nodes.length) {
        animRef.current = requestAnimationFrame(step);
        return;
      }

      const nodeMap = new Map<string, Node>();
      for (const n of nodes) nodeMap.set(n.id, n);

      for (const n of nodes) {
        n.vx += (w / 2 - n.x) * centerForce;
        n.vy += (h / 2 - n.y) * centerForce;
      }

      for (let i = 0; i < nodes.length; i++) {
        for (let j = i + 1; j < nodes.length; j++) {
          const a = nodes[i], b = nodes[j];
          const dx = a.x - b.x;
          const dy = a.y - b.y;
          const dist = Math.sqrt(dx * dx + dy * dy) || 1;
          const force = repulsion / (dist * dist);
          const fx = (dx / dist) * force;
          const fy = (dy / dist) * force;
          a.vx += fx; a.vy += fy;
          b.vx -= fx; b.vy -= fy;
        }
      }

      for (const e of edges) {
        const a = nodeMap.get(e.from);
        const b = nodeMap.get(e.to);
        if (!a || !b) continue;
        const dx = b.x - a.x;
        const dy = b.y - a.y;
        const dist = Math.sqrt(dx * dx + dy * dy) || 1;
        const stretch = dist - restLen;
        const force = springK * stretch;
        const fx = (dx / dist) * force;
        const fy = (dy / dist) * force;
        a.vx += fx; a.vy += fy;
        b.vx -= fx; b.vy -= fy;
      }

      for (const n of nodes) {
        n.vx *= damping;
        n.vy *= damping;
        n.x += n.vx;
        n.y += n.vy;
        n.x = Math.max(n.r + 4, Math.min(w - n.r - 4, n.x));
        n.y = Math.max(n.r + 4, Math.min(h - n.r - 4, n.y));
      }

      ctx.clearRect(0, 0, w, h);

      ctx.fillStyle = "#03030e";
      ctx.fillRect(0, 0, w, h);

      const numStars = 120;
      for (let i = 0; i < numStars; i++) {
        const sx = ((i * 137.508 * w) % w);
        const sy = ((i * 97.362 * h) % h);
        const br = 0.4 + 0.3 * Math.sin(t * 0.5 + i);
        ctx.fillStyle = `rgba(180,200,255,${br * 0.35})`;
        ctx.beginPath();
        ctx.arc(sx, sy, 0.8, 0, Math.PI * 2);
        ctx.fill();
      }

      for (const e of edges) {
        const a = nodeMap.get(e.from);
        const b = nodeMap.get(e.to);
        if (!a || !b) continue;

        const isHovered = hoveredRef.current === a.id || hoveredRef.current === b.id;

        const grad = ctx.createLinearGradient(a.x, a.y, b.x, b.y);
        grad.addColorStop(0, a.glowColor + (isHovered ? "cc" : "44"));
        grad.addColorStop(1, b.glowColor + (isHovered ? "cc" : "44"));

        ctx.save();
        ctx.shadowBlur = isHovered ? 16 : 4;
        ctx.shadowColor = a.glowColor;
        ctx.strokeStyle = grad;
        ctx.lineWidth = isHovered ? 2 : 0.8;
        ctx.beginPath();

        const cx = (a.x + b.x) / 2 + (b.y - a.y) * 0.15;
        const cy = (a.y + b.y) / 2 - (b.x - a.x) * 0.15;
        ctx.moveTo(a.x, a.y);
        ctx.quadraticCurveTo(cx, cy, b.x, b.y);
        ctx.stroke();
        ctx.restore();

        const tflow = ((t * 0.4 + e.from.charCodeAt(1) * 0.01) % 1);
        const px = a.x + (cx - a.x) * 2 * tflow * (1 - tflow) + (b.x - a.x) * tflow * tflow;
        const py = a.y + (cy - a.y) * 2 * tflow * (1 - tflow) + (b.y - a.y) * tflow * tflow;
        ctx.save();
        ctx.shadowBlur = 12;
        ctx.shadowColor = b.glowColor;
        ctx.fillStyle = b.glowColor + "cc";
        ctx.beginPath();
        ctx.arc(px, py, 2.5, 0, Math.PI * 2);
        ctx.fill();
        ctx.restore();
      }

      for (const n of nodes) {
        const isHov = hoveredRef.current === n.id;
        const pulse = 0.7 + 0.3 * Math.sin(t * 1.8 + n.pulse);
        const r = n.r * (isHov ? 1.35 : 1);

        ctx.save();
        ctx.shadowBlur = isHov ? 48 : n.status === "adopted" ? 22 * pulse : 10;
        ctx.shadowColor = n.glowColor;
        ctx.beginPath();
        ctx.arc(n.x, n.y, r, 0, Math.PI * 2);
        ctx.fillStyle = "#03030e";
        ctx.fill();

        const grad = ctx.createRadialGradient(n.x - r * 0.3, n.y - r * 0.3, 0, n.x, n.y, r);
        grad.addColorStop(0, n.color + (isHov ? "ff" : n.status === "adopted" ? "cc" : "99"));
        grad.addColorStop(1, n.glowColor + "22");

        ctx.beginPath();
        ctx.arc(n.x, n.y, r, 0, Math.PI * 2);
        ctx.fillStyle = grad;
        ctx.fill();
        ctx.restore();

        ctx.save();
        ctx.strokeStyle = isHov ? "#ffffff99" : n.color + "88";
        ctx.lineWidth = isHov ? 2 : 0.8;
        ctx.shadowBlur = isHov ? 16 : 4;
        ctx.shadowColor = n.glowColor;
        ctx.beginPath();
        ctx.arc(n.x, n.y, r, 0, Math.PI * 2);
        ctx.stroke();
        ctx.restore();

        const labelColor = isHov ? "#ffffff" : n.color + "ee";
        drawGlowText(ctx, n.id, n.x, n.y, labelColor, isHov ? 11 : 9, true);
      }

      animRef.current = requestAnimationFrame(step);
    };

    animRef.current = requestAnimationFrame(step);
    return () => cancelAnimationFrame(animRef.current);
  }, []);

  const handleMouseMove = useCallback((e: React.MouseEvent<HTMLCanvasElement>) => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const rect = canvas.getBoundingClientRect();
    const mx = e.clientX - rect.left;
    const my = e.clientY - rect.top;
    setMousePos({ x: e.clientX, y: e.clientY });

    let found: Node | null = null;
    for (const n of nodesRef.current) {
      const dx = n.x - mx;
      const dy = n.y - my;
      if (Math.sqrt(dx * dx + dy * dy) < n.r + 6) {
        found = n;
        break;
      }
    }
    hoveredRef.current = found?.id ?? null;
    setHovered(found?.exp ?? null);
  }, []);

  const handleMouseLeave = useCallback(() => {
    hoveredRef.current = null;
    setHovered(null);
  }, []);

  const statusLabel: Record<string, string> = {
    adopted: "採択",
    rejected: "棄却",
    partial: "部分採択",
    done: "完了",
    in_progress: "進行中",
    pending: "未着手",
  };

  const layerLabel: Record<number, string> = {
    1: "虚構挿入・仮想トークン",
    2: "グラフ伝播・PPR",
    3: "高速化・統合",
    4: "深化・解析",
    5: "bloom・最強パイプライン",
    6: "CPU命令・ANDNOT",
  };

  const adopted = EXPERIMENTS.filter(e => e.status === "adopted").length;
  const rejected = EXPERIMENTS.filter(e => e.status === "rejected").length;
  const partial = EXPERIMENTS.filter(e => e.status === "partial").length;

  return (
    <div className="relative w-full h-[calc(100vh-56px)] bg-[#03030e] overflow-hidden select-none">
      <canvas
        ref={canvasRef}
        className="absolute inset-0 w-full h-full"
        style={{ cursor: hovered ? "crosshair" : "default" }}
        onMouseMove={handleMouseMove}
        onMouseLeave={handleMouseLeave}
      />

      <div className="absolute top-3 left-3 z-10 font-mono">
        <div className="text-[11px] text-[#ffffff22] mb-1">E11 – E60 · {EXPERIMENTS.length} 実験</div>
        <div className="flex flex-col gap-0.5">
          {[
            { color: "#22c55e", label: `採択 ${adopted}` },
            { color: "#ef4444", label: `棄却 ${rejected}` },
            { color: "#f59e0b", label: `部分 ${partial}` },
          ].map(({ color, label }) => (
            <div key={label} className="flex items-center gap-1.5">
              <div
                className="w-2 h-2 rounded-full"
                style={{ backgroundColor: color, boxShadow: `0 0 6px ${color}` }}
              />
              <span className="text-[10px]" style={{ color: color + "cc" }}>{label}</span>
            </div>
          ))}
        </div>
      </div>

      <div className="absolute top-3 right-3 z-10 font-mono flex flex-col gap-1 items-end">
        {Object.entries(LAYER_COLORS).map(([lid, color]) => (
          <div key={lid} className="flex items-center gap-1.5">
            <span className="text-[9px]" style={{ color: color + "88" }}>
              {layerLabel[Number(lid)]}
            </span>
            <div
              className="w-2 h-2 rounded-full"
              style={{ backgroundColor: color, boxShadow: `0 0 6px ${color}` }}
            />
          </div>
        ))}
      </div>

      {hovered && (
        <div
          className="fixed z-20 pointer-events-none"
          style={{
            left: Math.min(mousePos.x + 16, window.innerWidth - 280),
            top: Math.max(mousePos.y - 8, 8),
          }}
        >
          <div
            className="font-mono rounded-lg border text-[11px] p-3 max-w-[260px] backdrop-blur-sm"
            style={{
              backgroundColor: "#03030eee",
              borderColor: STATUS_COLORS[hovered.status] + "66",
              boxShadow: `0 0 20px ${STATUS_COLORS[hovered.status]}44`,
            }}
          >
            <div className="flex items-center gap-2 mb-2">
              <span
                className="font-bold text-[13px]"
                style={{
                  color: STATUS_COLORS[hovered.status],
                  textShadow: `0 0 8px ${STATUS_COLORS[hovered.status]}`,
                }}
              >
                {hovered.id}
              </span>
              <span
                className="text-[9px] px-1.5 py-0.5 rounded"
                style={{
                  backgroundColor: STATUS_COLORS[hovered.status] + "22",
                  color: STATUS_COLORS[hovered.status],
                }}
              >
                {statusLabel[hovered.status]}
              </span>
              <span
                className="text-[9px] px-1.5 py-0.5 rounded ml-auto"
                style={{
                  backgroundColor: (LAYER_COLORS[hovered.layer] ?? "#888") + "22",
                  color: (LAYER_COLORS[hovered.layer] ?? "#888") + "cc",
                }}
              >
                L{hovered.layer}
              </span>
            </div>

            <div className="text-[#ffffff99] mb-1.5 leading-snug">{hovered.title}</div>

            {hovered.hypothesis && (
              <div className="text-[#ffffff44] text-[9px] mb-1.5 leading-snug border-l border-[#ffffff11] pl-2">
                {hovered.hypothesis}
              </div>
            )}

            {hovered.finding && (
              <div
                className="text-[10px] leading-snug mb-1"
                style={{ color: STATUS_COLORS[hovered.status] + "cc" }}
              >
                {hovered.finding}
              </div>
            )}

            {hovered.metric && (
              <div className="text-[10px] font-bold" style={{ color: STATUS_COLORS[hovered.status] }}>
                {hovered.metric}
              </div>
            )}

            {hovered.deps.length > 0 && (
              <div className="mt-2 text-[9px] text-[#ffffff33]">
                deps: {hovered.deps.join(" → ")}
              </div>
            )}
          </div>
        </div>
      )}

      <div className="absolute bottom-3 left-1/2 -translate-x-1/2 text-[9px] font-mono text-[#ffffff15] pointer-events-none">
        力指向グラフ · ホバーで詳細 · 自動安定化
      </div>
    </div>
  );
}
