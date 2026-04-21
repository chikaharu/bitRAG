// Experiment dataset loader for the 実験マップ browser.
//
// Source of truth: `src/data/experiments.json`
//   - Generated / updated by `scripts/build_experiments.mjs`
//   - Numbers are extracted from each experiment-15X-*/README.md
//
// This file only declares types and re-exports the JSON as typed data.

import data from "./experiments.json";

export type Corpus = "law" | "rust" | "mixture";

export interface ResultTable {
  caption?: string;
  headers: string[];
  rows: (string | number)[][];
  highlightCol?: number;
}

export interface Experiment {
  id: string;
  family: string;
  title: string;
  corpus: Corpus;
  method: string;
  bestOR: number | null;
  bestAND: number | null;
  keyFinding: string;
  status: "measured" | "pending" | "analytical";
  params: { label: string; value: string }[];
  tables: ResultTable[];
  notes?: string;
  readmePath: string;
}

export const CORPUS_LABEL: Record<Corpus, string> = {
  law:     "法律 6 法",
  rust:    "GitHub Rust 5",
  mixture: "法律6 + Rust5 混合",
};

export const CORPUS_COLOR: Record<Corpus, string> = {
  law:     "#818cf8",
  rust:    "#f97316",
  mixture: "#06b6d4",
};

export const EXPERIMENTS: Experiment[] = data as Experiment[];

export const FAMILIES = Array.from(new Set(EXPERIMENTS.map(e => e.family)));
