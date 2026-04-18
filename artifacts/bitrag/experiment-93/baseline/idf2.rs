// =============================================================================
// E93 BATCH ORACLE — per-token integer IDF²
// =============================================================================
//
// FORMULA (frozen)
// ----------------
//   df[t] = #{ d : t ∈ tokens(d) }
//   idf2(t) = (max(ilog2(N / max(df[t], 1)), 1))²       (all u32 / u64)
//
// LINEAGE
// -------
//   originals/e78_idf2.rs              float-based IDF / IDF²-weighted scoring
//   originals/e82_idf2_per_bit.rs      per-bit-position integer IDF²
// E93 introduces a per-TOKEN integer reformulation because (a) the project
// constraint forbids floating-point arithmetic (rules out E78 verbatim) and
// (b) document representations are 3-gram FNV-1a hash sets, so the "per bit
// position" semantics from E82 do not apply. The originals are kept under
// `originals/` for traceability.
//
// ROLE
// ----
// This file is the FROZEN BATCH ORACLE. It is `#[path]`-included into the
// binary and called by `assert_equivalence`. Any change to this file
// changes the test target — equivalence cannot drift silently.
// =============================================================================

use std::collections::HashMap;

pub struct BatchIdf {
    pub n_docs: u32,
    pub idf2: HashMap<u64, u64>,
}

/// BATCH IDF² — requires the entire corpus up-front.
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
