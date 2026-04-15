// E34: 虚構挿入主体のLLM応答精度評価 — コンテキスト生成バイナリ
//
// bitrag-core の load_corpus / gram_set / Vocab を利用し、
// 虚構挿入（fiction insertion）の idf 加重補間を実装する。
//
// 入力: CLI 引数でクエリを受け取る
// 出力: JSON { query, plain_context, fiction_context, fiction_alpha, ... }
//
// Plain RAG:
//   IDF 加重 Jaccard スコアリング → 上位 TOP_K 文
//
// Fiction-inserted RAG (α = ALPHA):
//   Step 1: build_anchor(query, k=2) — クエリ上位2文書のアンカー構築
//   Step 2: Gv(α) = Gi∩Gj ∪ top-k(sym(Gi,Gj), by IDF desc)
//            k = floor(|sym| × α)
//   Step 3: Gv で再スコアリング → 上位 TOP_K 文

use std::collections::{BTreeSet, HashMap};
use serde::Serialize;
use bitrag_core::{load_corpus, gram_set, Vocab};

const TOP_K: usize = 5;
const ALPHA: f64 = 0.70;

// ── 転置インデックス ────────────────────────────────────────────────

fn build_inverted(gram_lists: &[BTreeSet<String>]) -> HashMap<String, Vec<usize>> {
    let mut inv: HashMap<String, Vec<usize>> = HashMap::new();
    for (i, gl) in gram_lists.iter().enumerate() {
        for g in gl { inv.entry(g.clone()).or_default().push(i); }
    }
    inv
}

// ── IDF 加重スコアリング (bitrag-core Vocab を利用) ─────────────────
//
// score(Gq, Gi) = Σ_{g ∈ Gq ∩ Gi} idf(g)
// idf(g) = sqrt(vocab.idf_sq[idx]) — Vocab は idf_sq として保持

fn idf_score(
    gq: &BTreeSet<String>,
    gi: &BTreeSet<String>,
    vocab: &Vocab,
) -> f64 {
    gq.intersection(gi)
        .filter_map(|g| vocab.idx.get(g))
        .map(|&i| (vocab.idf_sq[i] as f64).sqrt())
        .sum()
}

fn top_k_docs(
    gq: &BTreeSet<String>,
    gram_lists: &[BTreeSet<String>],
    inv: &HashMap<String, Vec<usize>>,
    vocab: &Vocab,
    k: usize,
) -> Vec<(f64, usize)> {
    let mut cands: BTreeSet<usize> = BTreeSet::new();
    for g in gq {
        if let Some(v) = inv.get(g) {
            for &i in v { cands.insert(i); }
        }
    }
    let mut scored: Vec<(f64, usize)> = cands.into_iter()
        .map(|i| (idf_score(gq, &gram_lists[i], vocab), i))
        .filter(|(s, _)| *s > 0.0)
        .collect();
    scored.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());
    scored.truncate(k);
    scored
}

// ── 虚構挿入 補間 (fiction insertion) ──────────────────────────────
//
// 実験11〜12 で確立したアルゴリズムを bitrag-core Vocab の IDF で実装:
//
// Gv(α) = Gi∩Gj ∪ { top-k grams from sym(Gi,Gj) sorted by idf(g) desc }
//   k    = max(1, floor(|sym(Gi,Gj)| × α))
//
// α* ≈ 0.66〜0.75 が仮想空間の点火閾値 (実験11-12 結果)
// α = 0.70 を E34 の標準パラメータとして使用

fn fiction_interpolate(
    gi: &BTreeSet<String>,
    gj: &BTreeSet<String>,
    alpha: f64,
    vocab: &Vocab,
) -> BTreeSet<String> {
    let inter: BTreeSet<String> = gi.intersection(gj).cloned().collect();
    let sym: BTreeSet<String> = gi.symmetric_difference(gj).cloned().collect();

    // sym を IDF 降順でソート (bitrag-core Vocab.idf_sq を利用)
    let mut sym_sorted: Vec<(&String, f64)> = sym.iter()
        .map(|g| {
            let idf = vocab.idx.get(g)
                .map(|&i| (vocab.idf_sq[i] as f64).sqrt())
                .unwrap_or(0.0);
            (g, idf)
        })
        .collect();
    sym_sorted.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap());

    let k = ((sym_sorted.len() as f64 * alpha) as usize).max(1);
    let mut gv = inter;
    for (g, _) in sym_sorted.iter().take(k) {
        gv.insert((*g).clone());
    }
    gv
}

// ── 出力型 ──────────────────────────────────────────────────────────

#[derive(Serialize, Clone)]
struct DocEntry {
    text: String,
    score: f64,
    rank: usize,
}

#[derive(Serialize)]
struct Output {
    query: String,
    plain_context: Vec<DocEntry>,
    fiction_context: Vec<DocEntry>,
    fiction_alpha: f64,
    plain_total_score: f64,
    fiction_total_score: f64,
}

// ── main ─────────────────────────────────────────────────────────────

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let query = if args.len() > 1 {
        args[1..].join(" ")
    } else {
        "芥川龍之介 作品".to_string()
    };

    let corpus_path = std::env::var("CORPUS_PATH").unwrap_or_else(|_| {
        let manifest = env!("CARGO_MANIFEST_DIR");
        format!("{}/../corpus.txt", manifest)
    });

    // bitrag-core の load_corpus を利用
    let texts_owned = load_corpus(&corpus_path);
    let texts: Vec<&str> = texts_owned.iter().map(|s| s.as_str()).collect();
    let n = texts.len();

    // bitrag-core の gram_set を利用して gram リスト構築
    let gram_lists: Vec<BTreeSet<String>> = texts.iter().map(|t| gram_set(t)).collect();

    // bitrag-core の Vocab で IDF を構築
    let vocab = Vocab::build(&gram_lists, n, 0);

    // 転置インデックス構築
    let inv = build_inverted(&gram_lists);

    let gq = gram_set(&query);

    // ── Plain RAG ──────────────────────────────────────────────────
    let plain_hits = top_k_docs(&gq, &gram_lists, &inv, &vocab, TOP_K);
    let plain_total: f64 = plain_hits.iter().map(|(s, _)| s).sum();
    let plain_context: Vec<DocEntry> = plain_hits.iter().enumerate()
        .map(|(rank, (score, idx))| DocEntry {
            text: texts[*idx].to_string(),
            score: *score,
            rank: rank + 1,
        })
        .collect();

    // ── Fiction-inserted RAG (α = ALPHA) ────────────────────────────
    // Step 1: build_anchor — クエリ上位2文書から Gi, Gj を取得
    let anchor_hits = top_k_docs(&gq, &gram_lists, &inv, &vocab, 2);
    let fiction_context: Vec<DocEntry> = if anchor_hits.len() >= 2 {
        let gi = &gram_lists[anchor_hits[0].1];
        let gj = &gram_lists[anchor_hits[1].1];

        // Step 2: fiction_interpolate — bitrag-core Vocab の IDF で補間
        let gv = fiction_interpolate(gi, gj, ALPHA, &vocab);

        // Step 3: 仮想空間クエリで再スコアリング
        let fiction_hits = top_k_docs(&gv, &gram_lists, &inv, &vocab, TOP_K);
        fiction_hits.iter().enumerate()
            .map(|(rank, (score, idx))| DocEntry {
                text: texts[*idx].to_string(),
                score: *score,
                rank: rank + 1,
            })
            .collect()
    } else {
        // クエリが短すぎてアンカー2文書が取れない場合は Plain と同一
        plain_context.clone()
    };

    let fiction_total: f64 = fiction_context.iter().map(|d| d.score).sum();

    let output = Output {
        query,
        plain_context,
        fiction_context,
        fiction_alpha: ALPHA,
        plain_total_score: plain_total,
        fiction_total_score: fiction_total,
    };

    println!("{}", serde_json::to_string(&output).unwrap());
}
