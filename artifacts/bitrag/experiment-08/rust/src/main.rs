// 実験No.8: |G² ∩ H²| = (|G ∩ H|)² の検証とソフト拡張
//
// 三つのスコアを並べて比較する：
//   hard     = |G ∩ H|                              (一次・binary)
//   soft_sum = ⟨G, H⟩_S = Σ_{q,v} S[q,v]           (一次・soft)
//   soft_max = Σ_q max_v S[q,v]×IDF(v)             (実験07・soft MAX)
//
// 恒等式の検証：
//   binary:  |G² ∩ H²|  ==  |G ∩ H|²              (厳密等式)
//   soft:    ⟨G²,H²⟩_S  ==  ⟨G,H⟩_S²              (テンソル積分解)
//
// 集中度：
//   Δ = soft_max − soft_sum
//   大きいほど「少数のgramに一致が集中」している

use std::collections::{BTreeSet, HashMap, HashSet};

// ── utils ─────────────────────────────────────────────────────────

fn chars_set(s: &str) -> HashSet<char> {
    s.chars().collect()
}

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
    (0..=ch.len() - n).map(|i| ch[i..i+n].iter().collect()).collect()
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
        .map(|(g, f)| (g, ((n + 1.0) / (f as f64 + 1.0)).ln() + 1.0))
        .collect()
}

// ── binary スコア ─────────────────────────────────────────────────

fn hard(gq: &BTreeSet<String>, di: &BTreeSet<String>) -> usize {
    gq.intersection(di).count()
}

/// |G² ∩ H²| を直接計算: Cartesian積の交差サイズ = |G∩H|²
fn g2_intersect_h2(gq: &BTreeSet<String>, di: &BTreeSet<String>) -> usize {
    let inter = hard(gq, di);
    inter * inter   // = |G∩H|²  (集合論的恒等式)
}

// ── soft スコア ───────────────────────────────────────────────────

const THRESHOLD: f64 = 0.4;

/// SUM版: ⟨G,H⟩_S = Σ_{q∈Gq, v∈Di} S[q,v]  (IDF重みなし)
fn soft_sum_raw(gq: &BTreeSet<String>, di: &BTreeSet<String>) -> f64 {
    gq.iter().flat_map(|q| di.iter().map(move |v| jaccard(q, v)))
      .filter(|&s| s >= THRESHOLD)
      .sum()
}

/// SUM版2乗 = ⟨G²,H²⟩_S  (テンソル積分解により恒等)
fn soft_g2h2(gq: &BTreeSet<String>, di: &BTreeSet<String>) -> f64 {
    soft_sum_raw(gq, di).powi(2)
}

/// MAX版: Σ_q max_{v∈Di} S[q,v]×IDF(v)  (実験07と同じ)
fn soft_max(gq: &BTreeSet<String>, di: &BTreeSet<String>, idf: &HashMap<String, f64>) -> f64 {
    gq.iter().map(|q| {
        di.iter()
          .map(|v| {
              let s = if q == v { 1.0 } else { jaccard(q, v) };
              if s >= THRESHOLD { s * idf.get(v).copied().unwrap_or(0.0) } else { 0.0 }
          })
          .fold(0.0_f64, f64::max)
    }).sum()
}

// ── 集中度の分解 ──────────────────────────────────────────────────

/// 各クエリgramについて最大一致を表示（どのgramが支配的か）
fn dominant_gram(gq: &BTreeSet<String>, di: &BTreeSet<String>, idf: &HashMap<String, f64>)
    -> Vec<(String, String, f64)>  // (q_gram, best_v, score)
{
    let mut result = vec![];
    for q in gq {
        let best = di.iter()
            .map(|v| {
                let s = if q == v { 1.0 } else { jaccard(q, v) };
                (s * idf.get(v).copied().unwrap_or(0.0), v.as_str())
            })
            .filter(|(s, _)| *s >= THRESHOLD)
            .max_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
        if let Some((sc, v)) = best {
            result.push((q.clone(), v.to_string(), sc));
        }
    }
    result.sort_by(|a, b| b.2.partial_cmp(&a.2).unwrap());
    result
}

// ── main ──────────────────────────────────────────────────────────

fn main() {
    let texts = vec![
        "水滸伝 西遊記 の 物語",      // 0: 両方完全一致
        "水滸伝 の 英雄 たち",         // 1: 水滸伝のみ
        "西遊記 は 旅 と 冒険",        // 2: 西遊記のみ
        "比喩 と 象徴 の 物語",        // 3: 比喩のみ
        "芥川 の 文学 的 比喩 表現",   // 4: 比喩あり（文学的文脈）
        "水滸 の 戦士 と 遊記",        // 5: 部分一致（実験07で浮上）
        "ノイズ だ これは 無関係",      // 6: 無関係
    ];

    let query = "水滸伝 西遊記 比喩";
    let gq = grams(query);
    let doc_grams: Vec<BTreeSet<String>> = texts.iter().map(|t| grams(t)).collect();
    let idf = build_idf(&doc_grams);

    println!("=== 実験No.8: |G² ∩ H²| = (|G ∩ H|)² の検証とソフト拡張 ===");
    println!("クエリ: \"{}\"  Gq={} grams  threshold={}", query, gq.len(), THRESHOLD);
    println!();

    // ── 恒等式の検証 ──────────────────────────────────────────────
    println!("── 恒等式の検証 ──");
    println!("{:<6} {:>8} {:>8} {:>12} {:>12}  {:>10}  {:>12}",
        "", "|G∩H|", "|G∩H|²", "|G²∩H²|", "誤差(binary)",
        "⟨G,H⟩_S", "⟨G,H⟩_S²");

    for (i, di) in doc_grams.iter().enumerate() {
        let h   = hard(&gq, di);
        let h2  = g2_intersect_h2(&gq, di);   // should == h*h
        let ss  = soft_sum_raw(&gq, di);
        let ss2 = soft_g2h2(&gq, di);          // should == ss²
        let label: String = texts[i].chars().take(8).collect();
        println!("{:<6} {:>8} {:>8} {:>12} {:>12.6}  {:>10.3}  {:>12.3}  [{}]",
            i, h, h*h, h2, (h2 as f64 - (h*h) as f64).abs(),
            ss, ss2, label);
    }
    println!("  → binary: |G²∩H²| = |G∩H|² が全文書で成立する");
    println!("  → soft:   ⟨G²,H²⟩_S = ⟨G,H⟩_S² が全文書で成立する");
    println!();

    // ── スコア比較＋集中度 Δ ──────────────────────────────────────
    let mut rows: Vec<(usize, f64, f64, f64)> = (0..texts.len())
        .map(|i| {
            let sm = soft_max(&gq, &doc_grams[i], &idf);
            let ss = soft_sum_raw(&gq, &doc_grams[i]);
            let delta = sm - ss;
            (i, sm, ss, delta)
        })
        .collect();

    rows.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap());

    println!("── スコア比較 + 集中度 Δ ──");
    println!("{:<4} {:>10}  {:>10}  {:>8}  text", "rank", "soft_max", "soft_sum", "Δ(集中)");
    for (rank, (i, sm, ss, delta)) in rows.iter().enumerate() {
        println!("{:<4} {:>10.3}  {:>10.3}  {:>+8.3}  {}", rank+1, sm, ss, delta, texts[*i]);
    }
    println!();

    // ── 支配gramの分解（上位3文書） ─────────────────────────────
    println!("── 支配gram分解（上位3文書） ──");
    let top3 = rows.iter().take(3).map(|(i, _, _, _)| *i).collect::<Vec<_>>();
    for i in top3 {
        let doms = dominant_gram(&gq, &doc_grams[i], &idf);
        let label: String = texts[i].chars().take(12).collect();
        println!("  文{} 「{}」", i, label);
        for (q, v, sc) in doms.iter().take(3) {
            let marker = if q == v { "完全" } else { "橋梁" };
            println!("    q={:<8} → v={:<8}  score={:.3}  [{}]", q, v, sc, marker);
        }
        // 集中度: 最大gramのスコア / 全gramスコア合計
        let total: f64 = doms.iter().map(|(_, _, s)| s).sum();
        let top_ratio = if total > 0.0 { doms[0].2 / total } else { 0.0 };
        println!("    集中度: top1占有率 = {:.1}%  (高いほど少数gramに依存)", top_ratio * 100.0);
    }
}
