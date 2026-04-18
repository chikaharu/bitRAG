// =============================================================================
// E93 BATCH ORACLE — corpus-vs-prototype cyclic XCORR spectrum
// =============================================================================
//
// FORMULA (frozen)
// ----------------
//   proto   = OR_{i ∈ corpus} fp_i
//   xcorr[k] = Σ_{i ∈ corpus} popcount( fp_i ⊕ rotate_left(proto, k) ),  k ∈ 0..64
//
// LINEAGE
// -------
//   originals/e80_xnor_spectrum.rs    pairwise XNOR over a word stream
//   originals/e82_cyclic_spectrum.rs  pairwise cyclic spectrum between 2 u64s
// E93 generalises these into a query-vs-prototype sum: each document's
// fingerprint is correlated against the cyclically-rotated MONOTONIC OR of
// the entire corpus. This makes incremental update non-trivial because
// `proto` evolves as documents arrive — see `IncrementalXcorr` in
// `src/main.rs` for the algebraic decomposition that achieves bit-equality.
//
// ROLE
// ----
// This file is the FROZEN BATCH ORACLE. It is `#[path]`-included into the
// binary and called by `assert_equivalence`. Any change to this file
// changes the test target — equivalence cannot drift silently.
// =============================================================================

pub fn xcorr_batch(fps: &[u64]) -> [u64; 64] {
    let proto: u64 = fps.iter().fold(0u64, |a, b| a | b);
    let mut acc = [0u64; 64];
    for &fp in fps {
        for k in 0..64u32 {
            let p_k = proto.rotate_left(k);
            acc[k as usize] += (fp ^ p_k).count_ones() as u64;
        }
    }
    acc
}
