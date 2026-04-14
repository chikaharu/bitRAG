// 実験No.23: bit積 × popcount近似 × 相互相関
//
// ユーザー定義の核心式:
//   x & y          → bit 積  (論理積 = gram 集合の積集合)
//   popcount(x&y)  → 近似カウント (交差 gram 数)
//   x << k, x >> k → n-gram ずれ (語彙隣接 gram との近似一致)
//   Σ popcount(A & (B << k)) → 畳み込み (相互相関関数)
//
// 相互相関の定義:
//   xcorr[k] = popcount(A & (B << k))   k = -K..+K
//
// k=0:  完全一致  (標準 Jaccard 分子)
// k>0:  B の gram インデックスを k だけ小さい方向にずらして A と照合
//       → vocab 隣接 gram の「ずれ一致」= 文字的近似
// k<0:  逆方向
//
// 性質:
//   xcorr は A,B 間の bit 積分 (内積の離散版)
//   peak(k=0) / Σ|xcorr[k]| → 一致の"鋭さ"(精度)
//   xcorr[0] = |A ∩ B| (binary) / Σ idf(g)² for g∈A∩B (IDF)

use std::time::Instant;
use bitrag_core::{
    load_corpus, gram_set,
    DocBits, Vocab,
    build_mdoc_shift_idf, row_normalize, ppr,
    gini, top_k, shorten, reach_count,
};

const CORPUS_PATH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../corpus.txt");
const MAX_K: usize = 8;

fn bar(v: f32, max: f32, width: usize) -> String {
    let n = ((v / max) * width as f32).round() as usize;
    format!("{}{}", "█".repeat(n.min(width)), " ".repeat(width - n.min(width)))
}

fn main() {
    let texts_owned = load_corpus(CORPUS_PATH);
    let texts: Vec<&str> = texts_owned.iter().map(|s| s.as_str()).collect();
    let n = texts.len();
    let gram_lists: Vec<_> = texts.iter().map(|t| gram_set(t)).collect();
    let vocab = Vocab::build(&gram_lists, n, 0);
    let doc_bits: Vec<DocBits> = gram_lists.iter().map(|gl| vocab.to_docbits(gl)).collect();

    println!("=== 実験No.23: bit積 × popcount近似 × 相互相関 ===");
    println!("コーパス: {}文  語彙: {}  bitset幅: {} u64", n, vocab.terms.len(), vocab.nw);
    println!();
    println!("  xcorr[k] = popcount(A & (B << k))");
    println!("  score    = Σ_k decay^|k| · xcorr[k]  /  norm");
    println!();

    // ── A. 相互相関関数の可視化 ────────────────────────────────
    println!("━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━");
    println!("[A] xcorr[k] = popcount(A & (B<<k)) の分布");
    println!("    文書ペア別に k ∈ [−{}, +{}] の相互相関を表示", MAX_K, MAX_K);
    println!();

    // 類似ペア: 同じ主題の文書を探す
    let pair_similar = (
        texts.iter().position(|t| t.contains("西遊記") && t.contains("水滸伝")).unwrap_or(0),
        texts.iter().position(|t| t.contains("西遊記") && !t.contains("水滸伝")).unwrap_or(1),
    );
    let pair_dissimilar = (
        texts.iter().position(|t| t.contains("西遊記")).unwrap_or(0),
        texts.iter().position(|t| t.contains("寂滅")).unwrap_or(2),
    );
    let pair_selfmatch = (0, 0);   // 自己相関

    for (label, (i, j)) in [
        ("自己相関   A==B", pair_selfmatch),
        ("類似ペア   (西遊記×西遊記)", pair_similar),
        ("非類似ペア (西遊記×寂滅)", pair_dissimilar),
    ] {
        let xc_bin = doc_bits[i].xcorr(&doc_bits[j], MAX_K);
        let xc_idf = doc_bits[i].xcorr_idf(&doc_bits[j], &vocab.idf_sq, MAX_K);
        let max_bin = xc_bin.iter().map(|(_, v)| *v).max().unwrap_or(1) as f32;
        let max_idf = xc_idf.iter().map(|(_, v)| *v).fold(0.0f32, f32::max);

        println!("  [{label}]");
        println!("  文書A: {}", shorten(texts[i], 44));
        println!("  文書B: {}", shorten(texts[j], 44));
        println!("  k   binary                   IDF²加重");
        println!("  ─────────────────────────────────────────────────────────");
        for ((k, cnt), (_, idf)) in xc_bin.iter().zip(&xc_idf) {
            let is_center = if *k == 0 { "←k=0" } else { "     " };
            println!("  {:+3}  {:>4} {} {:>8.2} {} {}",
                k,
                cnt,
                bar(*cnt as f32, max_bin, 16),
                idf,
                bar(*idf, max_idf.max(1e-6), 16),
                is_center);
        }
        // ピーク集中度: xcorr[0] / Σ xcorr[k]
        let sum_bin: u32 = xc_bin.iter().map(|(_, v)| v).sum();
        let sum_idf: f32 = xc_idf.iter().map(|(_, v)| v).sum();
        let peak_bin = xc_bin.iter().find(|(k, _)| *k == 0).map(|(_, v)| *v).unwrap_or(0);
        let peak_idf = xc_idf.iter().find(|(k, _)| *k == 0).map(|(_, v)| *v).unwrap_or(0.0);
        println!("  peak集中度: binary={:.3}  IDF={:.3}  (1.0=完全鋭鋒、低=肩広)",
            peak_bin as f32 / sum_bin.max(1) as f32,
            peak_idf / sum_idf.max(1e-9));
        println!();
    }

    // ── B. xcorr の数学的性質 ───────────────────────────────────
    println!("━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━");
    println!("[B] xcorr の数学的性質");
    println!();
    println!("  xcorr[0] = popcount(A & B) = |A ∩ B|   (binary)");
    println!("  xcorr[k] = popcount(A & (B << k))       |k|>0: 近似ずれ一致");
    println!();
    println!("  性質1: xcorr[-k] = xcorr の A↔B 交換版の xcorr[k]");
    println!("  性質2: Σ_k xcorr[k] ≤ |A| × (2K+1)    (上界)");
    println!("  性質3: max xcorr[k] = xcorr[0]  iff A,B が稠密かつ隣接 gram 少");
    println!("  性質4: IDF² 加重版は高頻度 gram の「ノイズ」を自動抑圧");
    println!();

    // xcorr[-k] vs xcorr[k] の対称性確認
    let (i, j) = pair_similar;
    let xc_ab = doc_bits[i].xcorr(&doc_bits[j], 3);
    let xc_ba = doc_bits[j].xcorr(&doc_bits[i], 3);
    println!("  対称性確認 (類似ペア, A→B vs B→A):");
    println!("  k     xcorr_AB  xcorr_BA([-k])  対応");
    for (ab, ba) in xc_ab.iter().zip(xc_ba.iter().rev()) {
        println!("  {:+3}   {:>7}   {:>7}         {}",
            ab.0, ab.1, ba.1,
            if ab.1 == ba.1 { "✓ 等しい" } else { "△ 異なる" });
    }
    println!();

    // ── C. decay パラメータと精度のトレードオフ ────────────────
    println!("━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━");
    println!("[C] decay × score の構造");
    println!();
    println!("  score = Σ_k decay^|k| · xcorr_idf[k]  /  union_idf");
    println!();

    let (i, j) = pair_similar;
    let xc_idf = doc_bits[i].xcorr_idf(&doc_bits[j], &vocab.idf_sq, 5);
    // union (k=0)
    let mut union = 0.0f32;
    for w in 0..vocab.nw {
        let base = w * 64;
        let mut bits = doc_bits[i].words[w] | doc_bits[j].words[w];
        while bits != 0 {
            let pos = bits.trailing_zeros() as usize;
            union += vocab.idf_sq[base + pos];
            bits &= bits - 1;
        }
    }
    let xc_f32: Vec<(i32, f32)> = xc_idf.clone();
    println!("  類似ペア (西遊記×西遊記)  union_idf = {:.2}", union);
    println!("  decay   score   k=0寄与率  k≠0追加率");
    println!("  ─────────────────────────────────────────");
    for decay in [1.0f32, 0.7, 0.5, 0.3, 0.1, 0.0] {
        let s = DocBits::xcorr_to_score(&xc_f32, decay, union);
        let s0 = xc_f32.iter().find(|(k, _)| *k == 0).map(|(_, v)| *v).unwrap_or(0.0) / union;
        let extra = s - s0;
        println!("  {:.1}   {:.4}  {:.1}%       {:+.4}",
            decay, s, s0 / s.max(1e-9) * 100.0, extra);
    }
    println!();
    println!("  decay=0.0: xcorr[0] のみ → 完全一致 Jaccard と同値");
    println!("  decay=1.0: 全シフト等重み → 肩広き近似マッチング");
    println!();

    // ── D. xcorr を使った全文書スコアリング速度 ─────────────────
    println!("━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━");
    println!("[D] xcorr_idf を使ったクエリ→全文書スコアリング速度");
    println!();
    let reps = 1000usize;
    let q_text = "後悔 別れ";
    let gq = gram_set(q_text);
    let qb = vocab.to_docbits(&gq);

    // K=0 (標準 IDF)
    let t = Instant::now();
    for _ in 0..reps {
        let _: Vec<f32> = doc_bits.iter()
            .map(|db| qb.jaccard_idf(db, &vocab.idf_sq))
            .collect();
    }
    let us_k0 = t.elapsed().as_micros();

    // xcorr K=3 decay=0.5
    let t = Instant::now();
    for _ in 0..reps {
        let _: Vec<f32> = doc_bits.iter().map(|db| {
            let xc = qb.xcorr_idf(db, &vocab.idf_sq, 3);
            // union
            let mut u = 0.0f32;
            for w in 0..vocab.nw {
                let base = w * 64;
                let mut bits = qb.words[w] | db.words[w];
                while bits != 0 {
                    let pos = bits.trailing_zeros() as usize;
                    u += vocab.idf_sq[base + pos];
                    bits &= bits - 1;
                }
            }
            DocBits::xcorr_to_score(&xc, 0.5, u)
        }).collect();
    }
    let us_k3 = t.elapsed().as_micros();

    // xcorr K=5 decay=0.5
    let t = Instant::now();
    for _ in 0..reps {
        let _: Vec<f32> = doc_bits.iter().map(|db| {
            let xc = qb.xcorr_idf(db, &vocab.idf_sq, 5);
            let mut u = 0.0f32;
            for w in 0..vocab.nw {
                let base = w * 64;
                let mut bits = qb.words[w] | db.words[w];
                while bits != 0 {
                    let pos = bits.trailing_zeros() as usize;
                    u += vocab.idf_sq[base + pos];
                    bits &= bits - 1;
                }
            }
            DocBits::xcorr_to_score(&xc, 0.5, u)
        }).collect();
    }
    let us_k5 = t.elapsed().as_micros();

    println!("  クエリ「{}」→ 210文書スコアリング × {}回", q_text, reps);
    println!("  手法              µs(合計)  1回あたり  K=0比");
    println!("  ────────────────────────────────────────────");
    println!("  IDF K=0 (標準)   {:>8}   {:.1}µs      1.0x", us_k0, us_k0 as f32 / reps as f32);
    println!("  xcorr IDF K=3    {:>8}   {:.1}µs      {:.1}x",
        us_k3, us_k3 as f32 / reps as f32, us_k3 as f64 / us_k0.max(1) as f64);
    println!("  xcorr IDF K=5    {:>8}   {:.1}µs      {:.1}x",
        us_k5, us_k5 as f32 / reps as f32, us_k5 as f64 / us_k0.max(1) as f64);
    println!("  → K=3 は標準の {:.1}x コスト: 1クエリ {:.0}µs",
        us_k3 as f64 / us_k0.max(1) as f64, us_k3 as f32 / reps as f32);
    println!();

    // ── E. OOV クエリへの xcorr 効果 ──────────────────────────
    println!("━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━");
    println!("[E] OOV クエリ × xcorr: K=0,1,2,3 比較");
    println!();

    let queries: &[(&str, &str)] = &[
        ("失恋 無常 寂滅", "完全OOV"),
        ("失恋 西遊記",    "部分OOV"),
        ("後悔 別れ",      "低OOV"),
    ];

    // M_doc (IDF K=0) を行正規化して PPR
    let mut m_doc = build_mdoc_shift_idf(&doc_bits, &vocab, n, 0, 0.5);
    row_normalize(&mut m_doc, n);

    println!("  (M_doc は IDF K=0 で固定。M¹ のみ K を変化させる)");
    println!();

    for (q_text, label) in queries {
        let gq = gram_set(q_text);
        let qb = vocab.to_docbits(&gq);
        let mut u_q = 0.0f32;
        for w in 0..vocab.nw {
            let base = w * 64;
            let mut bits = qb.words[w];
            while bits != 0 {
                let pos = bits.trailing_zeros() as usize;
                u_q += vocab.idf_sq[base + pos];
                bits &= bits - 1;
            }
        }

        println!("  「{}」({})", q_text, label);
        println!("  K    Gini  到達  top-2");
        println!("  ─────────────────────────────────────────────────────────");
        for max_k in [0usize, 1, 2, 3] {
            // v0: xcorr スコア (クエリ→各文書)
            let v0: Vec<f32> = doc_bits.iter().map(|db| {
                let xc = qb.xcorr_idf(db, &vocab.idf_sq, max_k);
                let mut u = u_q;
                for w in 0..vocab.nw {
                    let base = w * 64;
                    let mut bits = db.words[w] & !qb.words[w]; // docのみ
                    while bits != 0 {
                        let pos = bits.trailing_zeros() as usize;
                        u += vocab.idf_sq[base + pos];
                        bits &= bits - 1;
                    }
                }
                DocBits::xcorr_to_score(&xc, 0.5, u)
            }).collect();

            let vf = ppr(&v0, &m_doc, n, 0.20, 30);
            let g = gini(&vf);
            let rc = reach_count(&vf, 1e-9);
            let tk = top_k(&vf, &texts, 2);
            let ts: Vec<String> = tk.iter()
                .map(|(s, t)| format!("[{:.4}]{}", s, shorten(t, 18)))
                .collect();
            println!("  K={}  {:.3}   {:3}  {}", max_k, g, rc, ts.join(" | "));
        }
        println!();
    }

    // ── F. 数式まとめ ──────────────────────────────────────────
    println!("━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━");
    println!("[F] 数式まとめ");
    println!();
    println!("  x & y                    → bit 積 (gram 集合の ∩)");
    println!("  popcount(x & y)          → |A ∩ B| の近似カウント");
    println!("  x << k  / x >> k         → n-gram ずれ (語彙インデックス k シフト)");
    println!("  xcorr[k] = Σ popcount(A & (B<<k))");
    println!("                           → 離散相互相関 (bit 空間の畳み込み)");
    println!();
    println!("  IDF² 加重版:");
    println!("  xcorr_idf[k] = Σ_{{g ∈ A ∩ shift_k(B)}} idf(g)²");
    println!("               → 高IDF gram の近傍一致を重視");
    println!();
    println!("  最終スコア:");
    println!("  score = Σ_k decay^|k| · xcorr_idf[k]  /  union_idf");
    println!("        = 畳み込みスコア  (decay=0 → 完全一致 Jaccard と同値)");
    println!();
    println!("  実装コア:");
    println!("    while bits != 0 {{");
    println!("        pos = bits.trailing_zeros()   // ← bit シフトで LSB 特定");
    println!("        score += idf_sq[base + pos]   // ← popcount 積算");
    println!("        bits &= bits - 1              // ← LSB クリア");
    println!("    }}");
    println!("  → 「論理回路で類似度を積分している」");
}
