import { useState, useCallback, useMemo } from "react";
import {
  ReactFlow,
  Background,
  Controls,
  MiniMap,
  applyNodeChanges,
  applyEdgeChanges,
  type Connection,
  type Edge,
  type Node,
  type NodeChange,
  type EdgeChange,
  MarkerType,
} from "@xyflow/react";
import "@xyflow/react/dist/style.css";
import { Plus, Trash2, GitBranch, ArrowRight } from "lucide-react";
import { useHypothesisStore } from "@/hooks/useHypothesisStore";

const COLS = 3;
const COL_GAP = 220;
const ROW_GAP = 130;

function defaultPosition(index: number) {
  return { x: (index % COLS) * COL_GAP + 40, y: Math.floor(index / COLS) * ROW_GAP + 40 };
}

function nodeStyle(isBase: boolean): React.CSSProperties {
  return {
    background: isBase ? "#22c55e" : "#818cf8",
    color: "#fff",
    border: "none",
    borderRadius: "10px",
    fontWeight: 600,
    fontSize: "12px",
    padding: "10px 14px",
    minWidth: "120px",
    textAlign: "center",
    boxShadow: isBase ? "0 0 0 3px #16a34a55" : "0 0 0 3px #6366f155",
  };
}

export default function HypothesisGraphPage() {
  const {
    hypotheses,
    edges: storeEdges,
    inDegree,
    addHypothesis,
    updateHypothesis,
    removeHypothesis,
    addEdge: storeAddEdge,
    removeEdge: storeRemoveEdge,
  } = useHypothesisStore();

  const [newText, setNewText] = useState("");
  const [edgeFrom, setEdgeFrom] = useState("");
  const [edgeTo, setEdgeTo] = useState("");

  const [positions, setPositions] = useState<Record<string, { x: number; y: number }>>({});

  const rfNodes: Node[] = useMemo(() => {
    return hypotheses.map((h, i) => {
      const pos = positions[h.id] ?? defaultPosition(i);
      const isBase = (inDegree[h.id] ?? 0) === 0;
      return {
        id: h.id,
        position: pos,
        data: { label: h.text || "(空)" },
        style: nodeStyle(isBase),
      };
    });
  }, [hypotheses, inDegree, positions]);

  const rfEdges: Edge[] = useMemo(() => {
    return storeEdges.map(e => ({
      id: `${e.from}->${e.to}`,
      source: e.from,
      target: e.to,
      markerEnd: { type: MarkerType.ArrowClosed, color: "#94a3b8" },
      style: { stroke: "#94a3b8", strokeWidth: 2 },
      animated: true,
    }));
  }, [storeEdges]);

  const onNodesChange = useCallback((changes: NodeChange[]) => {
    const posUpdates: Record<string, { x: number; y: number }> = {};
    for (const change of changes) {
      if (change.type === "position" && change.position) {
        posUpdates[change.id] = change.position;
      }
    }
    if (Object.keys(posUpdates).length > 0) {
      setPositions(prev => ({ ...prev, ...posUpdates }));
    }
  }, []);

  const onEdgesChange = useCallback((_changes: EdgeChange[]) => {}, []);

  const onConnect = useCallback(
    (connection: Connection) => {
      if (connection.source && connection.target) {
        storeAddEdge(connection.source, connection.target);
      }
    },
    [storeAddEdge]
  );

  const handleAddHypothesis = () => {
    const t = newText.trim();
    if (!t) return;
    addHypothesis(t);
    setNewText("");
  };

  const handleAddEdge = () => {
    if (!edgeFrom || !edgeTo || edgeFrom === edgeTo) return;
    storeAddEdge(edgeFrom, edgeTo);
    setEdgeFrom("");
    setEdgeTo("");
  };

  const baseHypotheses = hypotheses.filter(h => (inDegree[h.id] ?? 0) === 0);
  const derivedHypotheses = hypotheses.filter(h => (inDegree[h.id] ?? 0) > 0);

  return (
    <div className="min-h-screen bg-background text-foreground flex flex-col">
      <div className="max-w-7xl mx-auto px-4 py-6 w-full flex flex-col gap-6 flex-1">

        {/* Two-panel layout */}
        <div className="grid grid-cols-1 lg:grid-cols-3 gap-6">

          {/* LEFT: Controls */}
          <div className="lg:col-span-1 space-y-5">

            {/* Add hypothesis */}
            <div className="rounded-xl border border-border bg-card p-4 space-y-3">
              <p className="text-xs font-semibold text-muted-foreground uppercase tracking-wider flex items-center gap-1.5">
                <GitBranch size={12} /> 仮説を追加
              </p>
              <div className="flex gap-2">
                <input
                  type="text"
                  value={newText}
                  onChange={e => setNewText(e.target.value)}
                  onKeyDown={e => e.key === "Enter" && handleAddHypothesis()}
                  placeholder="仮説のテキストを入力…"
                  data-testid="hypothesis-input"
                  className="flex-1 rounded-lg border border-input bg-background px-3 py-2 text-sm placeholder:text-muted-foreground focus:outline-none focus:ring-2 focus:ring-ring"
                />
                <button
                  onClick={handleAddHypothesis}
                  data-testid="add-hypothesis-btn"
                  disabled={!newText.trim()}
                  className="flex items-center gap-1 px-3 py-2 rounded-lg bg-primary text-primary-foreground text-sm font-medium hover:opacity-90 disabled:opacity-40 transition-opacity"
                >
                  <Plus size={14} />
                </button>
              </div>

              {hypotheses.length > 0 && (
                <div className="space-y-1.5 max-h-48 overflow-y-auto pr-1">
                  {hypotheses.map(h => (
                    <div
                      key={h.id}
                      className="flex items-center gap-2 rounded-lg border border-border px-2.5 py-1.5 bg-background"
                    >
                      <div
                        className="w-2 h-2 rounded-full shrink-0"
                        style={{ background: (inDegree[h.id] ?? 0) === 0 ? "#22c55e" : "#818cf8" }}
                      />
                      <input
                        type="text"
                        value={h.text}
                        onChange={e => updateHypothesis(h.id, e.target.value)}
                        className="flex-1 bg-transparent text-sm focus:outline-none"
                        data-testid={`hypothesis-text-${h.id}`}
                      />
                      <button
                        onClick={() => removeHypothesis(h.id)}
                        data-testid={`remove-hypothesis-${h.id}`}
                        className="text-muted-foreground hover:text-destructive transition-colors"
                      >
                        <Trash2 size={12} />
                      </button>
                    </div>
                  ))}
                </div>
              )}
            </div>

            {/* Add edge */}
            <div className="rounded-xl border border-border bg-card p-4 space-y-3">
              <p className="text-xs font-semibold text-muted-foreground uppercase tracking-wider flex items-center gap-1.5">
                <ArrowRight size={12} /> 依存関係を追加
              </p>
              {hypotheses.length < 2 ? (
                <p className="text-xs text-muted-foreground">仮説を2つ以上追加してください</p>
              ) : (
                <>
                  <p className="text-[10px] text-muted-foreground">「AはBに依存する」の場合: From=B（前提）, To=A（派生）</p>
                  <div className="flex items-center gap-2">
                    <select
                      value={edgeFrom}
                      onChange={e => setEdgeFrom(e.target.value)}
                      data-testid="edge-from-select"
                      className="flex-1 rounded-lg border border-input bg-background px-2 py-1.5 text-sm focus:outline-none focus:ring-2 focus:ring-ring"
                    >
                      <option value="">From（前提仮説 B）</option>
                      {hypotheses.map(h => (
                        <option key={h.id} value={h.id}>{h.text || "(空)"}</option>
                      ))}
                    </select>
                    <ArrowRight size={14} className="text-muted-foreground shrink-0" />
                    <select
                      value={edgeTo}
                      onChange={e => setEdgeTo(e.target.value)}
                      data-testid="edge-to-select"
                      className="flex-1 rounded-lg border border-input bg-background px-2 py-1.5 text-sm focus:outline-none focus:ring-2 focus:ring-ring"
                    >
                      <option value="">To（派生仮説 A）</option>
                      {hypotheses.map(h => (
                        <option key={h.id} value={h.id}>{h.text || "(空)"}</option>
                      ))}
                    </select>
                  </div>
                  <button
                    onClick={handleAddEdge}
                    data-testid="add-edge-btn"
                    disabled={!edgeFrom || !edgeTo || edgeFrom === edgeTo}
                    className="w-full px-3 py-2 rounded-lg bg-primary text-primary-foreground text-sm font-medium hover:opacity-90 disabled:opacity-40 transition-opacity"
                  >
                    依存エッジを追加
                  </button>

                  {storeEdges.length > 0 && (
                    <div className="space-y-1 max-h-32 overflow-y-auto">
                      {storeEdges.map(e => {
                        const prerequisiteH = hypotheses.find(h => h.id === e.from);
                        const derivedH = hypotheses.find(h => h.id === e.to);
                        return (
                          <div
                            key={`${e.from}->${e.to}`}
                            className="flex items-center justify-between text-[11px] font-mono rounded-md bg-muted/40 px-2 py-1"
                          >
                            <span className="truncate text-muted-foreground">
                              {derivedH?.text || e.to} <span className="text-primary">依存</span> {prerequisiteH?.text || e.from}
                            </span>
                            <button
                              onClick={() => storeRemoveEdge(e.from, e.to)}
                              data-testid={`remove-edge-${e.from}-${e.to}`}
                              className="ml-2 text-muted-foreground hover:text-destructive transition-colors shrink-0"
                            >
                              <Trash2 size={11} />
                            </button>
                          </div>
                        );
                      })}
                    </div>
                  )}
                </>
              )}
            </div>

            {/* Classification panel */}
            <div className="rounded-xl border border-border bg-card p-4 space-y-3">
              <p className="text-xs font-semibold text-muted-foreground uppercase tracking-wider">仮説分類</p>

              <div className="space-y-2">
                <div className="flex items-center gap-2">
                  <div className="w-2.5 h-2.5 rounded-full bg-green-500" />
                  <span className="text-xs font-medium text-foreground">基本仮説（入次数 0）</span>
                  <span className="ml-auto text-xs font-mono text-muted-foreground">{baseHypotheses.length}</span>
                </div>
                {baseHypotheses.length > 0 && (
                  <div className="pl-4 space-y-1">
                    {baseHypotheses.map(h => (
                      <div key={h.id} className="text-[11px] text-green-700 dark:text-green-400 font-mono truncate">
                        · {h.text || "(空)"}
                      </div>
                    ))}
                  </div>
                )}
              </div>

              <div className="space-y-2">
                <div className="flex items-center gap-2">
                  <div className="w-2.5 h-2.5 rounded-full bg-indigo-400" />
                  <span className="text-xs font-medium text-foreground">派生仮説（入次数 ≥ 1）</span>
                  <span className="ml-auto text-xs font-mono text-muted-foreground">{derivedHypotheses.length}</span>
                </div>
                {derivedHypotheses.length > 0 && (
                  <div className="pl-4 space-y-1">
                    {derivedHypotheses.map(h => (
                      <div key={h.id} className="text-[11px] text-indigo-700 dark:text-indigo-400 font-mono truncate">
                        · {h.text || "(空)"} <span className="text-muted-foreground">（入次数: {inDegree[h.id]}）</span>
                      </div>
                    ))}
                  </div>
                )}
              </div>
            </div>
          </div>

          {/* RIGHT: Graph */}
          <div className="lg:col-span-2">
            <div
              className="rounded-xl border border-border overflow-hidden bg-muted/20"
              style={{ height: "620px" }}
            >
              {hypotheses.length === 0 ? (
                <div className="h-full flex flex-col items-center justify-center text-muted-foreground gap-3">
                  <GitBranch size={40} className="opacity-30" />
                  <p className="text-sm">仮説を追加するとグラフが表示されます</p>
                </div>
              ) : (
                <ReactFlow
                  nodes={rfNodes}
                  edges={rfEdges}
                  onNodesChange={onNodesChange}
                  onEdgesChange={onEdgesChange}
                  onConnect={onConnect}
                  fitView
                  fitViewOptions={{ padding: 0.2 }}
                  proOptions={{ hideAttribution: true }}
                >
                  <Background gap={16} color="#e2e8f0" />
                  <Controls />
                  <MiniMap
                    nodeColor={n => (inDegree[n.id] ?? 0) === 0 ? "#22c55e" : "#818cf8"}
                  />
                </ReactFlow>
              )}
            </div>
            <p className="text-[10px] text-muted-foreground mt-2 text-center font-mono">
              グラフ上でノードをドラッグして配置変更できます。ノード間をドラッグして依存エッジを直接追加できます。
            </p>
          </div>
        </div>
      </div>
    </div>
  );
}
