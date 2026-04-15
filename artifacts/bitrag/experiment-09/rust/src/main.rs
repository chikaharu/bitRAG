// 実験No.9: クエリ×vocab 類似度行列 S、Gram行列 G = S·Sᵀ、G² = G·G
//
// S[q, v]    = Jaccard(chars(q), chars(v))
// G[q1, q2]  = Σ_v  S[q1,v] · S[q2,v]     (vocab 空間での内積 = Gram行列)
// G²[q1, q2] = Σ_q' G[q1,q'] · G[q',q2]   (2-hop 伝播)

use std::collections::{BTreeSet, HashMap, HashSet};

// ── utils ─────────────────────────────────────────────────────────

fn chars_set(s: &str) -> HashSet<char> { s.chars().collect() }

fn jaccard(a: &str, b: &str) -> f64 {
    let ca = chars_set(a);
    let cb = chars_set(b);
    let i = ca.intersection(&cb).count();
    let u = ca.union(&cb).count();
    if u == 0 { 0.0 } else { i as f64 / u as f64 }
}

fn ngrams(text: &str, n: usize) -> Vec<String> {
    let ch: Vec<char> = text.chars().collect();
    if ch.len() < n { return vec![]; }
    (0..=ch.len()-n).map(|i| ch[i..i+n].iter().collect()).collect()
}

fn grams(text: &str) -> BTreeSet<String> {
    let mut g = BTreeSet::new();
    for n in [1usize, 2, 3] {
        for x in ngrams(&text.replace(' ', ""), n) { g.insert(x); }
    }
    g
}

fn build_idf(docs: &[BTreeSet<String>]) -> HashMap<String, f64> {
    let n = docs.len() as f64;
    let mut df: HashMap<String, usize> = HashMap::new();
    for doc in docs {
        for g in doc { *df.entry(g.clone()).or_default() += 1; }
    }
    df.into_iter()
        .map(|(g, f)| (g, ((n+1.0)/(f as f64+1.0)).ln() + 1.0))
        .collect()
}

// ── 行列演算 ──────────────────────────────────────────────────────

/// S[qi][vj] = Jaccard(q_gram[qi], vocab[vj])
fn build_s(query_grams: &[String], vocab: &[String]) -> Vec<Vec<f64>> {
    query_grams.iter().map(|q|
        vocab.iter().map(|v| jaccard(q, v)).collect()
    ).collect()
}

/// G = S · Sᵀ  → shape [m×m]  (m = |query_grams|)
fn mat_mul_transpose(s: &[Vec<f64>]) -> Vec<Vec<f64>> {
    let m = s.len();
    let n = s[0].len();
    let mut g = vec![vec![0.0f64; m]; m];
    for i in 0..m {
        for j in 0..=i {         // 対称行列なので下三角のみ計算
            let dot: f64 = (0..n).map(|k| s[i][k] * s[j][k]).sum();
            g[i][j] = dot;
            g[j][i] = dot;
        }
    }
    g
}

/// G² = G · G  → shape [m×m]
fn mat_sq(g: &[Vec<f64>]) -> Vec<Vec<f64>> {
    let m = g.len();
    let mut g2 = vec![vec![0.0f64; m]; m];
    for i in 0..m {
        for j in 0..=i {
            let dot: f64 = (0..m).map(|k| g[i][k] * g[k][j]).sum();
            g2[i][j] = dot;
            g2[j][i] = dot;
        }
    }
    g2
}

// ── 表示ヘルパー ──────────────────────────────────────────────────

/// m×m 行列をブロックごとに表示（対角 + クラスタ間平均）
fn print_block_summary(label: &str, mat: &[Vec<f64>], grams: &[String], clusters: &[(&str, Vec<usize>)]) {
    println!("── {} ブロック平均 ──", label);
    let w = 12usize;
    // ヘッダ
    print!("{:<10}", "");
    for (name, _) in clusters { print!("{:>w$}", name); }
    println!();
    for (r_name, r_idx) in clusters {
        print!("{:<10}", r_name);
        for (_, c_idx) in clusters {
            let vals: Vec<f64> = r_idx.iter().flat_map(|&i|
                c_idx.iter().map(move |&j| mat[i][j])
            ).collect();
            let avg = if vals.is_empty() { 0.0 } else { vals.iter().sum::<f64>() / vals.len() as f64 };
            print!("{:>w$.3}", avg);
        }
        println!("  ({})", r_name);
    }
    println!();

    // 対角の最大gramを表示
    println!("  対角 {}[q,q]（自己共鳴強度）:", label);
    let mut diag: Vec<(f64, &str)> = grams.iter().enumerate()
        .map(|(i, g)| (mat[i][i], g.as_str()))
        .collect();
    diag.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());
    for (val, g) in diag.iter().take(8) {
        println!("    {:<10} {:.3}", g, val);
    }
    println!();
}

/// 非対角の上位 top-k エントリを表示（クラスタ間の橋）
fn print_topk_offdiag(label: &str, mat: &[Vec<f64>], grams: &[String], k: usize) {
    println!("── {} 非対角上位{}（クラスタ間の橋） ──", label, k);
    let mut entries: Vec<(f64, usize, usize)> = vec![];
    for i in 0..grams.len() {
        for j in 0..i {
            entries.push((mat[i][j], i, j));
        }
    }
    entries.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());
    for (val, i, j) in entries.iter().take(k) {
        println!("  {:>8} ↔ {:<8}  {:.3}", grams[*i], grams[*j], val);
    }
    println!();
}

// ── リスコアリング ────────────────────────────────────────────────

/// G² 対角を重みとして soft_max をリスコアリング
fn g2_rescore(
    query_grams: &[String],
    doc_grams: &BTreeSet<String>,
    idf: &HashMap<String, f64>,
    g2_diag: &[f64],
    threshold: f64,
) -> f64 {
    let total_weight: f64 = g2_diag.iter().sum::<f64>().max(1e-9);
    query_grams.iter().enumerate().map(|(qi, q)| {
        let w = g2_diag[qi] / total_weight;   // G²対角で正規化した重み
        let best = doc_grams.iter()
            .map(|v| {
                let s = if q == v { 1.0 } else { jaccard(q, v) };
                if s >= threshold { s * idf.get(v).copied().unwrap_or(0.0) } else { 0.0 }
            })
            .fold(0.0_f64, f64::max);
        w * best
    }).sum()
}

// ── main ──────────────────────────────────────────────────────────

fn main() {
    let texts = vec![
        "水滸伝 西遊記 の 物語",
        "水滸伝 の 英雄 たち",
        "西遊記 は 旅 と 冒険",
        "比喩 と 象徴 の 物語",
        "芥川 の 文学 的 比喩 表現",
        "水滸 の 戦士 と 遊記",
        "ノイズ だ これは 無関係",
    ];

    let query = "水滸伝 西遊記 比喩";
    let threshold = 0.4;

    let doc_grams: Vec<BTreeSet<String>> = texts.iter().map(|t| grams(t)).collect();
    let idf = build_idf(&doc_grams);

    // vocab = 全gram
    let vocab: Vec<String> = {
        let mut v: BTreeSet<String> = BTreeSet::new();
        for dg in &doc_grams { for g in dg { v.insert(g.clone()); } }
        v.into_iter().collect()
    };

    // クエリgramのうち2文字以上のみ表示・計算対象（1文字は多すぎる）
    let all_gq: BTreeSet<String> = grams(query);
    let qg_list: Vec<String> = all_gq.iter()
        .filter(|g| g.chars().count() >= 2)
        .cloned()
        .collect();

    println!("=== 実験No.9: S·Sᵀ Gram行列 と G² ===");
    println!("クエリ: \"{}\"  使用クエリgram(≥2字): {}  vocab: {}",
        query, qg_list.len(), vocab.len());
    println!();

    // S 行列
    let s = build_s(&qg_list, &vocab);

    // G = S·Sᵀ
    let g = mat_mul_transpose(&s);

    // G² = G·G
    let g2 = mat_sq(&g);

    // クラスタ定義（手動で概念グループに割り当て）
    let clusters: Vec<(&str, Vec<usize>)> = {
        let water: Vec<usize> = qg_list.iter().enumerate()
            .filter(|(_, g)| g.contains('水') || g.contains('滸') || (g.contains('伝') && !g.contains('西')))
            .map(|(i, _)| i).collect();
        let west: Vec<usize> = qg_list.iter().enumerate()
            .filter(|(_, g)| g.contains('西') || g.contains('遊') || (g.contains('記') && !g.contains('比')))
            .map(|(i, _)| i).collect();
        let hiyu: Vec<usize> = qg_list.iter().enumerate()
            .filter(|(_, g)| g.contains('比') || g.contains('喩'))
            .map(|(i, _)| i).collect();
        let bridge: Vec<usize> = qg_list.iter().enumerate()
            .filter(|(_, g)| (g.contains('伝') && g.contains('西')) || g.contains('遊') && g.contains('比'))
            .map(|(i, _)| i).collect();
        vec![("水滸系", water), ("西遊系", west), ("比喩系", hiyu), ("橋梁系", bridge)]
    };

    // G のブロック構造
    print_block_summary("G", &g, &qg_list, &clusters);

    // G² のブロック構造
    print_block_summary("G²", &g2, &qg_list, &clusters);

    // G vs G² の非対角上位
    println!("━━━ G 非対角 ━━━");
    print_topk_offdiag("G",  &g,  &qg_list, 8);
    println!("━━━ G² 非対角 ━━━");
    print_topk_offdiag("G²", &g2, &qg_list, 8);

    // G² 対角を取り出す
    let g2_diag: Vec<f64> = (0..qg_list.len()).map(|i| g2[i][i]).collect();

    // リスコアリング比較
    println!("── G² 対角重みによるリスコアリング ──");
    println!("{:<4} {:>10}  {:>10}  text", "rank", "soft_max", "G²重み付き");

    let mut rows: Vec<(usize, f64, f64)> = (0..texts.len()).map(|i| {
        // 実験07のsoft_max（全Gqを使用）
        let sm: f64 = all_gq.iter().map(|q| {
            doc_grams[i].iter()
                .map(|v| {
                    let s = if q == v { 1.0 } else { jaccard(q, v) };
                    if s >= threshold { s * idf.get(v).copied().unwrap_or(0.0) } else { 0.0 }
                })
                .fold(0.0_f64, f64::max)
        }).sum();
        // G²重み付き（2文字以上gramのみ）
        let gr = g2_rescore(&qg_list, &doc_grams[i], &idf, &g2_diag, threshold);
        (i, sm, gr)
    }).collect();

    rows.sort_by(|a, b| b.2.partial_cmp(&a.2).unwrap());

    for (rank, (i, sm, gr)) in rows.iter().enumerate() {
        println!("{:<4} {:>10.3}  {:>10.3}  {}", rank+1, sm, gr, texts[*i]);
    }

    // G と G² の差：クラスタ間が上昇したか確認
    println!();
    println!("── G² vs G：クラスタ間値の変化（比率） ──");
    let cluster_names = ["水滸系", "西遊系", "比喩系"];
    let cluster_indices: Vec<Vec<usize>> = clusters.iter().take(3).map(|(_, v)| v.clone()).collect();
    for r in 0..3 {
        for c in (r+1)..3 {
            let vals_g: Vec<f64>  = cluster_indices[r].iter().flat_map(|&i|
                cluster_indices[c].iter().map(|&j| g[i][j]).collect::<Vec<_>>()).collect();
            let vals_g2: Vec<f64> = cluster_indices[r].iter().flat_map(|&i|
                cluster_indices[c].iter().map(|&j| g2[i][j]).collect::<Vec<_>>()).collect();
            let avg_g  = vals_g.iter().sum::<f64>()  / vals_g.len() as f64;
            let avg_g2 = vals_g2.iter().sum::<f64>() / vals_g2.len() as f64;
            let ratio = if avg_g > 1e-9 { avg_g2 / avg_g } else { 0.0 };
            println!("  {} ↔ {}:  G={:.3}  G²={:.3}  ratio={:.2}x",
                cluster_names[r], cluster_names[c], avg_g, avg_g2, ratio);
        }
    }
}
