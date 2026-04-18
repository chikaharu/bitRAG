// =============================================================================
// VERBATIM EXTRACT — experiment-82/src/main.rs lines 564-574
// =============================================================================
// Source pedigree (do NOT edit; copy-paste only).
// E82's cyclic_spectrum is a PAIRWISE function between two specific u64s.
// E93 generalises it to a corpus-wide query-vs-prototype sum:
//   xcorr[k] = Σ_i popcount(fp_i ⊕ rotl(proto, k)),  proto = OR_i fp_i
// See ../xcorr.rs for the E93 batch oracle that uses this lineage.
// =============================================================================
#![allow(dead_code)]

fn xnor_match(a: u64, b: u64) -> u32 { (!(a ^ b)).count_ones() }
fn pop_dist(a: u64, b: u64) -> u32 { (a ^ b).count_ones() }
fn cyclic_spectrum(a: u64, b: u64, kmax: usize) -> Vec<u32> {
    (0..=kmax)
        .map(|k| xnor_match(a, b.rotate_left(k as u32)))
        .collect()
}
