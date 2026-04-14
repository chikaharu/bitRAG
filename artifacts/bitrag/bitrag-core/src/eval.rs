/// Gini 係数 (スコア集中度の指標)
///
/// 値域: 0 (完全均等) 〜 1 (完全集中)
/// ランキング品質の代理指標: 高いほど top 文書にスコアが集中
pub fn gini(v: &[f32]) -> f32 {
    let mut s = v.to_vec();
    s.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let n = s.len() as f32;
    let sum: f32 = s.iter().sum();
    if sum < 1e-12 { return 0.0; }
    let w: f32 = s.iter().enumerate()
        .map(|(i, &x)| (2 * i + 1) as f32 * x)
        .sum();
    (w / (n * sum)) - (n + 1.0) / n
}

/// スコア上位 k 件を (score, text_snippet) で返す
pub fn top_k<'a>(scores: &[f32], texts: &[&'a str], k: usize) -> Vec<(f32, &'a str)> {
    let mut v: Vec<(f32, usize)> = scores.iter().enumerate()
        .filter(|(_, &s)| s > 1e-9)
        .map(|(i, &s)| (s, i))
        .collect();
    v.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());
    v.truncate(k);
    v.iter().map(|(s, i)| (*s, texts[*i])).collect()
}

/// テキストを先頭 n 文字に切り詰める
pub fn shorten(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

/// スコアが閾値を超える文書数 (到達数)
pub fn reach_count(scores: &[f32], threshold: f32) -> usize {
    scores.iter().filter(|&&s| s > threshold).count()
}

/// 行和 (接続強度) の統計: (avg, max, argmax)
pub fn row_sum_stats(m: &[f32], n: usize) -> (f32, f32, usize) {
    let sums: Vec<f32> = (0..n).map(|i| m[i * n..(i + 1) * n].iter().sum()).collect();
    let avg = sums.iter().sum::<f32>() / n as f32;
    let (max_idx, &max) = sums.iter().enumerate()
        .max_by(|a, b| a.1.partial_cmp(b.1).unwrap())
        .unwrap();
    (avg, max, max_idx)
}
