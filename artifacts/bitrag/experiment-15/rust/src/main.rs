// 実験No.15: 実文書からのアンカー自動構築
//
// クエリ → コーパス全件スコアリング → top-k 文書 gram の合併 → アンカー
//
// build_anchor(query, k):
//   G_q    = gram_set(query)
//   scores = [(score(G_q, D_i), i) for all i]
//   top_k  = sort(scores, desc)[:k]
//   anchor = ⋃_{i ∈ top_k} gram_lists[i]
//
// 実験の問い:
//   1. k を変えるとアンカーの gram 数・VT 空間はどう変わるか？
//   2. クエリが変わるとアンカーがどう変わるか？
//   3. クエリ自体を直接アンカーにする場合との比較

use std::collections::{BTreeSet, HashMap};
use std::fs;

fn ngrams(text: &str, n: usize) -> Vec<String> {
    let ch: Vec<char> = text.chars().collect();
    if ch.len() < n { return vec![]; }
    (0..=ch.len() - n).map(|i| ch[i..i + n].iter().collect()).collect()
}

fn gram_set(text: &str) -> BTreeSet<String> {
    let mut g = BTreeSet::new();
    for n in [2usize, 3, 4] {
        for x in ngrams(text, n) { g.insert(x); }
    }
    g
}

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

fn build_inv(gram_lists: &[BTreeSet<String>]) -> HashMap<String, Vec<usize>> {
    let mut inv: HashMap<String, Vec<usize>> = HashMap::new();
    for (i, gl) in gram_lists.iter().enumerate() {
        for g in gl { inv.entry(g.clone()).or_default().push(i); }
    }
    inv
}

// IDF 加重スコア
fn idf_score(gq: &BTreeSet<String>, gi: &BTreeSet<String>,
             idf: &HashMap<String, f64>) -> f64 {
    gq.intersection(gi).map(|g| idf.get(g).copied().unwrap_or(0.0)).sum()
}

// ── アンカー自動構築 ────────────────────────────────────────────────

struct Anchor {
    gram_set: BTreeSet<String>,
    docs: Vec<usize>,           // 選ばれた文書インデックス
    scores: Vec<f64>,
}

fn build_anchor(
    query: &str,
    k: usize,
    gram_lists: &[BTreeSet<String>],
    inv: &HashMap<String, Vec<usize>>,
    idf: &HashMap<String, f64>,
) -> Anchor {
    let gq = gram_set(query);

    // 候補文書（クエリ gram に1つでもマッチするもの）
    let mut cands: BTreeSet<usize> = BTreeSet::new();
    for g in &gq {
        if let Some(v) = inv.get(g) { for &i in v { cands.insert(i); } }
    }

    // スコアリング
    let mut scored: Vec<(f64, usize)> = cands.into_iter()
        .map(|i| (idf_score(&gq, &gram_lists[i], idf), i))
        .filter(|(s, _)| *s > 0.0)
        .collect();
    scored.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());
    scored.truncate(k);

    // top-k の gram 合併
    let mut merged = BTreeSet::new();
    let mut docs = Vec::new();
    let mut scores = Vec::new();
    for (s, i) in &scored {
        for g in &gram_lists[*i] { merged.insert(g.clone()); }
        docs.push(*i);
        scores.push(*s);
    }
    Anchor { gram_set: merged, docs, scores }
}

// VT 空間サイズ (gi_only × gj_only の仮想対数を近似)
fn vt_candidate_size(gi: &BTreeSet<String>, gj: &BTreeSet<String>) -> usize {
    let gi_only = gi.difference(gj).count();
    let gj_only = gj.difference(gi).count();
    gi_only * gj_only
}

fn shorten(s: &str, n: usize) -> String { s.chars().take(n).collect() }

fn interpolate(gi: &BTreeSet<String>, gj: &BTreeSet<String>,
               alpha: f64, idf: &HashMap<String, f64>) -> BTreeSet<String> {
    let inter: BTreeSet<String> = gi.intersection(gj).cloned().collect();
    let mut sym: Vec<(&String, f64)> = gi.symmetric_difference(gj)
        .map(|g| (g, idf.get(g).copied().unwrap_or(0.0)))
        .collect();
    sym.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap());
    let k = ((sym.len() as f64 * alpha) as usize).max(if alpha > 0.0 { 1 } else { 0 });
    let mut gv = inter;
    for (g, _) in sym.iter().take(k) { gv.insert((*g).clone()); }
    gv
}

fn main() {
    let corpus_path = concat!(env!("CARGO_MANIFEST_DIR"), "/../corpus.txt");
    let raw = fs::read_to_string(corpus_path).expect("corpus.txt");
    let texts: Vec<&str> = raw.lines().filter(|l| !l.is_empty()).collect();
    let gram_lists: Vec<BTreeSet<String>> = texts.iter().map(|t| gram_set(t)).collect();
    let idf = build_idf(&gram_lists);
    let inv = build_inv(&gram_lists);

    println!("=== 実験No.15: 実文書からのアンカー自動構築 ===");
    println!("コーパス: {}文", texts.len());
    println!();

    // ── k を変えたときのアンカー変化 ──────────────────────────────
    let qw = "西遊記";
    let qe = "後悔 失恋";
    let ks = [1, 2, 3, 5];

    println!("[k 別アンカー比較: W=\"{}\", E=\"{}\"]", qw, qe);
    println!();
    println!("  k   |Gi|  |Gj|  |Gi∩Gj|  |Gi△Gj|  VT候補数");
    println!("  ─────────────────────────────────────────────────");

    let mut best_anc_w = build_anchor(qw, 1, &gram_lists, &inv, &idf);
    let mut best_anc_e = build_anchor(qe, 1, &gram_lists, &inv, &idf);

    for &k in &ks {
        let anc_w = build_anchor(qw, k, &gram_lists, &inv, &idf);
        let anc_e = build_anchor(qe, k, &gram_lists, &inv, &idf);
        let inter = anc_w.gram_set.intersection(&anc_e.gram_set).count();
        let sym   = anc_w.gram_set.symmetric_difference(&anc_e.gram_set).count();
        let vt    = vt_candidate_size(&anc_w.gram_set, &anc_e.gram_set);
        println!("  {:2}  {:4}  {:4}    {:5}    {:6}  {}",
            k, anc_w.gram_set.len(), anc_e.gram_set.len(), inter, sym, vt);
        if k == 2 {
            best_anc_w = anc_w;
            best_anc_e = anc_e;
        }
    }
    println!();

    // ── k=1 のアンカー文書を表示 ────────────────────────────────
    println!("[k=1 で選ばれた文書]");
    println!();
    let anc1_w = build_anchor(qw, 1, &gram_lists, &inv, &idf);
    let anc1_e = build_anchor(qe, 1, &gram_lists, &inv, &idf);
    println!("  W アンカー (\"{}\" top-1):", qw);
    for (i, (doc, s)) in anc1_w.docs.iter().zip(anc1_w.scores.iter()).enumerate() {
        println!("    [{}] score={:.2}  {}", i+1, s, shorten(texts[*doc], 60));
    }
    println!();
    println!("  E アンカー (\"{}\" top-1):", qe);
    for (i, (doc, s)) in anc1_e.docs.iter().zip(anc1_e.scores.iter()).enumerate() {
        println!("    [{}] score={:.2}  {}", i+1, s, shorten(texts[*doc], 60));
    }
    println!();

    // ── k=2 のアンカー文書を表示 ────────────────────────────────
    println!("[k=2 で選ばれた文書]");
    println!();
    let anc2_w = build_anchor(qw, 2, &gram_lists, &inv, &idf);
    let anc2_e = build_anchor(qe, 2, &gram_lists, &inv, &idf);
    println!("  W アンカー (\"{}\" top-2):", qw);
    for (i, (doc, s)) in anc2_w.docs.iter().zip(anc2_w.scores.iter()).enumerate() {
        println!("    [{}] score={:.2}  {}", i+1, s, shorten(texts[*doc], 60));
    }
    println!();
    println!("  E アンカー (\"{}\" top-2):", qe);
    for (i, (doc, s)) in anc2_e.docs.iter().zip(anc2_e.scores.iter()).enumerate() {
        println!("    [{}] score={:.2}  {}", i+1, s, shorten(texts[*doc], 60));
    }
    println!();

    // ── クエリ直接アンカーとの比較 ─────────────────────────────
    println!("[クエリ直接アンカー vs 文書アンカー (k=1, k=2)]");
    println!();

    let query_gi = gram_set(qw);
    let query_gj = gram_set(qe);
    let doc1_gi  = &anc1_w.gram_set;
    let doc1_gj  = &anc1_e.gram_set;
    let doc2_gi  = &best_anc_w.gram_set;
    let doc2_gj  = &best_anc_e.gram_set;

    println!("  アンカー方式        |Gi|   |Gj|   |∩|   |△|   VT候補数");
    println!("  ────────────────────────────────────────────────────────────");
    let show = |label: &str, gi: &BTreeSet<String>, gj: &BTreeSet<String>| {
        println!("  {:20}  {:4}  {:4}  {:4}  {:5}  {}",
            label, gi.len(), gj.len(),
            gi.intersection(gj).count(),
            gi.symmetric_difference(gj).count(),
            vt_candidate_size(gi, gj));
    };
    show("クエリ直接", &query_gi, &query_gj);
    show("文書 k=1",   doc1_gi, doc1_gj);
    show("文書 k=2",   doc2_gi, doc2_gj);
    println!();

    // ── k=2 アンカーで VT + 補間 ──────────────────────────────
    println!("[k=2 実文書アンカーで Virtual Space Interpolation: α=0.5]");
    println!();
    let gi_k2 = &best_anc_w.gram_set;
    let gj_k2 = &best_anc_e.gram_set;
    let gv_k2 = interpolate(gi_k2, gj_k2, 0.5, &idf);
    let gv_w_k2: BTreeSet<&String> = gi_k2.difference(gj_k2)
        .filter(|g| gv_k2.contains(*g)).collect();
    let gv_e_k2: BTreeSet<&String> = gj_k2.difference(gi_k2)
        .filter(|g| gv_k2.contains(*g)).collect();

    // クエリスコア
    let test_queries = [
        ("西遊記",         "西遊記"),
        ("後悔 失恋",      "後悔 失恋"),
        ("西遊記 後悔",    "西遊記 後悔"),
        ("比喩談 後悔",    "比喩談 後悔"),
    ];
    println!("  クエリ          W_score  E_score  VT¹     VT²");
    println!("  ──────────────────────────────────────────────");
    for (label, q) in &test_queries {
        let q_g = gram_set(q);
        let w: f64 = q_g.intersection(gi_k2).filter(|g| gv_w_k2.contains(g))
            .map(|g| idf.get(g).copied().unwrap_or(0.0)).sum();
        let e: f64 = q_g.intersection(gj_k2).filter(|g| gv_e_k2.contains(g))
            .map(|g| idf.get(g).copied().unwrap_or(0.0)).sum();
        println!("  {:16}  {:6.2}   {:6.2}   {:7.2}  {:10.2}",
            label, w, e, w * e, w * e * w * e);
    }
    println!();

    // ── k=2 での虚構挿入 α 掃引 ──────────────────────────────
    println!("[k=2 アンカー: α 掃引での虚構挿入]");
    println!();
    println!("  α      |Gv|  到達文書  VT候補(Gv内)");
    println!("  ────────────────────────────────────");
    let alphas: Vec<f64> = (0..=10).map(|i| i as f64 * 0.1).collect();
    for &a in &alphas {
        let gv_a = interpolate(gi_k2, gj_k2, a, &idf);
        let reach = gram_lists.iter()
            .filter(|gl| !gv_a.intersection(*gl).next().is_none())
            .count();
        let vt_w_in_gv = gi_k2.difference(gj_k2).filter(|g| gv_a.contains(*g)).count();
        let vt_e_in_gv = gj_k2.difference(gi_k2).filter(|g| gv_a.contains(*g)).count();
        println!("  {:.1}    {:4}   {:5}     {}×{}={}",
            a, gv_a.len(), reach, vt_w_in_gv, vt_e_in_gv, vt_w_in_gv * vt_e_in_gv);
    }

    // ── 統計サマリ ──────────────────────────────────────────────
    println!();
    println!("[統計サマリ]");
    println!("  クエリ直接アンカー vs 文書k=1 vs 文書k=2:");
    println!("  クエリ直接: |Gi|={} |Gj|={} VT候補={}",
        query_gi.len(), query_gj.len(),
        vt_candidate_size(&query_gi, &query_gj));
    println!("  文書 k=1:   |Gi|={} |Gj|={} VT候補={}",
        doc1_gi.len(), doc1_gj.len(),
        vt_candidate_size(doc1_gi, doc1_gj));
    println!("  文書 k=2:   |Gi|={} |Gj|={} VT候補={}",
        doc2_gi.len(), doc2_gj.len(),
        vt_candidate_size(doc2_gi, doc2_gj));
}
