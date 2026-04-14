// 実験No.26: k=4補完経路の意図的設計
//
// 目的:
//   k=2〜4ホップの経路を可視化し、
//   アンカーペアを逆引き（目標文書から逆算）して中間gramを選ぶ手順を実装する。
//   3経路で再現性を検証し、共通するgramの選択規則（ヒューリスティック）を導出する。
//
// 設計した3経路:
//   経路A: 「恋しい」→「別れ」  (失恋→別れ の近似路)
//   経路B: 「悲しい」→「涙を」 (感情→現象、「涙を流す」系の文書へ)
//   経路C: 「美しい」→「薔薇」  (形容→具体物)

use std::collections::{BTreeSet, HashMap};
use bitrag_core::{
    load_corpus, gram_set,
    DocBits, Vocab,
    build_mdoc_idf, row_normalize, hop,
    gini, shorten, reach_count,
};

const CORPUS_PATH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../corpus.txt");
const DF_HUB_RATIO: f32 = 0.25; // df > N*DF_HUB_RATIO はハブ

/// アンカーgramから初期スコアベクトルv₀を作成
/// 各文書のIDF²スコア合計（そのgramを含む文書にスコアを割り当て）
fn query_vector(gram: &str, gram_lists: &[BTreeSet<String>], vocab: &Vocab) -> Vec<f32> {
    let n = gram_lists.len();
    let mut v = vec![0.0f32; n];
    for (i, gl) in gram_lists.iter().enumerate() {
        if gl.contains(gram) {
            if let Some(&idx) = vocab.idx.get(gram) {
                v[i] = vocab.idf_sq[idx];
            }
        }
    }
    let sum: f32 = v.iter().sum();
    if sum > 1e-12 { for x in v.iter_mut() { *x /= sum; } }
    v
}

/// 上位k件の (score, doc_index, snippet) を返す
fn top_docs(scores: &[f32], texts: &[&str], k: usize) -> Vec<(f32, usize, String)> {
    let mut v: Vec<(f32, usize)> = scores.iter().enumerate()
        .filter(|(_, &s)| s > 1e-9)
        .map(|(i, &s)| (s, i))
        .collect();
    v.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());
    v.truncate(k);
    v.iter().map(|(s, i)| (*s, *i, shorten(texts[*i], 28))).collect()
}

/// 文書スコアから各gramの「到達重み」を計算
/// gram g の到達重み = そのgramを含む文書のスコア合計
fn gram_reach_weights(scores: &[f32], gram_lists: &[BTreeSet<String>], vocab: &Vocab)
    -> Vec<(f32, String, usize)>  // (weight, gram, df)
{
    let mut weights: HashMap<String, f32> = HashMap::new();
    for (i, gl) in gram_lists.iter().enumerate() {
        if scores[i] < 1e-9 { continue; }
        for g in gl { *weights.entry(g.clone()).or_default() += scores[i]; }
    }
    let mut result: Vec<(f32, String, usize)> = weights.into_iter()
        .map(|(g, w)| {
            let df = vocab.df.get(&g).copied().unwrap_or(0);
            (w, g, df)
        })
        .collect();
    result.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());
    result
}

/// 中間gramの候補を逆引き:
/// 前方v_fwd (ソースから) と 後方v_bwd (ターゲットから) の積 = 橋渡し文書スコア
/// その橋渡し文書が共有するgramを橋渡しgramとして選出
fn bridge_grams(
    v_fwd: &[f32],
    v_bwd: &[f32],
    gram_lists: &[BTreeSet<String>],
    vocab: &Vocab,
    n_docs: usize,
) -> Vec<(f32, String, usize, f32)>  // (bridge_score, gram, df, idf)
{
    let n = v_fwd.len();
    // 橋渡し文書スコア = fwd × bwd
    let bridge_doc: Vec<f32> = (0..n).map(|i| v_fwd[i] * v_bwd[i]).collect();

    let mut gram_scores: HashMap<String, f32> = HashMap::new();
    for (i, gl) in gram_lists.iter().enumerate() {
        if bridge_doc[i] < 1e-15 { continue; }
        for g in gl {
            *gram_scores.entry(g.clone()).or_default() += bridge_doc[i];
        }
    }

    let hub_df = (n_docs as f32 * DF_HUB_RATIO) as usize;
    let mut result: Vec<(f32, String, usize, f32)> = gram_scores.into_iter()
        .filter_map(|(g, score)| {
            let df = vocab.df.get(&g).copied().unwrap_or(0);
            if df > hub_df || df < 2 { return None; }  // ハブ・孤立を除外
            let idx = vocab.idx.get(&g)?;
            let idf = vocab.idf_sq[*idx].sqrt();
            Some((score, g, df, idf))
        })
        .collect();
    result.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());
    result
}

fn sep() { println!("{}", "━".repeat(64)); }

fn print_hop_chain(
    label: &str,
    source_gram: &str,
    k_max: usize,
    gram_lists: &[BTreeSet<String>],
    vocab: &Vocab,
    m_doc: &[f32],
    texts: &[&str],
) {
    let n = texts.len();
    sep();
    println!("【{}】 ソースgram=「{}」  k=1〜{}", label, source_gram, k_max);
    println!();

    let v0 = query_vector(source_gram, gram_lists, vocab);
    let src_docs = top_docs(&v0, texts, 3);
    println!("  k=0 (初期): 到達={} 文書", reach_count(&v0, 1e-9));
    for (s, _, snip) in &src_docs {
        println!("        [{:.4}] {}", s, snip);
    }
    println!();

    let mut v = v0.clone();
    for k in 1..=k_max {
        v = hop(&v, m_doc, n);
        let rc = reach_count(&v, 1e-9);
        let g = gini(&v);
        let top = top_docs(&v, texts, 3);
        let gram_reach = gram_reach_weights(&v, gram_lists, vocab);

        println!("  k={}: 到達={:3}文書  Gini={:.3}", k, rc, g);
        println!("    上位文書:");
        for (s, _, snip) in &top {
            println!("      [{:.4}] {}", s, snip);
        }
        // 高IDF・中df gramのみ表示（ハブ除外）
        let hub_df = (n as f32 * DF_HUB_RATIO) as usize;
        let top_grams: Vec<_> = gram_reach.iter()
            .filter(|(_, _g, df)| *df < hub_df && *df >= 2)
            .take(5)
            .collect();
        println!("    上位中間gram (df<{}):  ", hub_df);
        for (w, g, df) in &top_grams {
            let idf = vocab.df.get(g.as_str())
                .map(|&d| ((n as f32 + 1.0) / (d as f32 + 1.0)).ln() + 1.0)
                .unwrap_or(0.0);
            print!("      [{:.4}] 「{}」 df={} idf={:.2}", w, g, df, idf);
            println!();
        }
        println!();
    }
}

fn print_route_design(
    route_id: &str,
    src_gram: &str,
    tgt_gram: &str,
    gram_lists: &[BTreeSet<String>],
    vocab: &Vocab,
    m_doc: &[f32],
    texts: &[&str],
) {
    let n = texts.len();
    sep();
    println!("経路{}: 「{}」→「{}」", route_id, src_gram, tgt_gram);
    println!();

    let v0_src = query_vector(src_gram, gram_lists, vocab);
    let v0_tgt = query_vector(tgt_gram, gram_lists, vocab);

    // k=1 前方
    let v1_fwd = hop(&v0_src, m_doc, n);
    // k=1 後方
    let v1_bwd = hop(&v0_tgt, m_doc, n);
    // k=2 前方
    let v2_fwd = hop(&v1_fwd, m_doc, n);
    // k=2 後方
    let v2_bwd = hop(&v1_bwd, m_doc, n);

    println!("  [逆引き] ターゲット「{}」の初期到達文書:", tgt_gram);
    for (s, _, snip) in top_docs(&v0_tgt, texts, 3) {
        println!("    [{:.4}] {}", s, snip);
    }
    println!();

    // 橋渡しgram (k=1前方 × k=1後方)
    let bridges_k1 = bridge_grams(&v1_fwd, &v1_bwd, gram_lists, vocab, n);
    println!("  [k=1橋渡しgram] (前方×後方の交差点, df<{}, df≥2):",
        (n as f32 * DF_HUB_RATIO) as usize);
    for (score, g, df, idf) in bridges_k1.iter().take(5) {
        println!("    [{:.6}] 「{}」 df={} idf={:.2}", score, g, df, idf);
    }
    println!();

    // 橋渡しgram (k=2前方 × k=2後方)
    let bridges_k2 = bridge_grams(&v2_fwd, &v2_bwd, gram_lists, vocab, n);
    println!("  [k=2橋渡しgram] (df<{}, df≥2):",
        (n as f32 * DF_HUB_RATIO) as usize);
    for (score, g, df, idf) in bridges_k2.iter().take(5) {
        println!("    [{:.6}] 「{}」 df={} idf={:.2}", score, g, df, idf);
    }
    println!();

    // 経路の再現性検証: 橋渡しgramを使って経路を再構成
    if let Some((_, bridge_gram, _, _)) = bridges_k1.first() {
        let v_bridge = query_vector(bridge_gram, gram_lists, vocab);
        let v_bridge_hop = hop(&v_bridge, m_doc, n);
        // bridge_gram経由でtgt_gramに到達できるか
        let tgt_score: f32 = gram_lists.iter().enumerate()
            .filter(|(_, gl)| gl.contains(tgt_gram))
            .map(|(i, _)| v_bridge_hop[i])
            .sum();
        println!("  [再現性] 橋渡しgram「{}」→hop→ターゲット「{}」到達スコア: {:.6}",
            bridge_gram, tgt_gram, tgt_score);
        let direct = gram_lists.iter().enumerate()
            .filter(|(_, gl)| gl.contains(tgt_gram))
            .map(|(i, _)| v0_src[i])
            .sum::<f32>();
        println!("  [比較]   ソース直接→ターゲット「{}」到達スコア: {:.6}", tgt_gram, direct);
        if tgt_score > direct {
            println!("  → 橋渡しgram経由のほうが到達スコアが高い ✓ 経路設計成功");
        } else {
            println!("  → 橋渡しgram経由と直接の差が小さい（経路が短い可能性）");
        }
    }
    println!();
}

fn print_heuristics(
    routes: &[(&str, &str, &str)],  // (route_id, src_gram, tgt_gram)
    gram_lists: &[BTreeSet<String>],
    vocab: &Vocab,
    m_doc: &[f32],
    texts: &[&str],
) {
    let n = texts.len();
    sep();
    println!("[選択規則の整理]  全経路の橋渡しgramを統計化");
    println!();

    let hub_df = (n as f32 * DF_HUB_RATIO) as usize;
    let mut all_bridges: Vec<(String, usize, f32, String)> = Vec::new(); // (gram, df, idf, route)

    for (route_id, src_gram, tgt_gram) in routes {
        let v0_src = query_vector(src_gram, gram_lists, vocab);
        let v0_tgt = query_vector(tgt_gram, gram_lists, vocab);
        let v1_fwd = hop(&v0_src, m_doc, n);
        let v1_bwd = hop(&v0_tgt, m_doc, n);
        let bridges = bridge_grams(&v1_fwd, &v1_bwd, gram_lists, vocab, n);
        for (_, g, df, idf) in bridges.iter().take(10) {
            all_bridges.push((g.clone(), *df, *idf, route_id.to_string()));
        }
    }

    // df 分布
    let dfs: Vec<f32> = all_bridges.iter().map(|(_, df, _, _)| *df as f32).collect();
    let avg_df = dfs.iter().sum::<f32>() / dfs.len().max(1) as f32;
    let min_df = dfs.iter().cloned().fold(f32::MAX, f32::min);
    let max_df = dfs.iter().cloned().fold(f32::MIN, f32::max);

    // IDF 分布
    let idfs: Vec<f32> = all_bridges.iter().map(|(_, _, idf, _)| *idf).collect();
    let avg_idf = idfs.iter().sum::<f32>() / idfs.len().max(1) as f32;
    let min_idf = idfs.iter().cloned().fold(f32::MAX, f32::min);
    let max_idf = idfs.iter().cloned().fold(f32::MIN, f32::max);

    println!("  橋渡しgram総数: {} (各経路top10)", all_bridges.len());
    println!();
    println!("  ── df 統計 ──");
    println!("    avg={:.1}  min={:.0}  max={:.0}", avg_df, min_df, max_df);
    println!("    ハブ閾値(df>N/4={})未満に全gram収まっている: {}",
        hub_df,
        all_bridges.iter().all(|(_, df, _, _)| *df <= hub_df));
    println!();
    println!("  ── IDF 統計 ──");
    println!("    avg={:.3}  min={:.3}  max={:.3}", avg_idf, min_idf, max_idf);
    println!();

    // 複数経路に共通するgram
    let mut gram_routes: HashMap<String, Vec<String>> = HashMap::new();
    for (g, _, _, route) in &all_bridges {
        gram_routes.entry(g.clone()).or_default().push(route.clone());
    }
    let shared: Vec<_> = gram_routes.iter()
        .filter(|(_, routes)| routes.len() >= 2)
        .collect();
    println!("  複数経路に共通するgram: {} 件", shared.len());
    for (g, routes) in shared.iter().take(5) {
        let df = vocab.df.get(g.as_str()).copied().unwrap_or(0);
        let idf = ((n as f32 + 1.0) / (df as f32 + 1.0)).ln() + 1.0;
        println!("    「{}」 df={} idf={:.2}  (経路: {})", g, df, idf, routes.join(", "));
    }
    println!();

    println!("  ── アンカー選択ヒューリスティック ──");
    println!("  H1: df範囲  2 ≤ df ≤ N/4={}", hub_df);
    println!("      → df<2 は孤立gram(伝播しない) / df>N/4 はハブ(全文書に拡散して識別不能)");
    println!("  H2: IDF下限  idf ≥ {:.2}", avg_idf * 0.5);
    println!("      → IDF低いgramは汎用助詞に近く意味経路を汚染する");
    println!("  H3: 共有率   gram がソース文書とターゲット文書の双方の近傍(hop=1)に出現");
    println!("      → 一方にのみ出現するgramは橋渡しにならない");
    println!("  H4: 文字数   gram長 ≥ 2文字 (bigram以上)");
    println!("      → 1文字gramはdf過大でH1に引っかかる");
    println!();

    // 経路長と到達改善の検証
    sep();
    println!("[k=2〜4 各ホップ 到達数サマリ]");
    println!();
    let test_grams = [("恋しい", "A"), ("悲しい", "B"), ("美しい", "C")];
    for (gram, label) in &test_grams {
        let v0 = query_vector(gram, gram_lists, vocab);
        let v1 = hop(&v0, m_doc, n);
        let v2 = hop(&v1, m_doc, n);
        let v3 = hop(&v2, m_doc, n);
        let v4 = hop(&v3, m_doc, n);
        println!("  経路{} ソース「{}」:", label, gram);
        println!("    k=0 到達={:3}  Gini={:.3}", reach_count(&v0, 1e-9), gini(&v0));
        println!("    k=1 到達={:3}  Gini={:.3}", reach_count(&v1, 1e-9), gini(&v1));
        println!("    k=2 到達={:3}  Gini={:.3}", reach_count(&v2, 1e-9), gini(&v2));
        println!("    k=3 到達={:3}  Gini={:.3}", reach_count(&v3, 1e-9), gini(&v3));
        println!("    k=4 到達={:3}  Gini={:.3}", reach_count(&v4, 1e-9), gini(&v4));
        println!();
    }
}

fn main() {
    let texts_owned = load_corpus(CORPUS_PATH);
    let texts: Vec<&str> = texts_owned.iter().map(|s| s.as_str()).collect();
    let n = texts.len();
    let gram_lists: Vec<_> = texts.iter().map(|t| gram_set(t)).collect();
    let vocab = Vocab::build(&gram_lists, n, 0);

    // 行正規化 IDF² M_doc
    let doc_bits: Vec<DocBits> = gram_lists.iter().map(|gl| vocab.to_docbits(gl)).collect();
    let mut m_doc = build_mdoc_idf(&doc_bits, &vocab, n);
    row_normalize(&mut m_doc, n);

    println!("=== 実験No.26: k=4補完経路の意図的設計 ===");
    println!("コーパス: {}文  語彙: {}  ハブ閾値: df>{}(N/4)",
        n, vocab.terms.len(), (n as f32 * DF_HUB_RATIO) as usize);
    println!();

    // ── Part 1: k=2〜4ホップ経路の可視化 ─────────────────────────────
    sep();
    println!("[Part 1] k=2〜4 ホップ経路の可視化");
    println!();

    print_hop_chain("経路A 前方伝播", "恋しい", 4, &gram_lists, &vocab, &m_doc, &texts);
    print_hop_chain("経路B 前方伝播", "悲しい", 4, &gram_lists, &vocab, &m_doc, &texts);
    print_hop_chain("経路C 前方伝播", "美しい", 4, &gram_lists, &vocab, &m_doc, &texts);

    // ── Part 2: 意図的経路設計（逆引き） ─────────────────────────────
    sep();
    println!("[Part 2] 意図的経路設計 — アンカーペアを逆引きで決定");
    println!();

    print_route_design("A", "恋しい", "別れ",   &gram_lists, &vocab, &m_doc, &texts);
    print_route_design("B", "悲しい", "涙を",      &gram_lists, &vocab, &m_doc, &texts);
    print_route_design("C", "美しい", "薔薇",    &gram_lists, &vocab, &m_doc, &texts);

    // ── Part 3: 選択規則の整理 ────────────────────────────────────────
    sep();
    println!("[Part 3] 選択規則（ヒューリスティック）の整理");
    println!();

    let routes = [
        ("A", "恋しい", "別れ"),
        ("B", "悲しい", "涙を"),
        ("C", "美しい", "薔薇"),
    ];
    print_heuristics(&routes, &gram_lists, &vocab, &m_doc, &texts);

    sep();
    println!("=== 実験No.26 完了 ===");
}
