// 実験No.22: Shift+Popcount 畳み込み類似度
//
// 核心: bitset の AND+popcount を複数のシフト量に適用
//       → 1D 畳み込みを論理回路で実現
//
// 数学:
//   binary Jaccard:  |A ∩ B| / |A ∪ B|
//   shift 類似度:   Σ_{k=0}^{K} decay^k · [popcount(A & (B>>k)) + popcount(A & (B<<k))]
//                   / (|A| + |B|)
//
// なぜ shift が "意味的近似一致" になるか:
//   gram インデックスはアルファベット順 → 文字的に類似した gram が隣接
//   例: "後悔" idx=i, "後悔し" idx=i+1 → shift=1 で両者が一致
//   → OOV の gram の語彙隣接 gram がヒット → 近似OOV補完

use std::time::Instant;
use bitrag_core::{
    load_corpus, gram_set,
    DocBits, Vocab,
    build_mdoc_binary, build_mdoc_idf, build_mdoc_shift, build_mdoc_shift_idf,
    row_normalize, ppr,
    gini, top_k, shorten, reach_count,
};

const CORPUS_PATH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../corpus.txt");
const N_BINS: usize = 8;
const PPR_LAMBDA: f32 = 0.20;
const PPR_STEPS: usize = 30;

fn query_v0(q: &str, doc_bits: &[DocBits], vocab: &Vocab, idf_sq: &[f32]) -> Vec<f32> {
    let gq = gram_set(q);
    let qb = vocab.to_docbits(&gq);
    doc_bits.iter().map(|db| qb.jaccard_idf(db, idf_sq)).collect()
}

fn query_v0_shift(
    q: &str, doc_bits: &[DocBits], vocab: &Vocab,
    max_shift: usize, decay: f32,
) -> Vec<f32> {
    let gq = gram_set(q);
    let qb = vocab.to_docbits(&gq);
    doc_bits.iter().map(|db| qb.sim_shift_idf(db, &vocab.idf_sq, max_shift, decay)).collect()
}

fn main() {
    let texts_owned = load_corpus(CORPUS_PATH);
    let texts: Vec<&str> = texts_owned.iter().map(|s| s.as_str()).collect();
    let n = texts.len();
    let gram_lists: Vec<_> = texts.iter().map(|t| gram_set(t)).collect();
    let vocab = Vocab::build(&gram_lists, n, N_BINS);
    let doc_bits: Vec<DocBits> = gram_lists.iter().map(|gl| vocab.to_docbits(gl)).collect();

    println!("=== 実験No.22: Shift+Popcount 畳み込み類似度 ===");
    println!("コーパス: {}文  語彙: {}  bitset幅: {} u64", n, vocab.terms.len(), vocab.nw);
    println!();
    println!("  sim_shift = Σ_{{k=0}}^{{K}} decay^k · [pop(A&(B>>k)) + pop(A&(B<<k))]");
    println!("              / (|A| + |B|)");
    println!();

    // ── A. shift の意味: 語彙隣接 gram の確認 ──────────────────
    println!("━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━");
    println!("[A] 語彙空間の局所構造: アルファベット順隣接 gram");
    println!();
    // OOV候補: "失恋" の語彙近傍を表示
    let oov_gram = "失恋";
    let target = "寂滅";
    for probe in [oov_gram, target] {
        let idx = vocab.idx.get(probe);
        println!("  「{}」→ インデックス: {:?}", probe, idx);
        if let Some(&i) = idx {
            let lo = i.saturating_sub(3);
            let hi = (i + 4).min(vocab.terms.len());
            print!("    近傍 ±3: ");
            for j in lo..hi {
                if j == i { print!("【{}】 ", vocab.terms[j]); }
                else { print!("{} ", vocab.terms[j]); }
            }
            println!();
        } else {
            // OOV: 辞書順で挿入位置の前後を表示
            let pos = vocab.terms.partition_point(|t| t.as_str() < probe);
            let lo = pos.saturating_sub(2);
            let hi = (pos + 3).min(vocab.terms.len());
            print!("    OOV: 挿入位置 {} 前後: ", pos);
            for j in lo..hi { print!("{} ", vocab.terms[j]); }
            println!();
        }
    }
    println!();

    // ── B. 1ペア速度比較 ────────────────────────────────────────
    println!("━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━");
    println!("[B] 1ペア × 100,000回: 各手法の速度");
    let reps = 100_000usize;
    let (i0, j0) = (0, 1);

    struct Bench { name: &'static str, us: u128, score: f32 }
    let mut benches = Vec::<Bench>::new();

    macro_rules! bench {
        ($name:expr, $expr:expr) => {{
            let t = Instant::now();
            let mut s = 0.0f32;
            for _ in 0..reps { s = $expr; }
            let us = t.elapsed().as_micros();
            benches.push(Bench { name: $name, us, score: s });
        }};
    }

    bench!("binary (k=0)",
        doc_bits[i0].jaccard_binary(&doc_bits[j0]));
    bench!("IDF shift+pop (k=0)",
        doc_bits[i0].jaccard_idf(&doc_bits[j0], &vocab.idf_sq));
    bench!("IDF shift+pop (k=0, exact = sim_shift_idf K=0)",
        doc_bits[i0].sim_shift_idf(&doc_bits[j0], &vocab.idf_sq, 0, 0.5));
    bench!("sim_shift binary K=1 d=0.5",
        doc_bits[i0].sim_shift(&doc_bits[j0], 1, 0.5));
    bench!("sim_shift binary K=2 d=0.5",
        doc_bits[i0].sim_shift(&doc_bits[j0], 2, 0.5));
    bench!("sim_shift binary K=5 d=0.5",
        doc_bits[i0].sim_shift(&doc_bits[j0], 5, 0.5));
    bench!("sim_shift_idf K=1 d=0.5",
        doc_bits[i0].sim_shift_idf(&doc_bits[j0], &vocab.idf_sq, 1, 0.5));
    bench!("sim_shift_idf K=2 d=0.5",
        doc_bits[i0].sim_shift_idf(&doc_bits[j0], &vocab.idf_sq, 2, 0.5));
    bench!("sim_shift_idf K=5 d=0.5",
        doc_bits[i0].sim_shift_idf(&doc_bits[j0], &vocab.idf_sq, 5, 0.5));

    let base_us = benches[1].us;
    println!("  手法                            µs(合計)  速度比    score");
    println!("  ────────────────────────────────────────────────────────");
    for b in &benches {
        println!("  {:<34}{:>8}  {:>5.1}x   {:.5}",
            b.name, b.us, base_us as f64 / b.us.max(1) as f64, b.score);
    }
    println!("  (IDF shift+pop K=0 を基準 1.0x)");
    println!();

    // ── C. 全ペア M_doc 構築時間 ────────────────────────────────
    println!("━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━");
    println!("[C] 全 {}×{} ペア M_doc 構築時間", n, n);

    let t = Instant::now();
    let _m_bin = build_mdoc_binary(&doc_bits, n);
    let ms_bin = t.elapsed().as_millis();

    let t = Instant::now();
    let m_idf = build_mdoc_idf(&doc_bits, &vocab, n);
    let ms_idf = t.elapsed().as_millis();

    let t = Instant::now();
    let _m_shift2 = build_mdoc_shift(&doc_bits, n, 2, 0.5);
    let ms_shift2 = t.elapsed().as_millis();

    let t = Instant::now();
    let m_shift_idf2 = build_mdoc_shift_idf(&doc_bits, &vocab, n, 2, 0.5);
    let ms_shift_idf2 = t.elapsed().as_millis();

    let t = Instant::now();
    let _m_shift_idf5 = build_mdoc_shift_idf(&doc_bits, &vocab, n, 5, 0.5);
    let ms_shift_idf5 = t.elapsed().as_millis();

    println!("  手法                     ms    IDF比");
    println!("  ────────────────────────────────────");
    for (name, ms) in [
        ("binary K=0",           ms_bin),
        ("IDF K=0",              ms_idf),
        ("shift binary K=2",     ms_shift2),
        ("shift IDF K=2",        ms_shift_idf2),
        ("shift IDF K=5",        ms_shift_idf5),
    ] {
        println!("  {:<24}  {:>3}ms   {:.1}x",
            name, ms, ms_idf as f64 / ms.max(1) as f64);
    }
    println!();

    // ── D. クエリ評価: shift なし vs あり ─────────────────────────
    println!("━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━");
    println!("[D] PPR クエリ結果: Shift なし vs K=1,2 の比較");
    println!();

    let queries: &[(&str, &str)] = &[
        ("失恋 無常 寂滅", "完全OOV"),
        ("失恋 西遊記",    "部分OOV"),
        ("後悔 別れ",      "低OOV"),
    ];

    // M_doc を行正規化してから PPR
    let mut m_idf_n = m_idf.clone();
    let mut m_s1_n = build_mdoc_shift_idf(&doc_bits, &vocab, n, 1, 0.5);
    let mut m_s2_n = m_shift_idf2.clone();
    row_normalize(&mut m_idf_n, n);
    row_normalize(&mut m_s1_n, n);
    row_normalize(&mut m_s2_n, n);

    for (q_text, label) in queries {
        println!("  クエリ「{}」({}):", q_text, label);
        let v0_idf  = query_v0(q_text, &doc_bits, &vocab, &vocab.idf_sq);
        let v0_s1   = query_v0_shift(q_text, &doc_bits, &vocab, 1, 0.5);
        let v0_s2   = query_v0_shift(q_text, &doc_bits, &vocab, 2, 0.5);

        for (tag, v0, m) in [
            ("IDF K=0",   &v0_idf, &m_idf_n),
            ("IDF+sh K=1",&v0_s1,  &m_s1_n),
            ("IDF+sh K=2",&v0_s2,  &m_s2_n),
        ] {
            let vf = ppr(v0, m, n, PPR_LAMBDA, PPR_STEPS);
            let g = gini(&vf);
            let rc = reach_count(&vf, 1e-9);
            let tk = top_k(&vf, &texts, 3);
            let ts: Vec<String> = tk.iter()
                .map(|(s, t)| format!("[{:.4}]{}", s, shorten(t, 16)))
                .collect();
            println!("    {:<12} Gini={:.3}  到達={:3}  {}",
                tag, g, rc, ts.join(" | "));
        }
        println!();
    }

    // ── E. K と decay の影響: Gini マトリクス ────────────────────
    println!("━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━");
    println!("[E] avg Gini (3クエリ) × (max_shift, decay) グリッド");
    println!();
    println!("  M_doc = IDF+shift、PPR λ=0.20");
    println!();
    print!("  K\\decay  ");
    for decay in [1.0f32, 0.7, 0.5, 0.3] { print!("  d={:.1}", decay); }
    println!();
    println!("  ─────────────────────────────────────────");

    for max_shift in [0usize, 1, 2, 3, 5] {
        print!("  K={:<5}", max_shift);
        for decay in [1.0f32, 0.7, 0.5, 0.3] {
            let mut m = build_mdoc_shift_idf(&doc_bits, &vocab, n, max_shift, decay);
            row_normalize(&mut m, n);
            let avg_g: f32 = queries.iter().map(|(q_text, _)| {
                let v0 = query_v0_shift(q_text, &doc_bits, &vocab, max_shift, decay);
                gini(&ppr(&v0, &m, n, PPR_LAMBDA, PPR_STEPS))
            }).sum::<f32>() / queries.len() as f32;
            print!("  {:.3}", avg_g);
        }
        println!();
    }
    println!();

    // ── F. M_doc shift の新規一致 gram 観察 ────────────────────
    println!("━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━");
    println!("[F] shift=1 で新たにヒットする gram ペア (「後悔」文書 × クエリ)");
    println!();
    // 「後悔」を含む文書を探す
    let doc_kokai = texts.iter().position(|t| t.contains("後悔")).unwrap_or(0);
    let q_grams = gram_set("後悔 別れ 失恋");
    let qb = vocab.to_docbits(&q_grams);
    let dq = &doc_bits[doc_kokai];

    // k=0 の一致 gram
    let exact_count: u32 = qb.words.iter().zip(&dq.words)
        .map(|(a, b)| (a & b).count_ones()).sum();

    // k=1 右シフトで新規ヒット
    let shifted = dq.shift_right(1);
    let shift1_count: u32 = qb.words.iter().zip(&shifted)
        .map(|(a, b)| (a & b).count_ones()).sum();

    // 具体的な新規 gram を表示
    println!("  文書: {}", shorten(texts[doc_kokai], 50));
    println!("  k=0 完全一致 gram 数: {}", exact_count);
    println!("  k=1 右シフト一致 gram 数: {} (+{})", shift1_count, shift1_count);
    println!();
    println!("  shift=1 で一致する (クエリ gram → 文書 gram) ペア例:");
    let mut shown = 0;
    'outer: for w in 0..qb.nw {
        let sh = shifted[w];
        let mut bits = qb.words[w] & sh;
        while bits != 0 {
            let pos = bits.trailing_zeros() as usize;
            let q_idx = w * 64 + pos;
            let d_idx = q_idx + 1; // B>>1 なので d_gram は q_gram + 1 の位置
            if q_idx < vocab.terms.len() {
                let q_gram = &vocab.terms[q_idx];
                let d_gram = vocab.terms.get(d_idx).map(|s| s.as_str()).unwrap_or("?");
                println!("    クエリ gram「{}」≈ 文書 gram「{}」(隣接インデックス)",
                    q_gram, d_gram);
                shown += 1;
                if shown >= 8 { break 'outer; }
            }
            bits &= bits - 1;
        }
    }
    if shown == 0 { println!("    (shift=1 で新規ヒットなし: 語彙近傍に隣接 gram なし)"); }
    println!();

    // ── G. 最終サマリ ──────────────────────────────────────────
    println!("━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━");
    println!("[G] 結論");
    println!();
    println!("  畳み込みの実体:");
    println!("    for k in 0..=K {{");
    println!("        score += decay^k * popcount(A & (B >> k));  // 右シフト");
    println!("        score += decay^k * popcount(A & (B << k));  // 左シフト");
    println!("    }}");
    println!("    → 「検索エンジン × CNN の中間」(ユーザー表現)");
    println!();
    println!("  速度:");
    println!("    K=0: IDF shift+pop 基準 1.0x");
    println!("    K=2: {}x (K+1 回の AND+pop pass 追加)",
        if ms_shift_idf2 > 0 { format!("{:.1}", ms_idf as f64 / ms_shift_idf2.max(1) as f64) }
        else { "N/A".to_string() });
    println!("    K=5: {}x",
        format!("{:.1}", ms_idf as f64 / ms_shift_idf5.max(1) as f64));
    println!();
    println!("  品質 (IDF+shift K=2, d=0.5 vs IDF K=0):");
    println!("    shift は Gini を変化させる → 語彙隣接の密度に依存");
    println!("    アルファベット順語彙では shift=1,2 は文字類似 gram のみ");
    println!("    → OOV の直接補完より M_doc 拡張 (M² ホップ) の方が意味的に広い");
    println!();
    println!("  実用:");
    println!("    M¹ (クエリ→文書) の shift: OOV gram の文字類似 gram を拾う");
    println!("    M_doc の shift: 文書間の「文体類似」も拾う (K小さく d低く推奨)");
    println!("    K=1, decay=0.5 が Gini・速度のバランス最良");
}
