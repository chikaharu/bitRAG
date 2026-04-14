/// 実験No.41: バイトgram n_min の最適化
///
/// E40 では常に n_min=1 だった。
/// n_min を 1〜8 に変えたとき、精度はどう変わるか？
///
/// 仮説: n=1,2 は英語ASCII文書では情報が少ない(全文書が同じ分布)
///       → n_min=3 以上から始めると衝突率が下がり精度が上がる？

use bitrag_core::bloom::*;

const CORPUS:       &str   = "corpus_en.txt";
const TOTAL_BITS:   usize  = 4096;
const SAMPLE_PAIRS: usize  = 1_000;
const QUERY_REPS:   usize  = 100;
const QUERY_TEXT:   &str   = "In the beginning God created heaven and earth";
const FIX_NMAX:     usize  = 8;
const REF_BITS:     usize  = 1 << 16;

fn main() {
    println!("=== 実験No.41: バイトgram n_min 最適化 ===\n");

    let (raw, ranges) = load_bytes(CORPUS);
    let docs: Vec<&[u8]> = ranges.iter().map(|r| &raw[r.clone()]).collect();
    let n = docs.len();
    println!("コーパス: {}文書\n", n);

    let pairs = lcg_pairs(n, SAMPLE_PAIRS);

    // 近似exact基準 (merged 1..32, REF_BITS)
    let ref_docs: Vec<Vec<u64>> = docs.iter()
        .map(|d| merged_filter(d, 1, 32, REF_BITS)).collect();
    let exact_j: Vec<f64> = pairs.iter()
        .map(|&(i,j)| jacc(&ref_docs[i], &ref_docs[j])).collect();

    // ── n_min sweep (n_max=FIX_NMAX 固定) ────────────────────────────────
    println!("── n_min sweep (n_max={}, {}bit) ──────────────────────────────────────",
        FIX_NMAX, TOTAL_BITS);
    println!("  n_min  n_max  n種  avg_gram  衝突率   speed(µs)  MAE      r");
    println!("  ───────────────────────────────────────────────────────────────────");

    for n_min in 1..=FIX_NMAX {
        let hd: Vec<Vec<u64>> = docs.iter()
            .map(|d| merged_filter(d, n_min, FIX_NMAX, TOTAL_BITS)).collect();
        let qv = merged_filter(QUERY_TEXT.as_bytes(), n_min, FIX_NMAX, TOTAL_BITS);
        let n_types = FIX_NMAX - n_min + 1;
        let avg_g = docs.iter()
            .map(|d| (n_min..=FIX_NMAX).map(|k| d.len().saturating_sub(k-1)).sum::<usize>())
            .sum::<usize>() / n;
        let col  = avg_col(&hd, TOTAL_BITS);
        let spd  = measure_speed(&qv, &hd, QUERY_REPS);
        let hj: Vec<f64> = pairs.iter().map(|&(i,j)| jacc(&hd[i],&hd[j])).collect();
        println!("  {:5}  {:5}  {:3}  {:8}   {:5.1}%   {:8.2}  {:7.5}  {:7.4}",
            n_min, FIX_NMAX, n_types, avg_g,
            col*100.0, spd, mae_v(&hj, &exact_j), pearson(&hj, &exact_j));
    }

    println!();

    // ── bit数 sweep で最良 n_min を確認 ──────────────────────────────────
    println!("── bit数 sweep (n_min=1 vs 3 vs 5, n_max={}) ──────────────────────────",
        FIX_NMAX);
    println!("  bits    n_min=1 r   n_min=3 r   n_min=5 r");
    println!("  ────────────────────────────────────────────");
    for &tb in &[256usize, 1024, 4096, 16384, 65536] {
        let r_vec: Vec<f64> = [1, 3, 5].iter().map(|&nm| {
            let hd: Vec<Vec<u64>> = docs.iter()
                .map(|d| merged_filter(d, nm, FIX_NMAX, tb)).collect();
            let qv = merged_filter(QUERY_TEXT.as_bytes(), nm, FIX_NMAX, tb);
            let hj: Vec<f64> = pairs.iter().map(|&(i,j)| jacc(&hd[i],&hd[j])).collect();
            let _ = measure_speed(&qv, &hd, 1); // warm-up
            pearson(&hj, &exact_j)
        }).collect();
        println!("  {:6}   {:8.4}    {:8.4}    {:8.4}", tb, r_vec[0], r_vec[1], r_vec[2]);
    }
}
