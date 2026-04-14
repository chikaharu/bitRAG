// 実験No.6: token-level similarity matrix によるスコアリング
//
// score[i] = Σ_g weight[g] * M[g,i]   (IDF総和)
//          + λ * coverage[i]           (カバレッジ)
//          + μ * max_match[i]          (最強一致)

use std::collections::{BTreeSet, HashMap};

// ── n-gram ────────────────────────────────────────────────────────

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

// ── 行列 M ────────────────────────────────────────────────────────
// M[g][i] = IDF(g) if g ∈ doc_i  else 0

struct Matrix<'a> {
    query_grams: &'a BTreeSet<String>,
    docs:        &'a [BTreeSet<String>],
    idf:         &'a HashMap<String, f64>,
}

impl<'a> Matrix<'a> {
    fn cell(&self, gram: &str, doc_idx: usize) -> f64 {
        if self.docs[doc_idx].contains(gram) {
            *self.idf.get(gram).unwrap_or(&0.0)
        } else {
            0.0
        }
    }

    fn score_idf(&self, i: usize) -> f64 {
        self.query_grams.iter()
            .map(|g| self.cell(g, i))
            .sum()
    }

    fn coverage(&self, i: usize) -> f64 {
        let matched = self.query_grams.iter()
            .filter(|g| self.docs[i].contains(*g))
            .count();
        matched as f64 / self.query_grams.len().max(1) as f64
    }

    fn max_match(&self, i: usize) -> f64 {
        self.query_grams.iter()
            .map(|g| self.cell(g, i))
            .fold(0.0_f64, f64::max)
    }

    fn score_full(&self, i: usize, lambda: f64, mu: f64) -> f64 {
        self.score_idf(i)
            + lambda * self.coverage(i)
            + mu    * self.max_match(i)
    }

    /// どのgramがどの文書にヒットしたか表示
    fn print_matrix(&self, texts: &[&str]) {
        let grams_v: Vec<&String> = self.query_grams.iter().collect();
        let col_w = 10usize;

        // ヘッダ
        print!("{:<12}", "gram\\doc");
        for t in texts {
            let s: String = t.chars().take(4).collect();
            print!("{:>col_w$}", s);
        }
        println!();

        // 行ごと
        for g in &grams_v {
            print!("{:<12}", g);
            for i in 0..texts.len() {
                let v = self.cell(g, i);
                if v > 0.0 { print!("{:>col_w$.2}", v); }
                else       { print!("{:>col_w$}", "·"); }
            }
            println!();
        }
        println!();
    }
}

// ── メイン ────────────────────────────────────────────────────────

fn main() {
    let texts = vec![
        "水滸伝 西遊記 の 物語",        // 両方含む
        "水滸伝 の 英雄たち",           // 水滸伝のみ
        "西遊記 は 旅 と 冒険",         // 西遊記のみ
        "比喩 と 象徴 の 物語",         // 比喩のみ
        "芥川 の 文学 的 比喩 表現",    // 比喩あり・文学的
        "ノイズ だ これは 無関係",       // 無関係
    ];

    let query = "水滸伝 西遊記 比喩";

    let doc_grams: Vec<BTreeSet<String>> = texts.iter().map(|t| grams(t)).collect();
    let query_grams = grams(query);
    let idf = build_idf(&doc_grams);

    let m = Matrix { query_grams: &query_grams, docs: &doc_grams, idf: &idf };

    println!("=== 実験No.6: token-level similarity matrix ===");
    println!("クエリ: \"{}\"", query);
    println!("クエリgram数: {}  vocab: {}", query_grams.len(), idf.len());
    println!();

    // ── 行列を表示 ──
    println!("── M[gram, doc]（IDF値、·=不一致） ──");
    m.print_matrix(&texts);

    // ── 3種スコア比較 ──
    let lambda = 1.0_f64;
    let mu     = 0.5_f64;

    println!("── スコア比較（λ={lambda}, μ={mu}） ──");
    println!("{:<4} {:>8} {:>10} {:>10}  coverage  max   text",
        "rank", "IDF only", "+coverage", "+max");

    let mut rows: Vec<(usize, f64, f64, f64, f64, f64)> = (0..texts.len())
        .map(|i| {
            let s1 = m.score_idf(i);
            let s2 = s1 + lambda * m.coverage(i);
            let s3 = s2 + mu * m.max_match(i);
            let cov = m.coverage(i);
            let mx  = m.max_match(i);
            (i, s1, s2, s3, cov, mx)
        })
        .collect();

    // 複合スコアで降順
    rows.sort_by(|a, b| b.3.partial_cmp(&a.3).unwrap());

    for (rank, (i, s1, s2, s3, cov, mx)) in rows.iter().enumerate() {
        println!("{:<4} {:>8.3} {:>10.3} {:>10.3}  {:>6.2}    {:>5.2}  {}",
            rank + 1, s1, s2, s3, cov, mx, texts[*i]);
    }

    println!();
    println!("── どのgramが効いたか（文Aの詳細） ──");
    for g in &query_grams {
        let v = m.cell(g, 0);
        println!("  {:12} → {:.3}{}", g, v,
            if v > 0.0 { " ✔" } else { "" });
    }
}
