/// 実験No.36: 聖書コーパスへの虚構挿入 (アンカー補間)
///
/// 芥川実験(E11〜E15)の虚構挿入手法を英語KJV聖書(24,995節)に適用。
///
/// 手法: interpolate(G_i, G_j, α)
///   inter   = G_i ∩ G_j
///   sym     = (G_i ∪ G_j) \ inter   (対称差)
///   sym_idf = sort(sym, IDF desc)
///   k       = max(1, floor(|sym| × α))
///   G_v     = inter ∪ sym_idf[:k]
///
/// α = 0 → G_i のみ  /  α = 1 → G_j のみ  /  α* = 相転移点

use std::collections::{BTreeSet, HashMap};
use std::time::Instant;
use bitrag_core::{load_corpus, gram_set, Vocab};

const CORPUS: &str  = "corpus.txt";
const THRESH: f64   = 0.01;  // reach 閾値 (IDF和スコア)

// アンカーペア: (名前, テキストW, テキストE)
const PAIRS: &[(&str, &str, &str)] = &[
    (
        "A: Creation vs Love (Gen1:1 ↔ 1Cor13:13)",
        "In the beginning God created the heaven and the earth.",
        "And now abideth faith hope charity these three but the greatest of these is charity.",
    ),
    (
        "B: Shepherd vs Prodigal (Ps23:1 ↔ Lk15:20)",
        "The LORD is my shepherd I shall not want.",
        "And he arose and came to his father. But when he was yet a great way off his father saw him.",
    ),
    (
        "C: Beatitudes vs Wrath (Mt5:3 ↔ Rev6:17)",
        "Blessed are the poor in spirit for theirs is the kingdom of heaven.",
        "For the great day of his wrath is come and who shall be able to stand.",
    ),
];

fn main() {
    println!("=== 実験No.36: 聖書KJVへの虚構挿入 (アンカー補間) ===\n");

    let t0 = Instant::now();
    let sentences = load_corpus(CORPUS);
    let n = sentences.len();
    let gsets: Vec<BTreeSet<String>> = sentences.iter().map(|s| gram_set(s)).collect();
    let vocab = Vocab::build(&gsets, n, 0);
    let load_ms = t0.elapsed().as_millis();

    // 転置インデックス (gram → 文書IDリスト)
    let mut inv: HashMap<&str, Vec<usize>> = HashMap::new();
    for (i, gs) in gsets.iter().enumerate() {
        for g in gs { inv.entry(g.as_str()).or_default().push(i); }
    }
    // IDF (Vocab から f64 に変換)
    let idf: HashMap<&str, f64> = vocab.terms.iter()
        .enumerate()
        .map(|(i, g)| (g.as_str(), (vocab.idf_sq[i] as f64).sqrt()))
        .collect();

    println!("コーパス: {}節  語彙: {}  読込: {}ms\n", n, vocab.terms.len(), load_ms);

    for &(pair_name, text_w, text_e) in PAIRS {
        run_pair(pair_name, text_w, text_e, &sentences, &gsets, &inv, &idf);
        println!();
    }
}

fn run_pair(
    name:      &str,
    text_w:    &str,
    text_e:    &str,
    sentences: &[String],
    gsets:     &[BTreeSet<String>],
    inv:       &HashMap<&str, Vec<usize>>,
    idf:       &HashMap<&str, f64>,
) {
    println!("━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━");
    println!("[{}]", name);
    println!("  W: {}", &text_w.chars().take(65).collect::<String>());
    println!("  E: {}", &text_e.chars().take(65).collect::<String>());
    println!();

    let gw: BTreeSet<String> = gram_set(text_w);
    let ge: BTreeSet<String> = gram_set(text_e);

    let inter: BTreeSet<&str> = gw.iter()
        .filter(|g| ge.contains(*g))
        .map(|g| g.as_str())
        .collect();

    let mut sym: Vec<&str> = gw.iter().chain(ge.iter())
        .filter(|g| !inter.contains(g.as_str()))
        .map(|g| g.as_str())
        .collect();
    sym.sort_by(|a, b| {
        let ia = idf.get(a).copied().unwrap_or(0.0);
        let ib = idf.get(b).copied().unwrap_or(0.0);
        ib.partial_cmp(&ia).unwrap()
    });
    sym.dedup();

    println!("  |G_W|={} |G_E|={} inter={} sym={}",
        gw.len(), ge.len(), inter.len(), sym.len());
    println!();

    // α スイープ
    let alphas: Vec<f64> = (0..=20).map(|i| i as f64 * 0.05).collect();
    let mut reach_prev = 0usize;
    let mut alpha_star = 0.0f64;
    let mut max_jump   = 0usize;

    println!("  α      |G_v|  reach   Δreach");
    println!("  ─────────────────────────────────────────");

    for &alpha in &alphas {
        let gv = interpolate(&inter, &sym, alpha, idf);
        let reach = count_reach(&gv, gsets, inv, idf, THRESH);
        let jump = reach.saturating_sub(reach_prev);

        if jump > max_jump {
            max_jump   = jump;
            alpha_star = alpha;
        }

        let marker = if jump > 100 { " ◀ 相転移" } else { "" };
        println!("  α={:.2}  {:>5}  {:>6}  {:>+7}{}", alpha, gv.len(), reach, jump as i64, marker);
        reach_prev = reach;
    }

    // α* での上位文書を表示
    println!();
    println!("  ─── α* = {:.2} (最大ジャンプ +{}) での上位5節 ───", alpha_star, max_jump);
    let gv_star = interpolate(&inter, &sym, alpha_star, idf);
    let top5 = topk(&gv_star, gsets, inv, idf, 5);
    for (score, doc_id) in &top5 {
        let text: String = sentences[*doc_id].chars().take(65).collect();
        println!("    [{:5}] {:.4}  {}", doc_id, score, text);
    }

    // 橋渡しgramを表示
    println!();
    let bridge_grams: Vec<&&str> = gv_star.iter()
        .filter(|g| !inter.contains(*g))
        .take(8)
        .collect();
    let bridge_str: Vec<String> = bridge_grams.iter()
        .map(|g| format!("「{}」(idf={:.2})", g, idf.get(*g).copied().unwrap_or(0.0)))
        .collect();
    println!("  橋渡しgram(IDF順): {}", bridge_str.join(" "));
}

/// 補間: inter ∪ sym_idf[:max(1, floor(|sym|×α))]
fn interpolate<'a>(
    inter: &BTreeSet<&'a str>,
    sym:   &[&'a str],    // IDF降順ソート済み
    alpha: f64,
    _idf:  &HashMap<&str, f64>,
) -> Vec<&'a str> {
    let k = (sym.len() as f64 * alpha).floor() as usize;
    let k = if alpha > 0.0 { k.max(1) } else { 0 };
    let mut gv: Vec<&str> = inter.iter().copied().collect();
    for &g in sym.iter().take(k) {
        if !inter.contains(g) { gv.push(g); }
    }
    gv
}

/// reach: スコア > thresh の文書数
fn count_reach(
    gv:    &[&str],
    gsets: &[BTreeSet<String>],
    inv:   &HashMap<&str, Vec<usize>>,
    idf:   &HashMap<&str, f64>,
    thresh: f64,
) -> usize {
    let cands: BTreeSet<usize> = gv.iter()
        .filter_map(|g| inv.get(g))
        .flat_map(|v| v.iter().copied())
        .collect();
    cands.into_iter()
        .filter(|&i| idf_score(gv, &gsets[i], idf) > thresh)
        .count()
}

/// IDF和スコア (Jaccard の分子側)
fn idf_score(gq: &[&str], gi: &BTreeSet<String>, idf: &HashMap<&str, f64>) -> f64 {
    gq.iter()
        .filter(|g| gi.contains(**g))
        .map(|g| idf.get(g).copied().unwrap_or(0.0))
        .sum()
}

/// 上位K文書
fn topk(
    gq:    &[&str],
    gsets: &[BTreeSet<String>],
    inv:   &HashMap<&str, Vec<usize>>,
    idf:   &HashMap<&str, f64>,
    k:     usize,
) -> Vec<(f64, usize)> {
    let cands: BTreeSet<usize> = gq.iter()
        .filter_map(|g| inv.get(g))
        .flat_map(|v| v.iter().copied())
        .collect();
    let mut scored: Vec<(f64, usize)> = cands.into_iter()
        .map(|i| (idf_score(gq, &gsets[i], idf), i))
        .filter(|(s, _)| *s > 0.0)
        .collect();
    scored.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());
    scored.truncate(k);
    scored
}
