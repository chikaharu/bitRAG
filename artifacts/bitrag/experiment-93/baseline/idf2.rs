// E93 baseline (extracted): batch IDF² computation.
//
// Source pedigree:
//   experiment-78/src/main.rs:94-110  (build_idf, idf2_weight)  --- float-based
//   experiment-82/src/main.rs:548-562 (idf2_per_bit)            --- per-bit u64
//
// This baseline file freezes the BATCH algorithm: a single pass over the
// entire corpus is required before any IDF² value can be queried.
//
// The integer-only reformulation used here mirrors E91/E80 conventions:
//   df[t] = Σ_d 1{t ∈ tokens(d)}
//   idf2(t) = (ilog2(N / max(df[t], 1)).max(1) as u64).pow(2)
// All arithmetic is u32/u64; no float, no learnable hyper-parameters.
//
// API surface intentionally mimics E78's `build_idf`: feed a corpus, get
// back a full lookup table.

use std::collections::HashMap;

pub struct BatchIdf {
    pub n_docs: u32,
    pub idf2: HashMap<u64, u64>,
}

/// Build IDF² in BATCH mode: requires the full corpus up-front.
/// `corpus_token_sets[i]` is the deduplicated token set for document i.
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
