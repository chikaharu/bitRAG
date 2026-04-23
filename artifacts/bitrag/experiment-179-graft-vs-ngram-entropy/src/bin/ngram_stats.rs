// E179: コーパスの 4-gram 統計を出力する。
// 第 1 引数: コーパス名 (law | rust | mixture | mix:<p_law_percent>)
//   mix:<p>  ... law p% / rust (100-p)% Bresenham インタリーブ (Task 14 sweep)
//
// 出力 (TSV):
//   STATS\t<corpus>\tN_docs\tT_tokens\tV_n\thapax_frac_ppm\tH_bits_milli\talpha_milli

#[path = "../loader.rs"] mod loader;

use std::collections::HashMap;
use bitrag_core::ngram::ngrams;

const N: usize = 4;

fn main() {
    let corpus = std::env::args().nth(1).expect("usage: e179-ngram-stats <corpus>");
    let docs = loader::load(&corpus);

    let mut counts: HashMap<String, u64> = HashMap::new();
    let mut total: u64 = 0;
    for d in &docs {
        for g in ngrams(d, N) {
            *counts.entry(g).or_insert(0) += 1;
            total += 1;
        }
    }
    let v_n = counts.len() as u64;
    let hapax = counts.values().filter(|&&c| c == 1).count() as u64;
    let hapax_ppm = if v_n == 0 { 0 } else { hapax * 1_000_000 / v_n };

    // Shannon entropy in bits, integer milli-bit (×1000).
    let t = total as f64;
    let mut h_bits = 0.0f64;
    for &c in counts.values() {
        let p = (c as f64) / t;
        h_bits -= p * p.log2();
    }
    let h_milli = (h_bits * 1000.0).round() as u64;

    // Zipf exponent α: log10(c_r) = -α log10(r) + b
    // least-squares slope on ranks 1..K (K = min(V, 1000), K >= 10).
    let mut counts_sorted: Vec<u64> = counts.values().copied().collect();
    counts_sorted.sort_unstable_by(|a, b| b.cmp(a));
    let k = counts_sorted.len().min(1000).max(1);
    let mut sx = 0.0f64; let mut sy = 0.0f64;
    let mut sxx = 0.0f64; let mut sxy = 0.0f64;
    for r in 1..=k {
        let x = (r as f64).log10();
        let y = (counts_sorted[r - 1] as f64).log10();
        sx += x; sy += y; sxx += x * x; sxy += x * y;
    }
    let kf = k as f64;
    let denom = kf * sxx - sx * sx;
    let slope = if denom.abs() < 1e-12 { 0.0 } else { (kf * sxy - sx * sy) / denom };
    let alpha = -slope;
    let alpha_milli = (alpha * 1000.0).round() as i64;

    println!(
        "STATS\t{}\tN_docs={}\tT_tokens={}\tV_n={}\thapax_frac_ppm={}\tH_bits_milli={}\talpha_milli={}",
        corpus, docs.len(), total, v_n, hapax_ppm, h_milli, alpha_milli,
    );
}
