// =============================================================================
// E93 BASELINE — batch self-cyclic XCORR spectrum (FROZEN reference module)
// =============================================================================
//
// PROVENANCE
// ----------
// This module is the canonical BATCH form against which `experiment-93/src/main.rs`
// asserts bit-equivalence. It is included into the binary verbatim via
// `#[path = "../baseline/xcorr.rs"] mod baseline_xcorr;` so the runtime
// equivalence test exercises THIS file directly.
//
// Lineage:
//   experiment-80/src/main.rs:48        xnor_spectrum(words, kmax)   (XNOR over a word stream)
//   experiment-82/src/main.rs:570-574   cyclic_spectrum(a, b, kmax)  (between two u64s)
//
// Why this is not a byte-identical `cp` of any single source:
//   E80's `xnor_spectrum` operates on a packed word stream (k up to 512);
//   E82's `cyclic_spectrum` is a pairwise function between two u64s. Neither
//   computes the per-document SELF-cyclic-autocorrelation summed across the
//   whole corpus that E93 needs. This file freezes the integer summation:
//
//   xcorr[k] = Σ_{i ∈ corpus} popcount( fp_i ⊕ rotate_left(fp_i, k) ),  k ∈ 0..64
//
// PUBLIC API
//   xcorr_batch(fps) -> [u64; 64]
// =============================================================================

pub fn xcorr_batch(fps: &[u64]) -> [u64; 64] {
    let mut acc = [0u64; 64];
    for &fp in fps {
        for k in 0..64u32 {
            let r = fp.rotate_left(k);
            acc[k as usize] += (fp ^ r).count_ones() as u64;
        }
    }
    acc
}
