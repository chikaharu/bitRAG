// =============================================================================
// E93 BASELINE — batch IDF² (FROZEN reference module)
// =============================================================================
//
// PROVENANCE
// ----------
// This module is the canonical BATCH form against which `experiment-93/src/main.rs`
// asserts bit-equivalence. It is included into the binary verbatim via
// `#[path = "../baseline/idf2.rs"] mod baseline_idf;` so the runtime equivalence
// test exercises THIS file (not a re-implementation in main.rs).
//
// Lineage:
//   experiment-78/src/main.rs:94-110   build_idf / idf2_weight       (float)
//   experiment-82/src/main.rs:548-562  idf2_per_bit                  (per-bit u64)
//   experiment-80/src/main.rs:91-110   chunk_idf2_scores             (per-chunk u64)
//
// Why this is not a byte-identical `cp` of any single source:
//   E78 is float-based; E82's IDF² is per-bit-position (not per-token);
//   E80's is per-chunk (not per-token). The PER-TOKEN INTEGER reformulation
//   needed for the project's no-float / no-hyperparameter constraint does not
//   exist verbatim in any prior experiment. This file freezes that integer
//   reformulation as the BATCH ORACLE; the only acceptable change is a
//   reviewed git commit. The structural BATCH property — a single pass over
//   the WHOLE corpus before any IDF² value can be queried — is preserved.
//
// FORMULA
//   df[t] = #{ d : t ∈ tokens(d) }
//   idf2(t) = (max(ilog2(N / max(df[t], 1)), 1))²       (all u32/u64)
//
// PUBLIC API
//   build_batch(token_sets) -> BatchIdf
// =============================================================================

use std::collections::HashMap;

pub struct BatchIdf {
    pub n_docs: u32,
    pub idf2: HashMap<u64, u64>,
}

/// BATCH IDF² — requires the entire corpus up-front.
/// `corpus_token_sets[i]` is the deduplicated u64 token set for document i.
pub fn build_batch(corpus_token_sets: &[Vec<u64>]) -> BatchIdf {
    let n = corpus_token_sets.len() as u32;
    let mut df: HashMap<u64, u32> = HashMap::new();
    for tokens in corpus_token_sets {
        for &t in tokens {
            *df.entry(t).or_insert(0) += 1;
        }
    }
    let mut idf2: HashMap<u64, u64> = HashMap::with_capacity(df.len());
    for (t, d) in df.iter() {
        let ratio = (n / (*d).max(1)).max(1);
        let lg = ratio.ilog2().max(1) as u64;
        idf2.insert(*t, lg * lg);
    }
    BatchIdf { n_docs: n, idf2 }
}
