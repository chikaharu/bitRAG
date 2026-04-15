// 実験No.7: クエリ × vocab 類似度行列
//
// S[q_gram, v_gram] = Jaccard(chars(q), chars(v))
//
// Hard score: Σ_q IDF(q) × (q ∈ doc_i)
// Soft score: Σ_q max_{v ∈ doc_i} S[q,v] × IDF(v)

use std::collections::{BTreeSet, HashMap, HashSet};

// ── n-gram ────────────────────────────────────────────────────────

fn chars_set(s: &str) -> HashSet<char> {
    s.chars().collect()
}

fn jaccard(a: &str, b: &str) -> f64 {
    let ca = chars_set(a);
    let cb = chars_set(b);
    let inter = ca.intersection(&cb).count();
    let union = ca.union(&cb).count();
    if union == 0 { 0.0 } else { inter as f64 / union as f64 }
}

fn ngrams(text: &str, n: usize) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    if chars.len() < n { return vec![]; }
    (0..=chars.len() - n)
        .map(|i| chars[i..i + n].iter().collect())
        .collect()
}

fn grams(text: &str) -> BTreeSet<String> {
    let mut g = BTreeSet::new();
    for n in [1usize, 2, 3] {
        for x in ngrams(&text.replace(' ', ""), n) { g.insert(x); }
    }
    g
}

// ── IDF ───────────────────────────────────────────────────────────

fn build_idf(docs: &[BTreeSet<String>]) -> HashMap<String, f64> {
    let n = docs.len() as f64;
    let mut df: HashMap<String, usize> = HashMap::new();
    for doc in docs {
        for g in doc { *df.entry(g.clone()).or_default() += 1; }
    }
    df.into_iter()
        .map(|(g, f)| (g, ((n + 1.0) / (f as f64 + 1.0)).ln() + 1.0))
        .collect()
}

// ── 類似度行列 ────────────────────────────────────────────────────
// S[q_gram][v_gram] = Jaccard

fn build_sim_matrix<'a>(
    query_grams: &'a BTreeSet<String>,
    vocab:       &'a [String],
    threshold:   f64,
) -> HashMap<&'a str, Vec<(f64, &'a str)>> {
    let mut matrix = HashMap::new();
    for q in query_grams {
        let mut similar: Vec<(f64, &str)> = vocab.iter()
            .filter(|v| *v != q)                       // 自身を除く
            .map(|v| (jaccard(q, v), v.as_str()))
            .filter(|(s, _)| *s >= threshold)
            .collect();
        similar.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());
        similar.truncate(5);
        matrix.insert(q.as_str(), similar);
    }
    matrix
}

// ── スコアリング ───────────────────────────────────────────────────

fn hard_score(query_grams: &BTreeSet<String>, doc: &BTreeSet<String>, idf: &HashMap<String, f64>) -> f64 {
    query_grams.iter()
        .filter(|q| doc.contains(*q))
        .map(|q| idf.get(q).copied().unwrap_or(0.0))
        .sum()
}

fn soft_score(
    query_grams: &BTreeSet<String>,
    doc: &BTreeSet<String>,
    idf: &HashMap<String, f64>,
    threshold: f64,
) -> f64 {
    query_grams.iter().map(|q| {
        // doc内の全gramとJaccard比較し、最大の貢献を取る
        doc.iter()
            .map(|v| {
                let sim = if q == v { 1.0 } else { jaccard(q, v) };
                if sim >= threshold {
                    sim * idf.get(v).copied().unwrap_or(0.0)
                } else { 0.0 }
            })
            .fold(0.0_f64, f64::max)
    }).sum()
}

// ── メイン ────────────────────────────────────────────────────────

fn main() {
    let texts = vec![
        "水滸伝 西遊記 の 物語",
        "水滸伝 の 英雄 たち",
        "西遊記 は 旅 と 冒険",
        "比喩 と 象徴 の 物語",
        "芥川 の 文学 的 比喩 表現",
        "水滸 の 戦士 と 遊記",      // 部分一致テスト用
        "ノイズ だ これは 無関係",
    ];

    let query = "水滸伝 西遊記 比喩";
    let threshold = 0.4;

    let doc_grams: Vec<BTreeSet<String>> = texts.iter().map(|t| grams(t)).collect();
    let query_grams = grams(query);
    let idf = build_idf(&doc_grams);

    // vocab = 全gram の sorted list
    let vocab: Vec<String> = {
        let mut v: BTreeSet<String> = BTreeSet::new();
        for dg in &doc_grams { for g in dg { v.insert(g.clone()); } }
        v.into_iter().collect()
    };

    let sim_matrix = build_sim_matrix(&query_grams, &vocab, threshold);

    println!("=== 実験No.7: クエリ × vocab 類似度行列 ===");
    println!("クエリ: \"{}\"  (Jaccard threshold={threshold})", query);
    println!("クエリgram数: {}  vocab: {}", query_grams.len(), vocab.len());
    println!();

    // ── 類似度行列の表示（クエリgramごとに上位類似vocab） ──
    println!("── S[q_gram, v_gram]  (Jaccard ≥ {threshold}) ──");
    // 長さ≥2 のクエリgramのみ表示（1文字は自明）
    for q in query_grams.iter().filter(|g| g.chars().count() >= 2) {
        let similar = sim_matrix.get(q.as_str()).map(|v| v.as_slice()).unwrap_or(&[]);
        if similar.is_empty() {
            println!("  {:<8} → (類似vocab なし)", q);
        } else {
            let parts: Vec<String> = similar.iter()
                .map(|(s, v)| format!("{} ({:.2})", v, s))
                .collect();
            println!("  {:<8} → {}", q, parts.join("  "));
        }
    }
    println!();

    // ── hard vs soft スコア比較 ──
    let mut rows: Vec<(usize, f64, f64)> = (0..texts.len())
        .map(|i| {
            let h = hard_score(&query_grams, &doc_grams[i], &idf);
            let s = soft_score(&query_grams, &doc_grams[i], &idf, threshold);
            (i, h, s)
        })
        .collect();

    // soft降順
    rows.sort_by(|a, b| b.2.partial_cmp(&a.2).unwrap());

    println!("── スコア比較 ──");
    println!("{:<4} {:>10}  {:>10}  {:>8}  text", "rank", "hard", "soft", "delta");
    for (rank, (i, h, s)) in rows.iter().enumerate() {
        println!("{:<4} {:>10.3}  {:>10.3}  {:>+8.3}  {}",
            rank + 1, h, s, s - h, texts[*i]);
    }

    println!();
    println!("── 橋梁: クエリgramが文6に届く経路 ──");
    let doc6 = &doc_grams[5]; // "水滸 の 戦士 と 遊記"
    println!("文6: \"{}\"", texts[5]);
    for q in query_grams.iter().filter(|g| g.chars().count() >= 2) {
        let best = doc6.iter()
            .map(|v| {
                let s = if q.as_str() == v.as_str() { 1.0 } else { jaccard(q, v) };
                (s, v.as_str())
            })
            .filter(|(s, _)| *s >= threshold)
            .max_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
        if let Some((s, v)) = best {
            println!("  q={:<8} → v={:<8} (Jaccard={:.2})  IDF={:.2}",
                q, v, s, idf.get(v).copied().unwrap_or(0.0));
        }
    }
}
