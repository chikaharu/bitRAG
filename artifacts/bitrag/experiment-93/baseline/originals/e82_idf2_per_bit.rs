// =============================================================================
// VERBATIM EXTRACT — experiment-82/src/main.rs lines 548-562
// =============================================================================
// Source pedigree (do NOT edit; copy-paste only).
// E82 computes IDF² PER BIT POSITION (b ∈ 0..64), not per token. E93 needs
// per-token IDF² because the document representation is a 3-gram FNV-1a
// hash set — there is no fixed bit-position semantics to apply this to.
// See ../idf2.rs for the per-token integer batch oracle E93 validates against.
// =============================================================================
#![allow(dead_code)]

fn idf2_per_bit(fps: &[u64]) -> [u64; 64] {
    let n = fps.len() as u32;
    let mut df = [0u32; 64];
    for &f in fps {
        for t in 0..64 {
            df[t] += ((f >> t) & 1) as u32;
        }
    }
    let mut idf2 = [0u64; 64];
    for t in 0..64 {
        let nf = (n - df[t]) as u64;
        idf2[t] = nf * nf;
    }
    idf2
}
