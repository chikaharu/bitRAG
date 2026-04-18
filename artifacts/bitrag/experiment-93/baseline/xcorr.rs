// E93 baseline (extracted): batch cyclic XCORR spectrum.
//
// Source pedigree:
//   experiment-80/src/main.rs    (XNOR cyclic auto-correlation spectrum)
//   experiment-82/src/main.rs:570-574 (cyclic_spectrum)
//
// Self-cyclic-autocorrelation per document, summed across the corpus:
//   xcorr[k] = Σ_i popcount( fp_i ⊕ rotate_left(fp_i, k) )       k ∈ 0..64
//
// This baseline file freezes the BATCH algorithm: the entire corpus must be
// materialised as `fps: &[u64]` before the spectrum can be produced.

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
