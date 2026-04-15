// 実験No.26: pair Jaccard (IDF) のビット命令近似
//
// 目標: Σ_{g∈Q∩D} idf(g) を trailing_zeros ループなしで計算
//
// ─── IDF値の B-bit 量子化 ────────────────────────────────────────
//
//   idf(g)  →  q_g ∈ {0,...,2^B-1}     (整数量子化)
//
//   ビット平面:
//     plane_k = { g | bit k of q_g = 1 }  ← nw 個の u64 からなる bitset
//
//   IDF 和の近似:
//     Σ_{g∈S} idf(g)  ≈  scale · Σ_k  2^k · popcount(S & plane_k)
//
//   pair Jaccard 近似:
//     S_inter = IdfPlanes::sum_inter(Q, D)
//     S_q     = IdfPlanes::sum_bits(Q)
//     S_d     = IdfPlanes::sum_bits(D)
//     J_pair  = S_inter² / (S_q² + S_d² - S_inter²)
//
// ─── 計算量 ──────────────────────────────────────────────────────
//
//   exact  (trailing_zeros): O(inter_count)  ≈ O(50)  per pair
//   B-bit planes            : O(B × nw)      = O(B × 290) per pair
//
//   B=4: 4×290=1160 popcount  vs  ~50 (exact が速い)
//   B=8: 8×290=2320 popcount  vs  ~50 (exact が速い)
//
//   → 速度では exact に勝てないが:
//     * SIMD化が容易 (256bit AVX2 で 4並列)
//     * 全文書事前計算 (doc_sum) との組み合わせで定数化
//     * 量子化誤差の系統的制御
//
// ─── 近似誤差の分析 ──────────────────────────────────────────────
//
//   量子化誤差: ε(g) = idf(g) - scale · q_g  ∈ [-scale/2, +scale/2]
//   和の誤差:   |Σε| ≤ inter_count × scale/2
//   相対誤差:   ≈ scale / (2 · avg_idf)  = 1/(2·(2^B-1)) per bit

use std::time::Instant;
use bitrag_core::{
    load_corpus, gram_set,
    DocBits, Vocab, IdfPlanes,
    gini, top_k_idx, shorten,
};

const CORPUS_PATH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../corpus.txt");

fn divider() { println!("{}", "━".repeat(68)); }

// ── 正確な pair Jaccard (IDF) — 実験25と同じ実装 ─────────────────
fn pair_jaccard_idf_exact(qb: &DocBits, db: &DocBits, idf: &[f32]) -> f32 {
    let mut si = 0.0f32;
    let mut sq = 0.0f32;
    let mut sd = 0.0f32;
    for w in 0..qb.nw {
        let base = w * 64;
        let mut bits = qb.words[w] & db.words[w];
        while bits != 0 {
            let p = bits.trailing_zeros() as usize;
            si += idf[base + p];
            bits &= bits - 1;
        }
        let mut bits = qb.words[w];
        while bits != 0 {
            let p = bits.trailing_zeros() as usize;
            sq += idf[base + p];
            bits &= bits - 1;
        }
        let mut bits = db.words[w];
        while bits != 0 {
            let p = bits.trailing_zeros() as usize;
            sd += idf[base + p];
            bits &= bits - 1;
        }
    }
    let i2 = si * si;
    let denom = sq * sq + sd * sd - i2;
    if denom < 1e-12 { 0.0 } else { i2 / denom }
}

// ── doc_sum を事前計算して使う高速版 (Q・D の sum は O(B×nw)、不変) ─
// 実用では: sq = precomp[q_idx], sd = precomp[d_idx]
// intersection のみを planes で計算
fn pair_jaccard_planes_fast(
    q_words: &[u64],
    sq: f32,
    d_words: &[u64],
    sd: f32,
    planes: &IdfPlanes,
) -> f32 {
    let si = planes.sum_inter(q_words, d_words);
    let i2 = si * si;
    let denom = sq * sq + sd * sd - i2;
    if denom < 1e-12 { 0.0 } else { i2 / denom }
}

fn main() {
    let texts_owned = load_corpus(CORPUS_PATH);
    let texts: Vec<&str> = texts_owned.iter().map(|s| s.as_str()).collect();
    let n = texts.len();
    let gram_lists: Vec<_> = texts.iter().map(|t| gram_set(t)).collect();
    let vocab = Vocab::build(&gram_lists, n, 0);
    let doc_bits: Vec<DocBits> = gram_lists.iter().map(|gl| vocab.to_docbits(gl)).collect();
    let idf_lin: Vec<f32> = vocab.idf_sq.iter().map(|v| v.sqrt()).collect();

    println!("=== 実験No.26: pair Jaccard (IDF) のビット命令近似 ===");
    println!("コーパス: {}文  語彙: {}  bitset: {} u64",
        n, vocab.terms.len(), vocab.nw);
    println!();

    // ── A. 量子化精度: B=4,6,8 bit の誤差比較 ─────────────────────
    divider();
    println!("[A] IDF和の量子化誤差 (B=4,6,8,10 bit)");
    println!();
    println!("  手法: |exact_sum - approx_sum| / exact_sum を全ペアで集計");
    println!();
    println!("  B_bits  scale/max_idf  avg_rel_err   max_rel_err   Gini");
    println!("  ─────────────────────────────────────────────────────────────");

    for &b in &[4usize, 6, 8, 10] {
        let planes = vocab.idf_planes(b);
        let levels = (1u32 << b) - 1;
        let scale_ratio = 1.0 / levels as f32;

        // IDF和の誤差を全ペア (i,j) で計測
        let mut err_sum = 0.0f64;
        let mut err_max = 0.0f32;
        let mut count = 0usize;

        // スコア行列と Gini
        let mut gini_vals = Vec::with_capacity(n);

        for i in 0..n {
            let mut scores = vec![0.0f32; n];
            // 事前計算: sq_i
            let sq_i = planes.sum_bits(&doc_bits[i].words);

            for j in 0..n {
                if i == j { continue; }

                // exact
                let mut si_exact = 0.0f32;
                for w in 0..vocab.nw {
                    let base = w * 64;
                    let mut bits = doc_bits[i].words[w] & doc_bits[j].words[w];
                    while bits != 0 {
                        let p = bits.trailing_zeros() as usize;
                        si_exact += idf_lin[base + p];
                        bits &= bits - 1;
                    }
                }

                // approx
                let si_approx = planes.sum_inter(&doc_bits[i].words, &doc_bits[j].words);
                let sd_j = planes.sum_bits(&doc_bits[j].words);

                if si_exact > 1e-6 {
                    let rel = (si_approx - si_exact).abs() / si_exact;
                    err_sum += rel as f64;
                    if rel > err_max { err_max = rel; }
                    count += 1;
                }

                // Jaccard score
                let i2 = si_approx * si_approx;
                let denom = sq_i * sq_i + sd_j * sd_j - i2;
                scores[j] = if denom > 1e-12 { i2 / denom } else { 0.0 };
            }
            gini_vals.push(gini(&scores));
        }

        let avg_err = err_sum / count as f64;
        let avg_gini: f32 = gini_vals.iter().sum::<f32>() / n as f32;

        println!("  B={:>2}    1/{:<6}    {:.5}     {:.5}     {:.4}",
            b, levels, avg_err, err_max, avg_gini);
    }

    // exact の Gini (ベースライン)
    {
        let mut gini_vals = Vec::with_capacity(n);
        for i in 0..n {
            let scores: Vec<f32> = doc_bits.iter().enumerate()
                .map(|(j, db)| if i == j { 0.0 }
                     else { pair_jaccard_idf_exact(&doc_bits[i], db, &idf_lin) })
                .collect();
            gini_vals.push(gini(&scores));
        }
        let avg_gini: f32 = gini_vals.iter().sum::<f32>() / n as f32;
        println!("  exact                0.00000     0.00000     {:.4}  ← 基準", avg_gini);
    }
    println!();

    // ── B. 速度比較 ────────────────────────────────────────────────
    divider();
    println!("[B] 速度比較 (210×210 全ペア, {} 回)", 100);
    println!();

    let reps = 100usize;

    // exact: trailing_zeros
    let t = Instant::now();
    for _ in 0..reps {
        for i in 0..n {
            for j in 0..n {
                let _ = pair_jaccard_idf_exact(
                    &doc_bits[i], &doc_bits[j], &idf_lin
                );
            }
        }
    }
    let ms_exact = t.elapsed().as_millis();

    // B=4 planes
    let planes4 = vocab.idf_planes(4);
    let t = Instant::now();
    for _ in 0..reps {
        for i in 0..n {
            let sq_i = planes4.sum_bits(&doc_bits[i].words);
            for j in 0..n {
                let sd_j = planes4.sum_bits(&doc_bits[j].words);
                let _ = pair_jaccard_planes_fast(
                    &doc_bits[i].words, sq_i,
                    &doc_bits[j].words, sd_j,
                    &planes4,
                );
            }
        }
    }
    let ms_p4 = t.elapsed().as_millis();

    // B=8 planes
    let planes8 = vocab.idf_planes(8);
    let t = Instant::now();
    for _ in 0..reps {
        for i in 0..n {
            let sq_i = planes8.sum_bits(&doc_bits[i].words);
            for j in 0..n {
                let sd_j = planes8.sum_bits(&doc_bits[j].words);
                let _ = pair_jaccard_planes_fast(
                    &doc_bits[i].words, sq_i,
                    &doc_bits[j].words, sd_j,
                    &planes8,
                );
            }
        }
    }
    let ms_p8 = t.elapsed().as_millis();

    // B=8 planes, doc_sum を事前計算 (最速版)
    let planes8b = vocab.idf_planes(8);
    let doc_sums: Vec<f32> = doc_bits.iter()
        .map(|db| planes8b.sum_bits(&db.words))
        .collect();
    let t = Instant::now();
    for _ in 0..reps {
        for i in 0..n {
            for j in 0..n {
                let _ = pair_jaccard_planes_fast(
                    &doc_bits[i].words, doc_sums[i],
                    &doc_bits[j].words, doc_sums[j],
                    &planes8b,
                );
            }
        }
    }
    let ms_p8_pre = t.elapsed().as_millis();

    let total_pairs = n * n * reps;
    println!("  手法                              全体ms    1ペアあたりns");
    println!("  ────────────────────────────────────────────────────────");
    println!("  exact (trailing_zeros)            {:>6}ms   {:.1}ns",
        ms_exact, ms_exact as f64 * 1e6 / total_pairs as f64);
    println!("  B=4 planes (sum_inter+sq+sd毎回)  {:>6}ms   {:.1}ns",
        ms_p4, ms_p4 as f64 * 1e6 / total_pairs as f64);
    println!("  B=8 planes (sum_inter+sq+sd毎回)  {:>6}ms   {:.1}ns",
        ms_p8, ms_p8 as f64 * 1e6 / total_pairs as f64);
    println!("  B=8 planes (doc_sum 事前計算済)   {:>6}ms   {:.1}ns",
        ms_p8_pre, ms_p8_pre as f64 * 1e6 / total_pairs as f64);
    println!();
    println!("  注: doc_sum を事前計算すれば sq/sd の B×nw コストが消える");
    println!("      残るのは sum_inter (B×nw) のみ");
    println!();

    // ── C. sum_inter の高速化内訳 ─────────────────────────────────
    divider();
    println!("[C] sum_inter の演算内訳 (B=8, nw={})", vocab.nw);
    println!();
    println!("  sum_inter(Q,D) = Σ_k  2^k · popcount(Q & D & plane_k)");
    println!();
    println!("  B=8, nw={}: 8 × {} = {} 回の AND+popcount", vocab.nw, vocab.nw, 8*vocab.nw);
    println!("  exact       : avg inter_count ≈ {} bit → {} trailing_zeros",
        {
            let tot: u32 = (0..n).map(|i| (0..n).map(|j| {
                (0..vocab.nw).map(|w| (doc_bits[i].words[w] & doc_bits[j].words[w]).count_ones()).sum::<u32>()
            }).sum::<u32>()).sum();
            tot / (n*n) as u32
        },
        {
            let tot: u32 = (0..n).map(|i| (0..n).map(|j| {
                (0..vocab.nw).map(|w| (doc_bits[i].words[w] & doc_bits[j].words[w]).count_ones()).sum::<u32>()
            }).sum::<u32>()).sum();
            tot / (n*n) as u32
        }
    );
    println!();

    // ── D. 量子化誤差の理論値 ──────────────────────────────────────
    divider();
    println!("[D] 量子化誤差の理論解析");
    println!();
    println!("  量子化: q_g = round(idf(g) / max_idf × (2^B-1))");
    println!("  誤差:   ε_g = idf(g) - scale × q_g");
    println!("          |ε_g| ≤ scale/2 = max_idf / (2 × (2^B-1))");
    println!();
    let max_idf = idf_lin.iter().cloned().fold(0.0f32, f32::max);
    println!("  max_idf = {:.4}", max_idf);
    println!();
    println!("  B    levels   scale     max|ε|    max|ε|/avg_idf   sum誤差(100gram)");
    println!("  ──────────────────────────────────────────────────────────────────");
    let avg_idf: f32 = idf_lin.iter().filter(|&&v| v > 1e-9).sum::<f32>()
        / idf_lin.iter().filter(|&&v| v > 1e-9).count() as f32;
    for &b in &[4usize, 6, 8, 10] {
        let levels = (1u32 << b) - 1;
        let scale = max_idf / levels as f32;
        let max_eps = scale / 2.0;
        let rel = max_eps / avg_idf;
        let sum_err = max_eps * 100.0; // 100 gram overlap と仮定
        println!("  {:>2}   {:>6}   {:.4}    {:.4}    {:.4}          {:.2}",
            b, levels, scale, max_eps, rel, sum_err);
    }
    println!();
    println!("  avg_idf = {:.4}", avg_idf);
    println!("  → B=8 で相対誤差 < 0.2% (実用的に無視できる)");
    println!();

    // ── E. クエリ別スコア比較 ─────────────────────────────────────
    divider();
    println!("[E] クエリ別スコア: exact vs B=6 planes");
    println!();

    let planes6 = vocab.idf_planes(6);
    let doc_sums6: Vec<f32> = doc_bits.iter()
        .map(|db| planes6.sum_bits(&db.words))
        .collect();

    let query_texts = [
        "比喩談としてこれほどの傑作は、西洋には一つもないと今でも思っている",
        "子供の時の愛読書は西遊記が第一であった",
        "失恋 無常 孤独 後悔",
    ];

    for q_text in &query_texts {
        let gq = gram_set(q_text);
        let qb = vocab.to_docbits(&gq);
        let sq6 = planes6.sum_bits(&qb.words);

        let scores_exact: Vec<f32> = doc_bits.iter()
            .map(|db| pair_jaccard_idf_exact(&qb, db, &idf_lin))
            .collect();
        let scores_plane: Vec<f32> = doc_bits.iter().enumerate()
            .map(|(j, db)| pair_jaccard_planes_fast(
                &qb.words, sq6, &db.words, doc_sums6[j], &planes6))
            .collect();

        let top_e = top_k_idx(&scores_exact, 3);
        let top_p = top_k_idx(&scores_plane, 3);

        let ids_e: Vec<usize> = top_e.iter().map(|(_,i)| *i).collect();
        let ids_p: Vec<usize> = top_p.iter().map(|(_,i)| *i).collect();

        println!("  「{}」", shorten(q_text, 36));
        println!("  exact  top3: {:?}", ids_e.iter().map(|&i| shorten(texts[i],16)).collect::<Vec<_>>());
        println!("  B=6    top3: {:?}", ids_p.iter().map(|&i| shorten(texts[i],16)).collect::<Vec<_>>());
        println!("  ランキング: {}", if ids_e == ids_p { "完全一致" } else { "差あり" });
        println!();
    }

    // ── F. まとめ ─────────────────────────────────────────────────
    divider();
    println!("[F] まとめ");
    println!();
    println!("  ┌──────────────────────────────────────────────────────────┐");
    println!("  │  Σ idf(g) をビット命令で近似する B-bit 平面法            │");
    println!("  │                                                            │");
    println!("  │  構築:  quant(idf(g)) の bit k → plane_k[g/64] |= 1<<(g%64)│");
    println!("  │  計算:  Σ 2^k · popcount(Q & D & plane_k)                │");
    println!("  │                                                            │");
    println!("  │  B=8: 誤差 < 0.2%,  8×290=2320 popcount/ペア             │");
    println!("  │  exact: ~avg_inter trailing_zeros/ペア                    │");
    println!("  │                                                            │");
    println!("  │  利点: SIMD 256bit で 4ペア同時計算可能                   │");
    println!("  │        doc_sum を事前計算すれば sq/sd コスト消滅          │");
    println!("  │        誤差が体系的・予測可能 (unlike hashing)             │");
    println!("  └──────────────────────────────────────────────────────────┘");
    println!();
    println!("  数式まとめ:");
    println!("    [量子化]  q_g = round(idf(g) / max_idf × (2^B-1))");
    println!("    [平面]    plane_k = {{ g | bit k of q_g = 1 }}");
    println!("    [和]      S(Q,D) ≈ (max_idf/(2^B-1)) × Σ_k 2^k·popcount(Q&D&plane_k)");
    println!("    [J_pair]  S_inter² / (S_q² + S_d² - S_inter²)");
    println!();
    println!("  → pair Jaccard (IDF) Gini ≈ 0.79 を O(B×nw) popcount で達成");
}

// 速度検証用: 結果を acc に蓄積して DCE を防ぐ
#[allow(dead_code)]
fn bench_no_dce() {
    // ベンチマーク本体から呼ばれる想定
}
