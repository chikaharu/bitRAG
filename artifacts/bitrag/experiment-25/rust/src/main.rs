// 実験No.25: ペア空間スコア |Pq ∩ Pi|
//
// 定義:
//   Pq = {(a,b) | a ∈ Gq, b ∈ Gq}
//   Pi = {(a,b) | a ∈ Gi, b ∈ Gi}
//   score = |Pq ∩ Pi|
//
// 定理 (代数的証明):
//   (a,b) ∈ Pq ∩ Pi ⟺ a ∈ (Gq∩Gi) ∧ b ∈ (Gq∩Gi)
//   ∴ |Pq ∩ Pi| = |Gq ∩ Gi|²
//
// 核心:
//   raw score   : inter²           ← 標準 Jaccard 分子の二乗
//   pair Jaccard: inter² / (|Q|² + |D|² - inter²)
//   IDF版       : (Σ idf)²  /  ((ΣQ idf)² + (ΣD idf)² - (Σ idf)²)
//
// 問い: Pair Jaccard は standard Jaccard より hub を抑制するか?

use bitrag_core::{load_corpus, gram_set, DocBits, Vocab, gini, top_k_idx, shorten};

const CORPUS_PATH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../corpus.txt");

fn divider() { println!("{}", "━".repeat(66)); }

// ── pair Jaccard (binary) ─────────────────────────────────────────
// score = inter² / (nq² + nd² - inter²)
fn pair_jaccard(qb: &DocBits, db: &DocBits) -> f32 {
    let mut inter = 0u32;
    let mut nq = 0u32;
    let mut nd = 0u32;
    for i in 0..qb.nw {
        inter += (qb.words[i] & db.words[i]).count_ones();
        nq    += qb.words[i].count_ones();
        nd    += db.words[i].count_ones();
    }
    let i2 = (inter * inter) as f32;
    let q2 = (nq * nq) as f32;
    let d2 = (nd * nd) as f32;
    let denom = q2 + d2 - i2;
    if denom < 1e-9 { 0.0 } else { i2 / denom }
}

// ── standard Jaccard (binary) ─────────────────────────────────────
fn jaccard_bin(qb: &DocBits, db: &DocBits) -> f32 {
    let mut inter = 0u32;
    let mut union_ = 0u32;
    for i in 0..qb.nw {
        inter  += (qb.words[i] & db.words[i]).count_ones();
        union_ += (qb.words[i] | db.words[i]).count_ones();
    }
    if union_ == 0 { 0.0 } else { inter as f32 / union_ as f32 }
}

// ── IDF 加重 pair Jaccard ─────────────────────────────────────────
// score = (Σ_{g∈Q∩D} idf)² / ((Σ_Q idf)² + (Σ_D idf)² - (Σ_{Q∩D} idf)²)
fn pair_jaccard_idf(qb: &DocBits, db: &DocBits, idf: &[f32]) -> f32 {
    let mut sum_inter = 0.0f32;
    let mut sum_q = 0.0f32;
    let mut sum_d = 0.0f32;
    for w in 0..qb.nw {
        let base = w * 64;
        // intersection
        let mut bits = qb.words[w] & db.words[w];
        while bits != 0 {
            let pos = bits.trailing_zeros() as usize;
            sum_inter += idf[base + pos];
            bits &= bits - 1;
        }
        // Q のみ
        let mut bits = qb.words[w];
        while bits != 0 {
            let pos = bits.trailing_zeros() as usize;
            sum_q += idf[base + pos];
            bits &= bits - 1;
        }
        // D のみ
        let mut bits = db.words[w];
        while bits != 0 {
            let pos = bits.trailing_zeros() as usize;
            sum_d += idf[base + pos];
            bits &= bits - 1;
        }
    }
    let i2 = sum_inter * sum_inter;
    let q2 = sum_q * sum_q;
    let d2 = sum_d * sum_d;
    let denom = q2 + d2 - i2;
    if denom < 1e-12 { 0.0 } else { i2 / denom }
}

// ── standard IDF Jaccard (比較ベース) ────────────────────────────
fn jaccard_idf(qb: &DocBits, db: &DocBits, idf: &[f32]) -> f32 {
    let mut sum_inter = 0.0f32;
    let mut sum_union = 0.0f32;
    for w in 0..qb.nw {
        let base = w * 64;
        let mut bits = qb.words[w] & db.words[w];
        while bits != 0 {
            let p = bits.trailing_zeros() as usize;
            sum_inter += idf[base + p];
            bits &= bits - 1;
        }
        let mut bits = qb.words[w] | db.words[w];
        while bits != 0 {
            let p = bits.trailing_zeros() as usize;
            sum_union += idf[base + p];
            bits &= bits - 1;
        }
    }
    if sum_union < 1e-12 { 0.0 } else { sum_inter / sum_union }
}

fn main() {
    let texts_owned = load_corpus(CORPUS_PATH);
    let texts: Vec<&str> = texts_owned.iter().map(|s| s.as_str()).collect();
    let n = texts.len();
    let gram_lists: Vec<_> = texts.iter().map(|t| gram_set(t)).collect();
    let vocab = Vocab::build(&gram_lists, n, 0);
    let doc_bits: Vec<DocBits> = gram_lists.iter().map(|gl| vocab.to_docbits(gl)).collect();
    let idf_lin: Vec<f32> = vocab.idf_sq.iter().map(|v| v.sqrt()).collect();

    println!("=== 実験No.25: ペア空間スコア |Pq ∩ Pi| ===");
    println!("コーパス: {}文  語彙: {}  bitset: {} u64",
        n, vocab.terms.len(), vocab.nw);
    println!();

    // ── A. 恒等式の検証 ─────────────────────────────────────────
    divider();
    println!("[A] 定理検証: |Pq ∩ Pi| = |Gq ∩ Gi|²");
    println!();
    println!("  代数的証明:");
    println!("    (a,b) ∈ Pq ∩ Pi");
    println!("    ⟺ a ∈ Gq ∧ b ∈ Gq ∧ a ∈ Gi ∧ b ∈ Gi");
    println!("    ⟺ a ∈ (Gq ∩ Gi)  ∧  b ∈ (Gq ∩ Gi)");
    println!("    ∴ |Pq ∩ Pi| = |Gq ∩ Gi|²");
    println!();
    println!("  数値確認 (最初の3ペア):");

    for i in 0..3 {
        for j in 0..3 {
            if i == j { continue; }
            let gi: std::collections::HashSet<_> =
                gram_lists[i].iter().map(|s| s.as_str()).collect();
            let gj: std::collections::HashSet<_> =
                gram_lists[j].iter().map(|s| s.as_str()).collect();

            // ブルートフォース |Pi ∩ Pj|
            let mut pair_count = 0usize;
            for &a in &gi {
                for &b in &gi {
                    if gj.contains(a) && gj.contains(b) {
                        pair_count += 1;
                    }
                }
            }
            let inter = gi.intersection(&gj).count();

            println!("    docs ({},{}): inter={:>4}  inter²={:>8}  |Pq∩Pi|={:>8}  一致:{}",
                i, j, inter, inter * inter, pair_count,
                if pair_count == inter * inter { "✓" } else { "✗" });
        }
    }
    println!();

    // ── B. 4手法の Gini 比較 ────────────────────────────────────
    divider();
    println!("[B] 4手法の Gini 比較 (全 {}×{} スコア行列)", n, n);
    println!();

    let methods: &[(&str, fn(&DocBits, &DocBits, &[f32]) -> f32)] = &[
        ("binary Jaccard      ", |q, d, _| jaccard_bin(q, d)),
        ("IDF Jaccard         ", |q, d, idf| jaccard_idf(q, d, idf)),
        ("pair Jaccard (bin)  ", |q, d, _| pair_jaccard(q, d)),
        ("pair Jaccard (IDF)  ", |q, d, idf| pair_jaccard_idf(q, d, idf)),
    ];

    for (name, score_fn) in methods {
        let mut gini_vals = Vec::with_capacity(n);
        for i in 0..n {
            let scores: Vec<f32> = doc_bits.iter()
                .enumerate()
                .map(|(j, db)| if i == j { 0.0 } else { score_fn(&doc_bits[i], db, &idf_lin) })
                .collect();
            gini_vals.push(gini(&scores));
        }
        let avg_gini: f32 = gini_vals.iter().sum::<f32>() / n as f32;
        let max_gini = gini_vals.iter().cloned().fold(f32::NEG_INFINITY, f32::max);
        println!("  {}  avg_Gini={:.4}  max={:.4}", name, avg_gini, max_gini);
    }
    println!();

    // ── C. pair Jaccard の数学的性質 ────────────────────────────
    divider();
    println!("[C] pair Jaccard の数学的性質");
    println!();
    println!("  binary Jaccard:  J  = inter     / (nq + nd - inter)");
    println!("  pair   Jaccard:  J² = inter²    / (nq² + nd² - inter²)");
    println!();
    println!("  関係:");
    println!("    J  = x    where x = inter/(nq+nd-inter) ∈ [0,1]");
    println!("    J² = f(nq,nd,inter)  ≠ x²  一般に");
    println!();
    println!("  大文書ペナルティ比較 (inter固定, ndを変化):");
    println!("  inter  nq   nd     J_bin   J_pair   差(J_bin - J_pair)");
    println!("  ──────────────────────────────────────────────────────────");

    // J_bin = inter/(nq+nd-inter),  J_pair = inter²/(nq²+nd²-inter²)
    let nq_fixed = 20u32;
    for &(inter, nd) in &[(10u32,20u32),(10,50),(10,100),(10,200),(10,500),(20,20)] {
        let j_bin = inter as f32 / (nq_fixed + nd - inter) as f32;
        let i2 = (inter*inter) as f32;
        let q2 = (nq_fixed*nq_fixed) as f32;
        let d2 = (nd*nd) as f32;
        let j_pair = i2 / (q2 + d2 - i2);
        println!("  {:>5}  {:>3}  {:>3}    {:.4}   {:.4}   {:+.4}",
            inter, nq_fixed, nd, j_bin, j_pair, j_bin - j_pair);
    }
    println!();
    println!("  → 大文書 (nd >> nq) で J_pair は J_bin より大幅に小さい");
    println!("  → pair Jaccard はハブ (大文書) をより強くペナルティ");
    println!();

    // ── D. ハブ抑制の定量評価 ───────────────────────────────────
    divider();
    println!("[D] ハブ文書への感度比較");
    println!();

    // 最大文書 (hub) を特定
    let hub_idx = gram_lists.iter().enumerate()
        .max_by_key(|(_, g)| g.len())
        .map(|(i, _)| i)
        .unwrap();
    let hub_size = gram_lists[hub_idx].len();
    let avg_size: f32 = gram_lists.iter().map(|g| g.len() as f32).sum::<f32>() / n as f32;
    println!("  ハブ文書: idx={} |G|={} (平均 {:.1})", hub_idx, hub_size, avg_size);
    println!("  → ハブ行の平均スコアが高いほどハブ問題が大きい");
    println!();

    for (name, score_fn) in methods {
        let hub_scores: Vec<f32> = doc_bits.iter()
            .enumerate()
            .map(|(j, db)| if j == hub_idx { 0.0 }
                           else { score_fn(&doc_bits[hub_idx], db, &idf_lin) })
            .collect();
        let avg: f32 = hub_scores.iter().sum::<f32>() / (n - 1) as f32;
        let nonzero = hub_scores.iter().filter(|&&s| s > 1e-6).count();
        println!("  {}  hub avg_score={:.5}  hits={}", name, avg, nonzero);
    }
    println!();

    // ── E. クエリ別ランキング比較 ────────────────────────────────
    divider();
    println!("[E] クエリ別ランキング (binary vs pair Jaccard)");
    println!();

    let query_texts = [
        "比喩談としてこれほどの傑作は、西洋には一つもないと今でも思っている",
        "子供の時の愛読書は西遊記が第一であった",
        "失恋 無常 孤独 後悔",
    ];

    for q_text in &query_texts {
        let gq = gram_set(q_text);
        let qb = vocab.to_docbits(&gq);

        let scores_bin: Vec<f32> = doc_bits.iter().map(|db| jaccard_bin(&qb, db)).collect();
        let scores_pair: Vec<f32> = doc_bits.iter().map(|db| pair_jaccard(&qb, db)).collect();

        let top_bin = top_k_idx(&scores_bin, 3);
        let top_pair = top_k_idx(&scores_pair, 3);

        println!("  「{}」", shorten(q_text, 40));

        print!("  binary top3:");
        for (sc, i) in &top_bin {
            print!("  [{:.4}] {}", sc, shorten(texts[*i], 20));
        }
        println!();

        print!("  pair   top3:");
        for (sc, i) in &top_pair {
            print!("  [{:.4}] {}", sc, shorten(texts[*i], 20));
        }
        println!();

        // 順位変化チェック
        let bin_ids: Vec<usize> = top_bin.iter().map(|(_,i)| *i).collect();
        let pair_ids: Vec<usize> = top_pair.iter().map(|(_,i)| *i).collect();
        if bin_ids == pair_ids {
            println!("  → ランキング順序: 同一 (スコア値のみ変化)");
        } else {
            println!("  → ランキング順序: 変化あり");
        }
        println!();
    }

    // ── F. 重要な発見まとめ ──────────────────────────────────────
    divider();
    println!("[F] 重要発見まとめ");
    println!();
    println!("  1. 恒等式 (代数的)");
    println!("     |Pq ∩ Pi| = |Gq ∩ Gi|²");
    println!("     → raw score は standard intersection の二乗");
    println!("     → raw ランキング順序は binary intersection と完全一致");
    println!();
    println!("  2. pair Jaccard は新しい正規化");
    println!("     J_pair = inter² / (nq² + nd² - inter²)");
    println!("     J_bin  = inter  / (nq  + nd  - inter)");
    println!("     → 大文書に対するペナルティが J_bin より強い (∝ nd²)");
    println!("     → ハブ抑制効果が理論的に保証");
    println!();
    println!("  3. IDF² 加重拡張");
    println!("     Pq_idf = {{(a,b,w) | w=idf(a)·idf(b)}}");
    println!("     score  = (Σ_{{g∈Q∩D}} idf(g))²  /  ((ΣQ)² + (ΣD)² - (Σ_{{Q∩D}})²)");
    println!();
    println!("  4. 計算コスト: O(V/64) = O(290) — standard Jaccard と同じ");
    println!("     bit演算の後 inter, nq, nd を二乗するだけ");
    println!();
    println!("  5. Gini への影響");
    println!("     → pair Jaccard のハブペナルティが Gini に効くか否かは");
    println!("        上記 [B] セクションで実測");
}
