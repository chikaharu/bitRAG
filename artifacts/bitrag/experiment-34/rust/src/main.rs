// 実験No.34: スパース化 — 密DocBits vs 疎SparseDocBits + 転置インデックス
//
// 問い: スパース表現 + 転置インデックスで何倍速くなるか？
//       Wikipedia規模でどこまで現実的か？
//
// 手法:
//   密: Vec<u64> (nw=290) の全文書スキャン
//   疎: Vec<u32> (非ゼロgramのみ) + InvertedIndex
//
// 比較軸:
//   A. メモリ (bytes/文書, 合計)
//   B. クエリ速度 (µs/クエリ)
//   C. スコア一致率 (top-10 recall)
//   D. Wikipedia外挿

use std::time::Instant;
use bitrag_core::{
    load_corpus, gram_set,
    DocBits, Vocab,
    top_k, shorten,
    sparse::{SparseDocBits, InvertedIndex, ScaleSimulator},
};

const CORPUS_PATH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../corpus.txt");
const REPS: usize = 5_000;

fn main() {
    // ── コーパス読み込み ───────────────────────────────────────────
    let texts_owned = load_corpus(CORPUS_PATH);
    let texts: Vec<&str> = texts_owned.iter().map(|s| s.as_str()).collect();
    let n = texts.len();
    let gram_lists: Vec<_> = texts.iter().map(|t| gram_set(t)).collect();
    let vocab = Vocab::build(&gram_lists, n, 0);
    let v = vocab.terms.len();
    let nw = (v + 63) / 64;

    // 密 DocBits
    let dense: Vec<DocBits> = gram_lists.iter().map(|gl| vocab.to_docbits(gl)).collect();

    // 疎 SparseDocBits
    let sparse_docs: Vec<SparseDocBits> = dense.iter()
        .map(|db| SparseDocBits::from_dense(&db.words))
        .collect();

    // 転置インデックス
    let inv_idx = InvertedIndex::build(&sparse_docs, v);
    let idx_stats = inv_idx.stats();

    println!("=== 実験No.34: スパース化ベンチマーク ===");
    println!("コーパス: {}文  語彙: {}  nw: {} u64/文書", n, v, nw);
    println!();

    // ── A. メモリ比較 ─────────────────────────────────────────────
    println!("━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━");
    println!("[A] メモリ使用量");
    println!();

    let dense_bytes_per_doc  = nw * 8;
    let dense_total          = dense_bytes_per_doc * n;
    let avg_gram: usize      = sparse_docs.iter().map(|s| s.count()).sum::<usize>() / n;
    let sparse_bytes_per_doc = avg_gram * 4;
    let sparse_total         = sparse_docs.iter().map(|s| s.memory_bytes()).sum::<usize>();
    let inv_mem              = idx_stats.mem_bytes;

    println!("  表現          bytes/文書   合計 ({n}文書)   圧縮率");
    println!("  ──────────────────────────────────────────────────────");
    println!("  密 (DocBits)   {:>8}    {:>8.1} KB    1.0×",
        dense_bytes_per_doc, dense_total as f64 / 1024.0);
    println!("  疎 (Sparse)    {:>8}    {:>8.1} KB    {:.1}×  (avg {}gram/文書)",
        sparse_bytes_per_doc, sparse_total as f64 / 1024.0,
        dense_total as f64 / sparse_total as f64, avg_gram);
    println!("  転置インデックス  —         {:>8.1} KB    —  ({}エントリ)",
        inv_mem as f64 / 1024.0, idx_stats.total_postings);
    println!();
    println!("  平均df: {:.1}文書/gram  非空gram: {}/{}",
        idx_stats.avg_df, idx_stats.nonempty_grams, idx_stats.vocab_size);

    // ── B. クエリ速度比較 ─────────────────────────────────────────
    println!();
    println!("━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━");
    println!("[B] クエリ速度 ({REPS}回平均)");
    println!();

    let queries = vec![
        ("後悔 別れ",      "低OOV"),
        ("失恋 西遊記",    "部分OOV"),
        ("失恋 無常 寂滅", "完全OOV"),
    ];

    println!("  クエリ                 密(µs)  疎+転置(µs)  倍速");
    println!("  ──────────────────────────────────────────────────────");

    for (q_text, label) in &queries {
        let gq = gram_set(q_text);
        let qb = vocab.to_docbits(&gq);
        let qs = SparseDocBits::from_dense(&qb.words);

        // 密: 全文書スキャン
        let t = Instant::now();
        for _ in 0..REPS {
            let _: Vec<f32> = dense.iter()
                .map(|db| qb.jaccard_idf(db, &vocab.idf_sq))
                .collect();
        }
        let us_dense = t.elapsed().as_micros() as f64 / REPS as f64;

        // 疎: 転置インデックス
        let t = Instant::now();
        for _ in 0..REPS {
            let _ = inv_idx.query_idf(&qs, &vocab.idf_sq, 10);
        }
        let us_sparse = t.elapsed().as_micros() as f64 / REPS as f64;

        println!("  [{label}] {:<14}  {:>6.1}µs   {:>8.2}µs    {:.0}×",
            q_text, us_dense, us_sparse,
            us_dense / us_sparse.max(0.001));
    }

    // ── C. スコア一致 (top-10 recall) ────────────────────────────
    println!();
    println!("━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━");
    println!("[C] スコア一致: dense top-10 vs sparse top-10 の recall");
    println!();

    for (q_text, label) in &queries {
        let gq = gram_set(q_text);
        let qb = vocab.to_docbits(&gq);
        let qs = SparseDocBits::from_dense(&qb.words);

        // 密 top-10
        let scores_dense: Vec<f32> = dense.iter()
            .map(|db| qb.jaccard_idf(db, &vocab.idf_sq))
            .collect();
        let top_dense: Vec<usize> = {
            let mut idx: Vec<usize> = (0..n).collect();
            idx.sort_unstable_by(|&a, &b| scores_dense[b].partial_cmp(&scores_dense[a]).unwrap());
            idx.truncate(10);
            idx
        };

        // 疎 top-10
        let top_sparse_raw = inv_idx.query_idf(&qs, &vocab.idf_sq, 10);
        let top_sparse: Vec<usize> = top_sparse_raw.iter().map(|&(id, _)| id as usize).collect();

        let recall = if top_dense.is_empty() { 1.0 } else {
            let hits = top_dense.iter().filter(|id| top_sparse.contains(id)).count();
            hits as f64 / top_dense.len() as f64
        };

        // dense top-3 を表示
        let tk = top_k(&scores_dense, &texts, 3);
        let ts: Vec<String> = tk.iter()
            .map(|(s, t)| format!("[{:.4}]{}", s, shorten(t, 16)))
            .collect();

        println!("  [{label}] 「{}」", q_text);
        println!("    top-10 recall = {:.0}%  dense top-3: {}", recall * 100.0, ts.join(" | "));
        println!();
    }

    // ── D. Wikiスケール外挿 ──────────────────────────────────────
    println!("━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━");
    println!("[D] スケール外挿シミュレーション");
    println!();

    let scenarios = [
        ("芥川 (実測)",          210,       18_499,    avg_gram),
        ("中規模 (青空文庫全体)", 15_000,    200_000,   120),
        ("日本語Wiki",           1_400_000, 500_000,   180),
        ("英語Wiki",             6_700_000, 2_000_000, 250),
    ];

    println!("  コーパス              文書数    語彙     密メモリ    疎メモリ   クエリ時間(密)  クエリ時間(疎)  倍速");
    println!("  ─────────────────────────────────────────────────────────────────────────────────────────────────");

    for (name, n_docs, vocab_sz, avg_g) in scenarios {
        let e = ScaleSimulator::estimate(n_docs, vocab_sz, avg_g);
        let dense_mem = if e.dense_mem_gb >= 1.0 {
            format!("{:.0}GB", e.dense_mem_gb)
        } else {
            format!("{:.0}MB", e.dense_mem_gb * 1000.0)
        };
        let sparse_mem = if e.sparse_mem_mb >= 1000.0 {
            format!("{:.1}GB", e.sparse_mem_mb / 1000.0)
        } else {
            format!("{:.0}MB", e.sparse_mem_mb)
        };
        let dense_t = if e.dense_ms_scalar >= 1000.0 {
            format!("{:.0}s", e.dense_ms_scalar / 1000.0)
        } else {
            format!("{:.0}ms", e.dense_ms_scalar)
        };
        let sparse_t = if e.sparse_ms >= 1.0 {
            format!("{:.0}ms", e.sparse_ms)
        } else {
            format!("{:.2}ms", e.sparse_ms)
        };
        println!("  {:<22}  {:>8}  {:>8}  {:>10}  {:>9}   {:>13}   {:>13}  {:>5.0}×",
            name, n_docs, vocab_sz, dense_mem, sparse_mem,
            dense_t, sparse_t, e.speedup);
    }

    // ── E. まとめ ────────────────────────────────────────────────
    println!();
    println!("━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━");
    println!("[E] 結論");
    println!();
    println!("  芥川コーパスでの実測:");
    println!("    メモリ削減: {:.1}×", dense_total as f64 / sparse_total as f64);
    {
        let gq = gram_set("後悔 別れ");
        let qb = vocab.to_docbits(&gq);
        let qs = SparseDocBits::from_dense(&qb.words);
        let t = Instant::now();
        for _ in 0..REPS {
            let _: Vec<f32> = dense.iter().map(|db| qb.jaccard_idf(db, &vocab.idf_sq)).collect();
        }
        let us_d = t.elapsed().as_micros() as f64 / REPS as f64;
        let t = Instant::now();
        for _ in 0..REPS {
            let _ = inv_idx.query_idf(&qs, &vocab.idf_sq, 10);
        }
        let us_s = t.elapsed().as_micros() as f64 / REPS as f64;
        println!("    クエリ高速化: {:.0}×  ({:.1}µs → {:.2}µs)",
            us_d / us_s.max(0.001), us_d, us_s);
    }
    println!();
    println!("  構造の選択指針:");
    println!("    文書数  < 10万  → 密DocBitsで十分 (RAMに乗る)");
    println!("    文書数  < 200万 → 疎+転置インデックスで <1ms/クエリ");
    println!("    文書数  > 200万 → 疎+転置+シャーディング (分散必須)");
    println!();
    println!("  xcorr (shift+popcount) のスパース化:");
    println!("    シフトk=1: 転置インデックスを語彙方向に1ずらしてAND");
    println!("    → 疎のまま shift+popcount が実装可能");
    println!("    → E31(SIMD) と組み合わせで更なる高速化余地あり");
}
