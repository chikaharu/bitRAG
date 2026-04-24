import { useQuery } from "@tanstack/react-query";

export type Op = "AND"|"OR"|"XOR"|"XNOR"|"NOR"|"NAND"|"NOT_AND"|"NOT_Q"|"OR_tree"|"AND_tree";
export type Group = "GROUP_A"|"GROUP_B"|"GROUP_C"|"UNIQUE"|"TREE";

export interface CorpusMeta {
  name: string;
  chars: number;
  n_docs: number;
}

export interface QueryEntry {
  src_pos: number;
  tag: string;
  text: string;
}

export interface PerQueryRow {
  src_pos: number;
  counts: Record<Op, number>;
  hits: string;
}

export interface PerOffsetRow {
  k: number;
  offset: string;
  pct: Record<Op, number>;
}

export interface MajorityInfo {
  hits: number;
  total: number;
  pct: number;
  group: Group;
}

export interface EquivInfo {
  match: boolean;
  note: string;
}

export interface CorpusData {
  meta: CorpusMeta;
  queries: QueryEntry[];
  per_query: PerQueryRow[];
  per_offset: PerOffsetRow[];
  avg_per_op: Record<Op, number>;
  majority: Record<Op, MajorityInfo>;
  equiv: Record<string, EquivInfo>;
  offsets_label: string[];
}

export interface OperatorsData {
  generated_at: string;
  source: string;
  operators: Op[];
  group_of: Record<Op, Group>;
  corpora: {
    law: CorpusData;
    github_rust: CorpusData;
    github_mixture: CorpusData;
  };
}

export interface SweepRow {
  n?: number;
  qlen?: number;
  ngrams?: number;
  and_avg: number;
  xor_avg: number;
  and_maj: number;
  xor_maj: number;
}

export interface SweepsData {
  generated_at: string;
  source: string;
  config: any;
  ngram_sweep: { fixed_qlen: number; rows: SweepRow[] };
  ngram_sweep_qlen160: { fixed_qlen: number; rows: SweepRow[] };
  qlen_sweep: { fixed_n: number; rows: SweepRow[] };
}

export function useOperatorsData() {
  return useQuery<OperatorsData>({
    queryKey: ["operators-data"],
    queryFn: async () => {
      const res = await fetch(`${import.meta.env.BASE_URL}data/operators.json`);
      if (!res.ok) throw new Error("Failed to fetch operators data");
      return res.json();
    }
  });
}

export function useSweepsData() {
  return useQuery<SweepsData>({
    queryKey: ["sweeps-data"],
    queryFn: async () => {
      const res = await fetch(`${import.meta.env.BASE_URL}data/sweeps.json`);
      if (!res.ok) throw new Error("Failed to fetch sweeps data");
      return res.json();
    }
  });
}

export function useNotAndMarkdown() {
  return useQuery<string>({
    queryKey: ["not-and-md"],
    queryFn: async () => {
      const res = await fetch(`${import.meta.env.BASE_URL}data/not_and_analysis.md`);
      if (!res.ok) throw new Error("Failed to fetch markdown");
      return res.text();
    }
  });
}

export function getGroupColorClass(group: Group) {
  switch(group) {
    case "GROUP_A": return "text-group-a";
    case "GROUP_B": return "text-group-b";
    case "GROUP_C": return "text-group-c";
    case "UNIQUE": return "text-group-unique";
    case "TREE": return "text-group-tree";
    default: return "text-foreground";
  }
}
export function getGroupBgClass(group: Group) {
  switch(group) {
    case "GROUP_A": return "bg-group-a";
    case "GROUP_B": return "bg-group-b";
    case "GROUP_C": return "bg-group-c";
    case "UNIQUE": return "bg-group-unique";
    case "TREE": return "bg-group-tree";
    default: return "bg-foreground";
  }
}
