/// E56: 仮想gram → 疑似文書生成
///
/// 虚構挿入(E11-E15)で得られる仮想gram空間 Gv(α) から、
/// 直接テキストを「生成」する3手法を比較する。
///
/// 仮説: 仮想gramを並べて作った疑似文書は、元のアンカー文書と同等の
///       検索クエリとして機能するか？
///
/// 手法:
///   A: 上位gram単純連結  — VT²スコア降順に並べて連結
///   B: 重複スティッチング — gram間の接頭辞/接尾辞重複でパスを構築
///   C: カバレッジ最大化  — 仮想gramを最も多く含む実文書を橋渡し文書とする
///
/// 評価: 各疑似文書をクエリとしてbloom PPR→top-10検索し、
///       元アンカーで検索した場合との Jaccard を計測

use bitrag_core::bloom::*;
use bitrag_core::{load_corpus, gram_set, DocBits, Vocab};
use bitrag_core::matrix::{build_mdoc_idf, row_normalize, ppr};
use std::collections::{BTreeSet, HashMap};

const CORPUS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../corpus.txt");
const BITS:   usize = 4096;
const ALPHA:  f64   = 0.72;   // 虚構挿入パラメータ (α*)
const TOP_K:  usize = 30;     // 上位gram数

// ── 仮想トークンスコア ────────────────────────────────────────────────────────

fn idf(df: usize, n: usize) -> f64 {
    ((n as f64 + 1.0) / (df as f64 + 1.0)).ln() + 1.0
}

/// アンカー W, E の gram から仮想gram候補を列挙しスコアリング
fn virtual_grams(
    g_w: &BTreeSet<String>,
    g_e: &BTreeSet<String>,
    df_map: &HashMap<String, usize>,
    n: usize,
    alpha: f64,
) -> Vec<(f64, String)> {
    // 各アンカー固有gram (他方にないもの)
    let gi_only: Vec<&String> = g_w.iter().filter(|g| !g_e.contains(*g)).collect();
    let gj_only: Vec<&String> = g_e.iter().filter(|g| !g_w.contains(*g)).collect();

    // VT score = idf_w(gi) × idf_e(gj) の平均で各gramをスコアリング
    // 実際は gi と gj の組み合わせだが、gramとしての代表スコアを計算
    let mut scores: Vec<(f64, String)> = Vec::new();

    // Gv(α) スコア = α·idf_w(g) + (1-α)·idf_e(g)
    // 両アンカーの union に対して計算
    let all_grams: BTreeSet<&String> = g_w.iter().chain(g_e.iter()).collect();
    for g in &all_grams {
        let df_val = *df_map.get(*g).unwrap_or(&1);
        let idf_w = if g_w.contains(*g) { idf(df_val, n) } else { 0.0 };
        let idf_e = if g_e.contains(*g) { idf(df_val, n) } else { 0.0 };
        let score = alpha * idf_w + (1.0 - alpha) * idf_e;
        scores.push((score, (*g).clone()));
    }

    // VT² = 片側ゼロで大きなペナルティ → gi_only × gj_only の積スコアが高いgramを優先
    // 疑似 VT² スコア: gi_only か gj_only に含まれるgramは高スコア
    for g in &gi_only {
        let df_val = *df_map.get(*g).unwrap_or(&1);
        let s = idf(df_val, n);
        scores.push((s * s * alpha, (*g).clone()));
    }
    for g in &gj_only {
        let df_val = *df_map.get(*g).unwrap_or(&1);
        let s = idf(df_val, n);
        scores.push((s * s * (1.0 - alpha), (*g).clone()));
    }

    scores.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());
    // 重複除去
    let mut seen = BTreeSet::new();
    scores.retain(|(_, g)| seen.insert(g.clone()));
    scores
}

// ── 手法 A: 上位gram単純連結 ─────────────────────────────────────────────────

fn method_a(grams: &[(f64, String)], top_k: usize) -> String {
    grams.iter().take(top_k).map(|(_, g)| g.as_str()).collect::<Vec<_>>().join(" ")
}

// ── 手法 B: 重複スティッチング ───────────────────────────────────────────────

/// char gram 同士で接頭辞/接尾辞の文字列重複を探す (1文字以上)
fn gram_overlap(a: &str, b: &str) -> usize {
    let ac: Vec<char> = a.chars().collect();
    let bc: Vec<char> = b.chars().collect();
    let max_ov = ac.len().min(bc.len());
    for ov in (1..=max_ov).rev() {
        if ac[ac.len() - ov..] == bc[..ov] { return ov; }
    }
    0
}

fn method_b(grams: &[(f64, String)], top_k: usize) -> String {
    let candidates: Vec<&str> = grams.iter().take(top_k).map(|(_, g)| g.as_str()).collect();
    if candidates.is_empty() { return String::new(); }

    // 貪欲パス: 現在の末尾と最大重複するgramを次に選ぶ
    let mut used = vec![false; candidates.len()];
    let mut path: Vec<&str> = vec![candidates[0]];
    used[0] = true;
    let mut result: Vec<char> = candidates[0].chars().collect();

    for _ in 1..candidates.len() {
        let current = path.last().unwrap();
        let best = (0..candidates.len())
            .filter(|&i| !used[i])
            .max_by_key(|&i| gram_overlap(current, candidates[i]));
        if let Some(bi) = best {
            let ov = gram_overlap(current, candidates[bi]);
            let next_chars: Vec<char> = candidates[bi].chars().collect();
            result.extend_from_slice(&next_chars[ov..]);
            path.push(candidates[bi]);
            used[bi] = true;
        }
    }
    result.into_iter().collect()
}

// ── 手法 C: カバレッジ最大化 ─────────────────────────────────────────────────

fn method_c<'a>(
    grams: &[(f64, String)],
    top_k: usize,
    all_gsets: &[BTreeSet<String>],
    all_texts: &'a [String],
) -> (usize, &'a str) {
    let target: BTreeSet<&String> = grams.iter().take(top_k).map(|(_, g)| g).collect();
    let (best_idx, best_cov) = all_gsets.iter().enumerate()
        .map(|(i, gs)| {
            let hit = gs.iter().filter(|g| target.contains(g)).count();
            (i, hit)
        })
        .max_by_key(|&(_, c)| c)
        .unwrap_or((0, 0));
    println!("  カバレッジ最大化: 文書 #{best_idx} coverage={best_cov}/{top_k}");
    (best_idx, &all_texts[best_idx])
}

// ── bloom クエリ実行 ─────────────────────────────────────────────────────────

fn query_bloom_ppr(
    query: &str,
    blooms: &[Vec<u64>],
    m_row: &[f32],
    gsets: &[BTreeSet<String>],
    n: usize,
    top_n: usize,
) -> Vec<usize> {
    let q_bloom = merged_char_filter(query, 2, 3, BITS);
    let v0: Vec<f32> = (0..n).map(|j| {
        let (mut and, mut or) = (0u32, 0u32);
        for (a, b) in q_bloom.iter().zip(&blooms[j]) {
            and += (a & b).count_ones(); or += (a | b).count_ones();
        }
        if or == 0 { 0.0 } else { and as f32 / or as f32 }
    }).collect();
    let psc = ppr(&v0, m_row, n, 0.85, 5);
    let mut cands: Vec<(f32, usize)> = psc.iter().enumerate()
        .map(|(j, &s)| (s, j)).collect();
    cands.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());
    // exact rerank top-50
    let top50: Vec<usize> = cands[..50.min(cands.len())].iter().map(|&(_, j)| j).collect();
    let q_gs = gram_set(query);
    let mut exact: Vec<(f64, usize)> = top50.iter().map(|&j| {
        let i = q_gs.intersection(&gsets[j]).count();
        let u = q_gs.union(&gsets[j]).count();
        (if u == 0 { 0.0 } else { i as f64 / u as f64 }, j)
    }).collect();
    exact.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());
    exact.iter().take(top_n).map(|&(_, j)| j).collect()
}

fn set_overlap(a: &[usize], b: &[usize]) -> f64 {
    let sa: std::collections::HashSet<usize> = a.iter().copied().collect();
    let sb: std::collections::HashSet<usize> = b.iter().copied().collect();
    let i = sa.intersection(&sb).count();
    let u = sa.union(&sb).count();
    if u == 0 { 0.0 } else { i as f64 / u as f64 }
}

// ── メイン ───────────────────────────────────────────────────────────────────

fn main() {
    let texts = load_corpus(CORPUS);
    let n = texts.len();
    println!("=== E56: 仮想gram → 疑似文書生成 (n={n}, α={ALPHA}, top_k={TOP_K}) ===\n");

    let gsets: Vec<_> = texts.iter().map(|t| gram_set(t)).collect();
    let vocab = Vocab::build(&gsets, n, 0);
    let dbits: Vec<DocBits> = gsets.iter().map(|g| vocab.to_docbits(g)).collect();
    let blooms: Vec<Vec<u64>> = texts.iter().map(|t| merged_char_filter(t, 2, 3, BITS)).collect();
    let mut m_idf = build_mdoc_idf(&dbits, &vocab, n);
    row_normalize(&mut m_idf, n);

    // df マップ
    let df_map: HashMap<String, usize> = vocab.df.clone();

    // テストペア: 意味的に離れた文書ペア + 近いペア
    let pairs: &[(usize, usize, &str)] = &[
        (0,  50, "遠いペア"),
        (10, 20, "近いペア"),
        (5,  100, "中程度ペア"),
    ];

    for &(wi, ei, label) in pairs {
        println!("━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━");
        println!("  [{label}] W=#{wi} × E=#{ei}");
        println!("  W: {}", &texts[wi].chars().take(40).collect::<String>());
        println!("  E: {}", &texts[ei].chars().take(40).collect::<String>());

        let g_w = &gsets[wi];
        let g_e = &gsets[ei];
        let exact_jacc = {
            let i = g_w.intersection(g_e).count();
            let u = g_w.union(g_e).count();
            if u == 0 { 0.0 } else { i as f64 / u as f64 }
        };
        println!("  Jaccard(W,E)={:.4}  |Gw|={}  |Ge|={}",
            exact_jacc, g_w.len(), g_e.len());
        println!();

        // 仮想gramスコアリング
        let vg = virtual_grams(g_w, g_e, &df_map, n, ALPHA);
        println!("  仮想gram上位10 (Gv(α={ALPHA})):");
        for (s, g) in vg.iter().take(10) {
            println!("    {:8.4}  {g}", s);
        }
        println!();

        // ── 手法A ──────────────────────────────────────────────────────────
        let text_a = method_a(&vg, TOP_K);
        println!("  [手法A] 単純連結 (top-{TOP_K} gram を空白結合):");
        println!("    「{}」", text_a.chars().take(80).collect::<String>());

        // ── 手法B ──────────────────────────────────────────────────────────
        let text_b = method_b(&vg, TOP_K);
        println!("  [手法B] 重複スティッチング:");
        println!("    「{}」", text_b.chars().take(80).collect::<String>());

        // ── 手法C ──────────────────────────────────────────────────────────
        print!("  [手法C] ");
        let (bridge_idx, text_c) = method_c(&vg, TOP_K, &gsets, &texts);
        println!("    「{}」", text_c.chars().take(80).collect::<String>());
        println!();

        // ── 検索評価: 各疑似文書をクエリとして使う ────────────────────────
        let anchor_q  = format!("{} {}", &texts[wi].chars().take(20).collect::<String>(),
                                         &texts[ei].chars().take(20).collect::<String>());
        let top10_anchor = query_bloom_ppr(&anchor_q, &blooms, &m_idf, &gsets, n, 10);
        let top10_a    = query_bloom_ppr(&text_a, &blooms, &m_idf, &gsets, n, 10);
        let top10_b    = query_bloom_ppr(&text_b, &blooms, &m_idf, &gsets, n, 10);
        let top10_c    = query_bloom_ppr(text_c, &blooms, &m_idf, &gsets, n, 10);

        // W自身 / E自身 も比較
        let top10_w = query_bloom_ppr(&texts[wi], &blooms, &m_idf, &gsets, n, 10);
        let top10_e = query_bloom_ppr(&texts[ei], &blooms, &m_idf, &gsets, n, 10);

        println!("  検索結果 Jaccard (vs アンカー連結クエリ):");
        println!("    アンカー連結 (baseline): {:4} 文書", top10_anchor.len());
        println!("    vs W直接クエリ:   overlap={:.3}", set_overlap(&top10_anchor, &top10_w));
        println!("    vs E直接クエリ:   overlap={:.3}", set_overlap(&top10_anchor, &top10_e));
        println!("    vs 手法A:         overlap={:.3}", set_overlap(&top10_anchor, &top10_a));
        println!("    vs 手法B:         overlap={:.3}", set_overlap(&top10_anchor, &top10_b));
        println!("    vs 手法C:         overlap={:.3} (文書#{bridge_idx})", set_overlap(&top10_anchor, &top10_c));

        // 手法A の top-10 文書を表示
        println!();
        println!("  [手法A クエリの検索結果 top-5]:");
        for (rank, &j) in top10_a.iter().take(5).enumerate() {
            println!("    {}. #{j} {}",
                rank + 1, texts[j].chars().take(50).collect::<String>());
        }
        println!();
    }

    // ── 総括 ─────────────────────────────────────────────────────────────────
    println!("━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━");
    println!("=== 総括 ===");
    println!("手法A: 単純連結 — bloom可能(文字gram) / LLMに渡せる / 非文法的");
    println!("手法B: スティッチング — より連続的 / 短いテキスト / 意味保持度↑");
    println!("手法C: カバレッジ最大化 — 実文書 / 文法的 / 橋渡し文書として優秀");
}
