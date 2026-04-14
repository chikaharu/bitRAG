// 実験No.35: スコア統一 + Shiftのスパース対応
//
// 問い1: 疎のJaccard IDF² スコアが密と完全一致するか？ (recall 100%?)
// 問い2: 疎のShift (postings[g±k] 参照) が密のpopcount(Q & (D<<k)) と一致するか？
// 問い3: スパースShift の速度は密Shiftより何倍速いか？
//
// 実装:
//   query_jaccard_idf  : inter[d] = ポスティング集計、union[d] = q_norm + doc_norms[d] - inter[d]
//   query_shift_idf    : k≥1 は postings[g-k], postings[g+k] を参照してdecay^k × idf²を加算

use std::time::Instant;
use bitrag_core::{
    load_corpus, gram_set,
    DocBits, Vocab,
    shorten,
    sparse::{SparseDocBits, InvertedIndex, ScaleSimulator},
};

const CORPUS_PATH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../corpus.txt");
const REPS: usize = 10_000;
const MAX_SHIFT: usize = 2;
const DECAY: f32 = 0.5;
const TOP_K: usize = 10;

// 密のshift IDF スコアを全文書に対して計算
fn dense_shift_scores(
    qb: &DocBits,
    docs: &[DocBits],
    idf_sq: &[f32],
    max_shift: usize,
    decay: f32,
) -> Vec<f32> {
    let nw = qb.nw;
    docs.iter().map(|db| {
        // union (k=0)
        let mut union = 0.0f32;
        for w in 0..nw {
            let base = w * 64;
            let mut bits = qb.words[w] | db.words[w];
            while bits != 0 {
                let pos = bits.trailing_zeros() as usize;
                union += idf_sq[base + pos];
                bits &= bits - 1;
            }
        }
        if union < 1e-9 { return 0.0; }

        let mut score = 0.0f32;
        // k=0
        for w in 0..nw {
            let base = w * 64;
            let mut bits = qb.words[w] & db.words[w];
            while bits != 0 {
                let pos = bits.trailing_zeros() as usize;
                score += idf_sq[base + pos];
                bits &= bits - 1;
            }
        }
        // k=1..max_shift
        let mut wt = decay;
        for k in 1..=max_shift {
            let sl = db.shift_left(k);
            let sr = db.shift_right(k);
            for w in 0..nw {
                let base = w * 64;
                let mut bl = qb.words[w] & sl[w];
                while bl != 0 {
                    let pos = bl.trailing_zeros() as usize;
                    score += wt * idf_sq[base + pos];
                    bl &= bl - 1;
                }
                let mut br = qb.words[w] & sr[w];
                while br != 0 {
                    let pos = br.trailing_zeros() as usize;
                    score += wt * idf_sq[base + pos];
                    br &= br - 1;
                }
            }
            wt *= decay;
        }
        score / union
    }).collect()
}

fn top_ids(scores: &[f32], k: usize) -> Vec<usize> {
    let mut idx: Vec<usize> = (0..scores.len()).collect();
    idx.sort_unstable_by(|&a, &b| scores[b].partial_cmp(&scores[a]).unwrap());
    idx.truncate(k);
    idx
}

fn recall(dense_top: &[usize], sparse_top: &[usize]) -> f64 {
    if dense_top.is_empty() { return 1.0; }
    let hits = dense_top.iter().filter(|id| sparse_top.contains(id)).count();
    hits as f64 / dense_top.len() as f64
}

fn main() {
    let texts_owned = load_corpus(CORPUS_PATH);
    let texts: Vec<&str> = texts_owned.iter().map(|s| s.as_str()).collect();
    let n = texts.len();
    let gram_lists: Vec<_> = texts.iter().map(|t| gram_set(t)).collect();
    let vocab = Vocab::build(&gram_lists, n, 0);
    let v = vocab.terms.len();

    let dense: Vec<DocBits>       = gram_lists.iter().map(|gl| vocab.to_docbits(gl)).collect();
    let sparse: Vec<SparseDocBits> = dense.iter().map(|db| SparseDocBits::from_dense(&db.words)).collect();
    let inv = InvertedIndex::build(&sparse, v, &vocab.idf_sq);

    println!("=== 実験No.35: スコア統一 + Shiftスパース対応 ===");
    println!("コーパス: {}文  語彙: {}  shift K={}  decay={}", n, v, MAX_SHIFT, DECAY);
    println!();

    let queries: &[(&str, &str)] = &[
        ("後悔 別れ",      "低OOV"),
        ("失恋 西遊記",    "部分OOV"),
        ("失恋 無常 寂滅", "完全OOV"),
        ("夢 幻想 月",     "高重複"),
    ];

    // ── A. Jaccard IDF² スコア統一確認 ───────────────────────────
    println!("━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━");
    println!("[A] Jaccard IDF² スコア統一 (dense vs sparse)");
    println!("    期待: top-10 recall = 100%");
    println!();
    println!("  クエリ               recall   top-3 (dense score / sparse score)");
    println!("  ─────────────────────────────────────────────────────────────────");

    for (q_text, label) in queries {
        let gq = gram_set(q_text);
        let qb = vocab.to_docbits(&gq);
        let qs = SparseDocBits::from_dense(&qb.words);

        // 密スコア
        let sd: Vec<f32> = dense.iter()
            .map(|db| qb.jaccard_idf(db, &vocab.idf_sq))
            .collect();
        let top_d = top_ids(&sd, TOP_K);

        // 疎スコア
        let sp_raw = inv.query_jaccard_idf(&qs, &vocab.idf_sq, TOP_K);
        let top_s: Vec<usize> = sp_raw.iter().map(|&(id, _)| id as usize).collect();

        let rec = recall(&top_d, &top_s);

        // top-3の比較
        let cmp: Vec<String> = top_d.iter().take(3).map(|&id| {
            let sp_score = sp_raw.iter().find(|&&(i, _)| i == id as u32).map(|&(_, s)| s).unwrap_or(0.0);
            format!("d={:.5} s={:.5}{}",
                sd[id], sp_score,
                if (sd[id] - sp_score).abs() < 1e-4 { "✓" } else { "✗" })
        }).collect();

        println!("  [{label}] {:<14} {:.0}%    {}",
            q_text, rec * 100.0, cmp.join("  "));
    }

    // ── B. Shift スパース vs 密: スコア一致 ─────────────────────
    println!();
    println!("━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━");
    println!("[B] Shift IDF² スコア: dense vs sparse recall");
    println!("    dense: popcount(Q & (D<<k)) + trailing_zeros");
    println!("    sparse: postings[g±k] 参照 + decay^k × idf²");
    println!();
    println!("  クエリ               recall   到達(密) 到達(疎)  top-2 dense");
    println!("  ─────────────────────────────────────────────────────────────────");

    for (q_text, label) in queries {
        let gq = gram_set(q_text);
        let qb = vocab.to_docbits(&gq);
        let qs = SparseDocBits::from_dense(&qb.words);

        // 密 shift スコア
        let sd = dense_shift_scores(&qb, &dense, &vocab.idf_sq, MAX_SHIFT, DECAY);
        let top_d = top_ids(&sd, TOP_K);
        let reach_d = sd.iter().filter(|&&s| s > 1e-9).count();

        // 疎 shift スコア
        let sp_raw = inv.query_shift_idf(&qs, &vocab.idf_sq, MAX_SHIFT, DECAY, TOP_K);
        let top_s: Vec<usize> = sp_raw.iter().map(|&(id, _)| id as usize).collect();
        let reach_s = sp_raw.len();

        let rec = recall(&top_d, &top_s);

        let top2: Vec<String> = top_d.iter().take(2)
            .map(|&id| format!("[{:.4}]{}", sd[id], shorten(texts[id], 16)))
            .collect();

        println!("  [{label}] {:<14} {:.0}%    {:>4}文書  {:>4}文書  {}",
            q_text, rec * 100.0, reach_d, reach_s, top2.join(" | "));
    }

    // ── C. 速度比較: Jaccard ────────────────────────────────────
    println!();
    println!("━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━");
    println!("[C] 速度比較 ({REPS}回平均)");
    println!();
    println!("  手法                      µs/回    倍速");
    println!("  ──────────────────────────────────────────");

    let (q_text, _) = queries[0];
    let gq = gram_set(q_text);
    let qb = vocab.to_docbits(&gq);
    let qs = SparseDocBits::from_dense(&qb.words);

    // 密 Jaccard
    let t = Instant::now();
    for _ in 0..REPS {
        let _: Vec<f32> = dense.iter().map(|db| qb.jaccard_idf(db, &vocab.idf_sq)).collect();
    }
    let us_dj = t.elapsed().as_micros() as f64 / REPS as f64;

    // 疎 Jaccard
    let t = Instant::now();
    for _ in 0..REPS {
        let _ = inv.query_jaccard_idf(&qs, &vocab.idf_sq, TOP_K);
    }
    let us_sj = t.elapsed().as_micros() as f64 / REPS as f64;

    // 密 Shift
    let t = Instant::now();
    for _ in 0..REPS {
        let _ = dense_shift_scores(&qb, &dense, &vocab.idf_sq, MAX_SHIFT, DECAY);
    }
    let us_ds = t.elapsed().as_micros() as f64 / REPS as f64;

    // 疎 Shift
    let t = Instant::now();
    for _ in 0..REPS {
        let _ = inv.query_shift_idf(&qs, &vocab.idf_sq, MAX_SHIFT, DECAY, TOP_K);
    }
    let us_ss = t.elapsed().as_micros() as f64 / REPS as f64;

    println!("  密 Jaccard IDF²          {:>7.2}µs   1.0×  (baseline)", us_dj);
    println!("  疎 Jaccard IDF²          {:>7.2}µs  {:>4.0}×", us_sj, us_dj / us_sj.max(0.001));
    println!("  密 Shift K={} decay={}   {:>7.2}µs  {:>4.1}×  (密比)", MAX_SHIFT, DECAY, us_ds, us_ds / us_dj);
    println!("  疎 Shift K={} decay={}   {:>7.2}µs  {:>4.0}×  (密Jaccard比)", MAX_SHIFT, DECAY, us_ss, us_dj / us_ss.max(0.001));
    println!();
    println!("  密Shift vs 疎Shift:  {:.0}×高速化", us_ds / us_ss.max(0.001));

    // ── D. Wikiスケールでの疎Shift外挿 ──────────────────────────
    println!();
    println!("━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━");
    println!("[D] Wikiスケール外挿 (疎Shift K={} decode={})", MAX_SHIFT, DECAY);
    println!();

    let scenarios = [
        ("芥川",        210,       18_499,    125usize),
        ("青空文庫",    15_000,    200_000,   120),
        ("日本語Wiki", 1_400_000, 500_000,   180),
        ("英語Wiki",   6_700_000, 2_000_000, 250),
    ];

    println!("  コーパス        文書数      語彙    密Jaccard   疎Jaccard  疎Shift(K={MAX_SHIFT})  倍速(密J/疎Shift)");
    println!("  ────────────────────────────────────────────────────────────────────────────────");

    for (name, n_docs, vocab_sz, avg_g) in scenarios {
        let e = ScaleSimulator::estimate(n_docs, vocab_sz, avg_g);
        let _avg_df = (n_docs * avg_g) as f64 / vocab_sz as f64;

        // 疎Shiftコスト = Jaccard × (2×max_shift+1)倍のポスティング走査
        let sparse_shift_ms = e.sparse_ms * (2 * MAX_SHIFT + 1) as f64;

        let fmt = |ms: f64| if ms >= 1000.0 { format!("{:.0}s", ms/1000.0) }
                  else if ms >= 1.0 { format!("{:.0}ms", ms) }
                  else { format!("{:.3}ms", ms) };

        println!("  {:<14} {:>9}  {:>8}  {:>11}  {:>10}  {:>14}  {:>8.0}×",
            name, n_docs, vocab_sz,
            fmt(e.dense_ms_actual),
            fmt(e.sparse_ms),
            fmt(sparse_shift_ms),
            e.dense_ms_actual / sparse_shift_ms.max(0.0001));
    }

    // ── E. 数式まとめ ────────────────────────────────────────────
    println!();
    println!("━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━");
    println!("[E] 疎Shift IDF² の数式");
    println!();
    println!("  inter[d] = Σ_{{k=0}}^{{K}} decay^k · Σ_{{g∈Q}} idf²(g) · 1[g±k ∈ D]");
    println!("           = k=0: postings[g] への集計");
    println!("           + k≥1: postings[g-k] + postings[g+k] への集計 × decay^k");
    println!();
    println!("  union[d] = q_norm + doc_norms[d]  (k=0 union の近似)");
    println!("           ≈ 密の union_idf と一致 (k=0成分が支配的)");
    println!();
    println!("  計算量: O(|Q| × (2K+1) × avg_df)  ← N文書数に非依存");
    println!("  メモリ: O(avg_gram × N × 4 bytes)  ← 密比 {:.0}×削減",
        (v as f64 / 64.0 * 8.0) / (125.0 * 4.0));
}
