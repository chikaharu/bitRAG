// 実験No.11: Virtual Space Interpolation
//
// 二つのアンカー文書の gram集合を補間して仮想空間を作り、
// α で「西遊記寄り」↔「後悔・失恋寄り」を連続的に移動する。
//
// interpolate(Gi, Gj, α):
//   inter = Gi ∩ Gj
//   sym   = (Gi ∪ Gj) − inter
//   sym_sorted = sort(sym, key=IDF, desc)
//   k     = max(1, floor(|sym| × α))
//   Gv    = inter ∪ sym_sorted[:k]

use std::collections::{BTreeSet, HashMap};
use std::fs;

// ── n-gram ─────────────────────────────────────────────────────────

fn ngrams(text: &str, n: usize) -> Vec<String> {
    // Python版と同じ: スペース除去しない、文字レベル n-gram
    let ch: Vec<char> = text.chars().collect();
    if ch.len() < n { return vec![]; }
    (0..=ch.len() - n).map(|i| ch[i..i + n].iter().collect()).collect()
}

fn gram_set(text: &str) -> BTreeSet<String> {
    let mut g = BTreeSet::new();
    // Python版: n=2,3,4
    for n in [2usize, 3, 4] {
        for x in ngrams(text, n) { g.insert(x); }
    }
    g
}

// ── IDF ────────────────────────────────────────────────────────────

fn build_idf(gram_lists: &[BTreeSet<String>]) -> HashMap<String, f64> {
    let n = gram_lists.len() as f64;
    let mut df: HashMap<String, usize> = HashMap::new();
    for gl in gram_lists {
        for g in gl { *df.entry(g.clone()).or_default() += 1; }
    }
    df.into_iter()
        .map(|(g, f)| (g, ((n + 1.0) / (f as f64 + 1.0)).ln() + 1.0))
        .collect()
}

// ── 転置インデックス ────────────────────────────────────────────────

fn build_inverted(gram_lists: &[BTreeSet<String>]) -> HashMap<String, Vec<usize>> {
    let mut inv: HashMap<String, Vec<usize>> = HashMap::new();
    for (i, gl) in gram_lists.iter().enumerate() {
        for g in gl { inv.entry(g.clone()).or_default().push(i); }
    }
    inv
}

// ── スコアリング ────────────────────────────────────────────────────

fn score(gq: &BTreeSet<String>, gi: &BTreeSet<String>, idf: &HashMap<String, f64>) -> f64 {
    gq.intersection(gi).map(|g| idf.get(g).copied().unwrap_or(0.0)).sum()
}

fn topk(gq: &BTreeSet<String>, gram_lists: &[BTreeSet<String>],
        inv: &HashMap<String, Vec<usize>>, idf: &HashMap<String, f64>, k: usize)
    -> Vec<(f64, usize)>
{
    let mut cands: BTreeSet<usize> = BTreeSet::new();
    for g in gq { if let Some(v) = inv.get(g) { for &i in v { cands.insert(i); } } }
    let mut scored: Vec<(f64, usize)> = cands.into_iter()
        .map(|i| (score(gq, &gram_lists[i], idf), i))
        .filter(|(s, _)| *s > 0.0)
        .collect();
    scored.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());
    scored.truncate(k);
    scored
}

// ── 補間 ───────────────────────────────────────────────────────────

fn interpolate(gi: &BTreeSet<String>, gj: &BTreeSet<String>,
               alpha: f64, idf: &HashMap<String, f64>)
    -> BTreeSet<String>
{
    let inter: BTreeSet<String> = gi.intersection(gj).cloned().collect();
    let sym: BTreeSet<String> = gi.symmetric_difference(gj).cloned().collect();

    // sym を IDF 降順でソート
    let mut sym_sorted: Vec<(&String, f64)> = sym.iter()
        .map(|g| (g, idf.get(g).copied().unwrap_or(0.0)))
        .collect();
    sym_sorted.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap());

    let k = ((sym_sorted.len() as f64 * alpha) as usize).max(1);
    let mut gv = inter;
    for (g, _) in sym_sorted.iter().take(k) {
        gv.insert((*g).clone());
    }
    gv
}

// ── 表示ヘルパー ─────────────────────────────────────────────────────

fn shorten(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

// ── main ───────────────────────────────────────────────────────────

fn main() {
    // コーパス読み込み
    let corpus_path = concat!(env!("CARGO_MANIFEST_DIR"), "/../corpus.txt");
    let raw = fs::read_to_string(corpus_path).expect("corpus.txt not found");
    let texts: Vec<&str> = raw.lines().filter(|l| !l.is_empty()).collect();

    let gram_lists: Vec<BTreeSet<String>> = texts.iter().map(|t| gram_set(t)).collect();
    let idf = build_idf(&gram_lists);
    let inv = build_inverted(&gram_lists);

    println!("=== 実験No.11: Virtual Space Interpolation ===");
    println!("コーパス: {} 文  総gram種: {}", texts.len(), idf.len());
    println!();

    // ── アンカー探索 ────────────────────────────────────────────────
    let gw = gram_set("西遊記");
    let ge = gram_set("後悔 失恋");

    let top_w = topk(&gw, &gram_lists, &inv, &idf, 3);
    let top_e = topk(&ge, &gram_lists, &inv, &idf, 3);

    println!("[Anchors]");
    println!("W (西遊記側):");
    for (s, i) in &top_w {
        println!("  [{:.2}] {}", s, shorten(texts[*i], 40));
    }
    println!("E (後悔・失恋側):");
    for (s, i) in &top_e {
        println!("  [{:.2}] {}", s, shorten(texts[*i], 40));
    }
    println!();

    // ベストアンカー文書の gram集合
    let gi = if !top_w.is_empty() { gram_lists[top_w[0].1].clone() } else { gw.clone() };
    let gj = if !top_e.is_empty() { gram_lists[top_e[0].1].clone() } else { ge.clone() };

    println!("Gi |gram|={}, Gj |gram|={}, |Gi∩Gj|={}, |Gi△Gj|={}",
        gi.len(), gj.len(),
        gi.intersection(&gj).count(),
        gi.symmetric_difference(&gj).count());
    println!();

    // ── α ごとの補間と取得 ─────────────────────────────────────────
    let alphas = [0.3f64, 0.5, 0.7];

    for alpha in alphas {
        let gv = interpolate(&gi, &gj, alpha, &idf);
        let hits = topk(&gv, &gram_lists, &inv, &idf, 5);

        println!("{}", "=".repeat(60));
        println!("[alpha={alpha}]  |Gv|={}", gv.len());

        // Gv の代表的な高IDF gram を表示
        let mut top_grams: Vec<(&String, f64)> = gv.iter()
            .map(|g| (g, idf.get(g).copied().unwrap_or(0.0)))
            .collect();
        top_grams.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap());
        let gram_preview: Vec<String> = top_grams.iter().take(6)
            .map(|(g, s)| format!("{}({:.1})", g, s))
            .collect();
        println!("  Top grams: {}", gram_preview.join("  "));
        println!();

        println!("  Top hits:");
        for (s, i) in &hits {
            println!("    [{:.2}] {}", s, shorten(texts[*i], 55));
        }

        // ブレンド: 上位3文の先頭を結合
        let blend: String = hits.iter().take(3)
            .map(|(_, i)| shorten(texts[*i], 25))
            .collect::<Vec<_>>()
            .join("。");
        println!();
        println!("  Blend: {}", blend);
        println!();
    }

    // ── 補間の幾何学的観察 ─────────────────────────────────────────
    println!("{}", "=".repeat(60));
    println!("[補間の構造分析]");
    println!();

    let inter_size = gi.intersection(&gj).count();
    let sym_size   = gi.symmetric_difference(&gj).count();
    println!("  |Gi ∩ Gj| = {}  (α に関わらず常に保持)", inter_size);
    println!("  |Gi △ Gj| = {}  (α で段階的に追加)", sym_size);
    println!();
    for alpha in alphas {
        let k = ((sym_size as f64 * alpha) as usize).max(1);
        let total = inter_size + k;
        let frac_w = gi.difference(&gj).count() as f64;
        let frac_e = gj.difference(&gi).count() as f64;
        // Gv に含まれる Gi 固有gramと Gj 固有gramの比率
        let gv = interpolate(&gi, &gj, alpha, &idf);
        let w_in_gv = gi.difference(&gj).filter(|g| gv.contains(*g)).count();
        let e_in_gv = gj.difference(&gi).filter(|g| gv.contains(*g)).count();
        println!("  α={alpha}: |Gv|={total}  sym採用={k}  W固有={w_in_gv}/{} ({:.0}%)  E固有={e_in_gv}/{} ({:.0}%)",
            frac_w as usize,
            if frac_w > 0.0 { w_in_gv as f64 / frac_w * 100.0 } else { 0.0 },
            frac_e as usize,
            if frac_e > 0.0 { e_in_gv as f64 / frac_e * 100.0 } else { 0.0 });
    }
}
