import { useState, useEffect, useCallback, useMemo } from "react";

export interface Hypothesis {
  id: string;
  text: string;
  dependsOn: string[];
}

export interface HypothesisEdge {
  from: string;
  to: string;
}

interface Store {
  hypotheses: Hypothesis[];
  edges: HypothesisEdge[];
}

const STORAGE_KEY = "bitrag-hypothesis-store";

function loadStore(): Store {
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (raw) return JSON.parse(raw);
  } catch {}
  return { hypotheses: [], edges: [] };
}

function saveStore(store: Store) {
  localStorage.setItem(STORAGE_KEY, JSON.stringify(store));
}

let _idCounter = Date.now();
export function newHypId() {
  return `h-${++_idCounter}`;
}

export function computeInDegree(
  hypotheses: Hypothesis[],
  edges: HypothesisEdge[]
): Record<string, number> {
  const map: Record<string, number> = {};
  for (const h of hypotheses) map[h.id] = 0;
  for (const e of edges) {
    if (e.to in map) map[e.to] = (map[e.to] ?? 0) + 1;
  }
  return map;
}

export function useHypothesisStore() {
  const [store, setStore] = useState<Store>(loadStore);

  useEffect(() => {
    saveStore(store);
  }, [store]);

  const addHypothesis = useCallback((text: string) => {
    setStore(s => ({
      ...s,
      hypotheses: [...s.hypotheses, { id: newHypId(), text, dependsOn: [] }],
    }));
  }, []);

  const updateHypothesis = useCallback((id: string, text: string) => {
    setStore(s => ({
      ...s,
      hypotheses: s.hypotheses.map(h => (h.id === id ? { ...h, text } : h)),
    }));
  }, []);

  const removeHypothesis = useCallback((id: string) => {
    setStore(s => ({
      hypotheses: s.hypotheses
        .filter(h => h.id !== id)
        .map(h => ({ ...h, dependsOn: h.dependsOn.filter(d => d !== id) })),
      edges: s.edges.filter(e => e.from !== id && e.to !== id),
    }));
  }, []);

  const addEdge = useCallback((from: string, to: string) => {
    setStore(s => {
      const exists = s.edges.some(e => e.from === from && e.to === to);
      if (exists || from === to) return s;
      return {
        hypotheses: s.hypotheses.map(h =>
          h.id === to && !h.dependsOn.includes(from)
            ? { ...h, dependsOn: [...h.dependsOn, from] }
            : h
        ),
        edges: [...s.edges, { from, to }],
      };
    });
  }, []);

  const removeEdge = useCallback((from: string, to: string) => {
    setStore(s => ({
      hypotheses: s.hypotheses.map(h =>
        h.id === to ? { ...h, dependsOn: h.dependsOn.filter(d => d !== from) } : h
      ),
      edges: s.edges.filter(e => !(e.from === from && e.to === to)),
    }));
  }, []);

  const inDegree = useMemo(
    () => computeInDegree(store.hypotheses, store.edges),
    [store.hypotheses, store.edges]
  );

  return {
    hypotheses: store.hypotheses,
    edges: store.edges,
    inDegree,
    addHypothesis,
    updateHypothesis,
    removeHypothesis,
    addEdge,
    removeEdge,
  };
}
