// =============================================================================
// VERBATIM EXTRACT — experiment-80/src/main.rs lines 47-60
// =============================================================================
// Source pedigree (do NOT edit; copy-paste only).
// E80's xnor_spectrum operates on a single packed word stream W with
// neighbour-pair (W[i], W[(i+k) mod n]). E93 needs the spectrum of each
// document fingerprint vs the corpus prototype — a different shape.
// See ../xcorr.rs for the actual E93 batch oracle.
// =============================================================================
#![allow(dead_code)]

/// A[k] = Σ_i popcount( !(W[i] XOR W[(i+k) mod n]) )
fn xnor_spectrum(words: &[u64], kmax: usize) -> Vec<u64> {
    let n = words.len();
    let mut out = vec![0u64; kmax + 1];
    for k in 0..=kmax {
        let mut acc = 0u64;
        for i in 0..n {
            let j = (i + k) % n;
            acc += (!(words[i] ^ words[j])).count_ones() as u64;
        }
        out[k] = acc;
    }
    out
}
