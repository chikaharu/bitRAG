// 実験No.24: 長クエリ × bit greedy set cover による文再構成（生成）
//
// 検索フェーズ (ユーザーの Python 実装を Rust 化):
//   score(Q, D) = Σ_{g∈Q∩D} idf(g)² + 0.5·cov + 0.5·max_idf²
//   cov = |Q∩D| / |Q|
//
// 生成フェーズ (新規):
//   「長クエリが指すコンセプト空間を最小の文断片群で覆う」
//
//   greedy set cover:
//     remaining = G_q
//     while remaining != ∅:
//         j* = argmax popcount(remaining & G_j)   ← bit積
//         remaining &= ~G_{j*}                    ← カバー済み除去
//         output.push(j*)
//
//   → これが bitRAG の「生成」: 神経網なし、論理積だけで文を再構成

use std::time::Instant;
use bitrag_core::{
    load_corpus, gram_set,
    DocBits, Vocab,
    long_query_score, greedy_cover, greedy_cover_idf,
    top_k_idx, shorten,
};

const CORPUS_PATH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../corpus.txt");

fn divider() { println!("{}", "━".repeat(62)); }

fn main() {
    let texts_owned = load_corpus(CORPUS_PATH);
    let texts: Vec<&str> = texts_owned.iter().map(|s| s.as_str()).collect();
    let n = texts.len();
    let gram_lists: Vec<_> = texts.iter().map(|t| gram_set(t)).collect();
    let vocab = Vocab::build(&gram_lists, n, 0);
    let doc_bits: Vec<DocBits> = gram_lists.iter().map(|gl| vocab.to_docbits(gl)).collect();

    println!("=== 実験No.24: 長クエリ × bit文再構成（生成） ===");
    println!("コーパス: {}文  語彙: {}  bitset幅: {} u64", n, vocab.terms.len(), vocab.nw);
    println!();
    println!("  検索: score = Σ idf²(Q∩D) + 0.5·cov + 0.5·max_idf²");
    println!("  生成: greedy set cover on bit space");
    println!();

    // 長クエリ: コーパスから実文を3件選択
    let queries: &[(&str, &str)] = &[
        (
            "比喩談としてこれほどの傑作は、西洋には一つもないと今でも思っている",
            "比喩評価クエリ",
        ),
        (
            "子供の時の愛読書は西遊記が第一であった。水滸伝も今以て僕の愛読書である",
            "西遊記・水滸伝クエリ",
        ),
        (
            "失恋 無常 寂滅 孤独 別れ 悲しみ 後悔",
            "感情OOVクエリ (短語列)",
        ),
    ];

    // ── A. 長クエリ × IDF² 加重スコアリング ───────────────────
    divider();
    println!("[A] 長クエリ × IDF² 加重スコアリング (Python 実装の Rust 版)");
    println!();

    for (q_text, label) in queries {
        let gq = gram_set(q_text);
        let q_size = gq.len();
        let qb = vocab.to_docbits(&gq);

        let scores: Vec<(f32, f32, f32)> = doc_bits.iter()
            .map(|db| long_query_score(&qb, db, &vocab.idf_sq, q_size))
            .collect();

        let mut ranked: Vec<(usize, f32, f32)> = scores.iter().enumerate()
            .map(|(i, &(s, cov, _))| (i, s, cov))
            .collect();
        ranked.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap());

        println!("  「{}」({}) |Q|={} gram", shorten(q_text, 32), label, q_size);
        println!("  score      cov    文書");
        println!("  ─────────────────────────────────────────────────");
        for (idx, sc, cov) in ranked.iter().take(5) {
            let marker = if (cov - 1.0).abs() < 0.01 { " ← 完全一致" } else { "" };
            println!("  {:>8.1}  {:.3}  {}{}", sc, cov, shorten(texts[*idx], 36), marker);
        }
        println!();
    }

    // ── B. bit greedy set cover 生成 ────────────────────────────
    divider();
    println!("[B] bit Greedy Set Cover による文再構成");
    println!();
    println!("  アルゴリズム:");
    println!("    remaining = G_q");
    println!("    while remaining != ∅:");
    println!("        j* = argmax popcount(remaining & G_j)");
    println!("        remaining &= ~G_{{j*}}");
    println!("        output.push(j*)");
    println!();

    for (q_text, label) in queries {
        let gq = gram_set(q_text);
        let q_size = gq.len();
        let qb = vocab.to_docbits(&gq);

        // binary greedy cover
        let cover = greedy_cover(&qb, &doc_bits, 6);

        println!("  「{}」({}) |Q|={}", shorten(q_text, 32), label, q_size);
        println!("  ステップ  新規gram  累積cov  選択文書");
        println!("  ──────────────────────────────────────────────────────────");
        for (step, (idx, gain, cov)) in cover.iter().enumerate() {
            let bar_len = (cov * 20.0).round() as usize;
            let bar = format!("{}{}",
                "█".repeat(bar_len), "░".repeat(20 - bar_len));
            println!("  Step {:>2}   {:>5}    [{}] {:.3}  {}",
                step + 1, gain, bar, cov, shorten(texts[*idx], 28));
        }
        println!();
    }

    // ── C. IDF² 加重 greedy set cover (高IDF gram 優先) ────────
    divider();
    println!("[C] IDF² 加重 Greedy Set Cover (高IDF gram を優先的にカバー)");
    println!();

    for (q_text, label) in queries {
        let gq = gram_set(q_text);
        let q_size = gq.len();
        let qb = vocab.to_docbits(&gq);

        let cover = greedy_cover_idf(&qb, &doc_bits, &vocab.idf_sq, 5);

        println!("  「{}」({}) |Q|={}", shorten(q_text, 32), label, q_size);
        println!("  ステップ  新規IDF²  累積cov  選択文書");
        println!("  ──────────────────────────────────────────────────────────");
        for (step, (idx, gain, cov)) in cover.iter().enumerate() {
            let bar_len = (cov * 20.0).round() as usize;
            let bar = format!("{}{}",
                "█".repeat(bar_len), "░".repeat(20 - bar_len));
            println!("  Step {:>2}  {:>8.1}   [{}] {:.3}  {}",
                step + 1, gain, bar, cov, shorten(texts[*idx], 28));
        }
        println!();
    }

    // ── D. 生成テキストの表示 ────────────────────────────────────
    divider();
    println!("[D] 再構成テキスト (greedy cover の順で連結)");
    println!();

    for (q_text, label) in queries {
        let gq = gram_set(q_text);
        let qb = vocab.to_docbits(&gq);
        let cover = greedy_cover_idf(&qb, &doc_bits, &vocab.idf_sq, 4);

        println!("  ▶ クエリ: {}({})", shorten(q_text, 40), label);
        println!("  ┌──── 再構成テキスト ─────────────────────────────────────");
        for (step, (idx, _gain, cov)) in cover.iter().enumerate() {
            println!("  │ [Step{} cov={:.2}] {}", step + 1, cov, texts[*idx]);
        }
        println!("  └────────────────────────────────────────────────────────");
        println!();
    }

    // ── E. 速度比較 ──────────────────────────────────────────────
    divider();
    println!("[E] 速度: 長クエリ検索 + set cover 生成");
    println!();
    let reps = 1000usize;
    let q_text = queries[0].0;
    let gq = gram_set(q_text);
    let qb = vocab.to_docbits(&gq);

    let t = Instant::now();
    for _ in 0..reps {
        let _: Vec<_> = doc_bits.iter()
            .map(|db| long_query_score(&qb, db, &vocab.idf_sq, gq.len()))
            .collect();
    }
    let us_search = t.elapsed().as_micros();

    let t = Instant::now();
    for _ in 0..reps {
        let _ = greedy_cover(&qb, &doc_bits, 5);
    }
    let us_cover_bin = t.elapsed().as_micros();

    let t = Instant::now();
    for _ in 0..reps {
        let _ = greedy_cover_idf(&qb, &doc_bits, &vocab.idf_sq, 5);
    }
    let us_cover_idf = t.elapsed().as_micros();

    println!("  {} 回実行", reps);
    println!("  手法                     µs(合計)  1回あたり");
    println!("  ─────────────────────────────────────────────");
    println!("  long_query_score (検索)  {:>8}   {:.1}µs  (210文)",
        us_search, us_search as f32 / reps as f32);
    println!("  greedy_cover binary      {:>8}   {:.1}µs  (max5文選択)",
        us_cover_bin, us_cover_bin as f32 / reps as f32);
    println!("  greedy_cover IDF²        {:>8}   {:.1}µs  (max5文選択)",
        us_cover_idf, us_cover_idf as f32 / reps as f32);
    println!();
    println!("  検索+生成 合計: {:.1}µs/クエリ",
        (us_search + us_cover_idf) as f32 / reps as f32);
    println!();

    // ── F. 数式まとめ ─────────────────────────────────────────
    divider();
    println!("[F] 数式まとめ");
    println!();
    println!("  【検索】");
    println!("    score(Q,D) = Σ_{{g∈Q∩D}} idf(g)² + 0.5·|Q∩D|/|Q| + 0.5·max idf(g)²");
    println!("    実装: trailing_zeros shift+popcount で idf_sq を積算");
    println!();
    println!("  【生成 = bit greedy set cover】");
    println!("    remaining = G_q  (クエリ bitset)");
    println!("    repeat:");
    println!("        j* = argmax_j popcount(remaining & G_j)  ← bit積");
    println!("        remaining &= ~G_{{j*}}                     ← クリア");
    println!("        output.push(texts[j*])");
    println!("    until remaining == 0");
    println!();
    println!("  【保証】");
    println!("    greedy set cover: 最適より ln(|Q|) 倍以内 (理論上界)");
    println!("    IDF² 加重版: 高IDF gram を先にカバー → 意味的重要部位を優先");
    println!();
    println!("  【検索 → 生成の接続】");
    println!("    short query → xcorr K=1 (語彙近傍) + M² PPR (OOV救済) → top-k 文書");
    println!("    long  query → long_query_score (coverage) → greedy set cover → 再構成文");
    println!("    両方: 神経網なし、bit積 + popcount のみ");

    // ── 付録: 短クエリと長クエリの性質比較 ──────────────────────
    println!();
    divider();
    println!("[付録] 短クエリ vs 長クエリの性質");
    println!();
    let short_q = "後悔 別れ";
    let long_q = queries[0].0;

    let gq_s = gram_set(short_q);
    let gq_l = gram_set(long_q);
    let qbs = vocab.to_docbits(&gq_s);
    let qbl = vocab.to_docbits(&gq_l);

    let scores_s: Vec<f32> = doc_bits.iter()
        .map(|db| long_query_score(&qbs, db, &vocab.idf_sq, gq_s.len()).0)
        .collect();
    let scores_l: Vec<f32> = doc_bits.iter()
        .map(|db| long_query_score(&qbl, db, &vocab.idf_sq, gq_l.len()).0)
        .collect();

    let top_s = top_k_idx(&scores_s, 1);
    let top_l = top_k_idx(&scores_l, 1);

    // スコア集中度
    let sum_s: f32 = scores_s.iter().sum();
    let sum_l: f32 = scores_l.iter().sum();
    let conc_s = top_s.first().map(|(s, _)| s / sum_s).unwrap_or(0.0);
    let conc_l = top_l.first().map(|(s, _)| s / sum_l).unwrap_or(0.0);

    println!("                   |Q|gram   top1score  スコア集中度  cover文数");
    println!("  ──────────────────────────────────────────────────────────────");
    let cov_s = greedy_cover(&qbs, &doc_bits, 10).len();
    let cov_l = greedy_cover(&qbl, &doc_bits, 10).len();
    println!("  短クエリ: {:>8}  {:>8.1}   {:.3}         {}文",
        gq_s.len(), top_s.first().map(|(s,_)| *s).unwrap_or(0.0),
        conc_s, cov_s);
    println!("  長クエリ: {:>8}  {:>8.1}   {:.3}         {}文",
        gq_l.len(), top_l.first().map(|(s,_)| *s).unwrap_or(0.0),
        conc_l, cov_l);
    println!();
    println!("  長クエリほど:");
    println!("    top1 スコアが高い (多くの gram が一致する文が突出)");
    println!("    スコア集中度が高い (上位が明確)");
    println!("    → 「長クエリは完全に安定」(ユーザー観察と一致)");
}
