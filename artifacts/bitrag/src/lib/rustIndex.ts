import { RUST_CORPUS, RustSnippet } from "./rustCorpus";
import { rustTokenNgrams, queryToRustNgrams } from "./rustTokenizer";
import { gramSetToBitArray } from "./bitVector";

const N_GRAMS = [2, 3];
const BIT_SIZE = 128;

export interface RustSearchResult {
  snippet: RustSnippet;
  score: number;
  matchedGrams: string[];
  queryBits: Uint8Array;
  docBits: Uint8Array;
}

interface IndexEntry {
  snippet: RustSnippet;
  grams: Set<string>;
  bits: Uint8Array;
}

// Build the index once at module load time
function buildIndex(): IndexEntry[] {
  return RUST_CORPUS.map((snippet) => {
    const grams = rustTokenNgrams(snippet.code, N_GRAMS);
    const bits = gramSetToBitArray(grams, BIT_SIZE);
    return { snippet, grams, bits };
  });
}

const INDEX: IndexEntry[] = buildIndex();

function jaccardSim(a: Uint8Array, b: Uint8Array): number {
  let inter = 0;
  let union = 0;
  for (let i = 0; i < a.length; i++) {
    if (a[i] && b[i]) inter++;
    if (a[i] || b[i]) union++;
  }
  return union === 0 ? 0 : inter / union;
}

function cosineSim(a: Uint8Array, b: Uint8Array): number {
  let dot = 0;
  let na = 0;
  let nb = 0;
  for (let i = 0; i < a.length; i++) {
    dot += a[i] * b[i];
    na += a[i] * a[i];
    nb += b[i] * b[i];
  }
  const denom = Math.sqrt(na) * Math.sqrt(nb);
  return denom === 0 ? 0 : dot / denom;
}

export function searchRust(query: string, topK = 8): RustSearchResult[] {
  const queryGrams = queryToRustNgrams(query);
  const queryBits = gramSetToBitArray(queryGrams, BIT_SIZE);

  const results: RustSearchResult[] = INDEX.map((entry) => {
    const jaccard = jaccardSim(queryBits, entry.bits);
    const cosine = cosineSim(queryBits, entry.bits);
    const score = 0.5 * jaccard + 0.5 * cosine;

    // Find matched grams (intersection of query grams and doc grams)
    const matchedGrams: string[] = [];
    for (const g of queryGrams) {
      if (entry.grams.has(g)) matchedGrams.push(g);
    }

    return {
      snippet: entry.snippet,
      score,
      matchedGrams,
      queryBits,
      docBits: entry.bits,
    };
  });

  return results
    .filter((r) => r.score > 0)
    .sort((a, b) => b.score - a.score)
    .slice(0, topK);
}

export function completeRust(codeFragment: string, topK = 8): RustSearchResult[] {
  // For completion mode, use the code fragment directly as a corpus document
  const fragGrams = rustTokenNgrams(codeFragment, N_GRAMS);
  const fragBits = gramSetToBitArray(fragGrams, BIT_SIZE);

  const results: RustSearchResult[] = INDEX.map((entry) => {
    const jaccard = jaccardSim(fragBits, entry.bits);
    const cosine = cosineSim(fragBits, entry.bits);
    // Weight more toward jaccard for structural similarity
    const score = 0.6 * jaccard + 0.4 * cosine;

    const matchedGrams: string[] = [];
    for (const g of fragGrams) {
      if (entry.grams.has(g)) matchedGrams.push(g);
    }

    return {
      snippet: entry.snippet,
      score,
      matchedGrams,
      queryBits: fragBits,
      docBits: entry.bits,
    };
  });

  return results
    .filter((r) => r.score > 0)
    .sort((a, b) => b.score - a.score)
    .slice(0, topK);
}

export function getVocabSize(): number {
  const vocab = new Set<string>();
  for (const entry of INDEX) {
    for (const g of entry.grams) vocab.add(g);
  }
  return vocab.size;
}
