// 実験No.24: 3レベル統合スコアリング
//
// ユーザー定義の統合式:
//
//   s_local  = popcount(A & B)             局所: 完全 gram 一致
//   s_shift  = Σ popcount(A & (B << k))    中距離: 語彙シフト近似一致
//   s_global = M @ v                        長距離: 文書間伝播 (PPR)
//
//   score = s_local + s_shift + s_global
//
// 各レベルの射程:
//   local  → 高精度・低再現  OOV では 0 になる
//   shift  → 中精度・中再現  文字類似 gram が OOV を補う
//   global → 低精度・高再現  M_doc 経由でコーパス全体に伝播

use std::time::Instant;
use bitrag_core::{
    load_corpus, gram_set,
    DocBits, Vocab,
    build_mdoc_idf, row_normalize,
    gini, top_k, shorten, reach_count,
    scorer::{score_three_level, LevelScores},
};

const CORPUS_PATH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../corpus.txt");
const MAX_SHIFT: usize = 2;
const DECAY:     f32   = 0.5;
const PPR_LAMBDA: f32  = 0.20;
const PPR_STEPS:  usize = 30;

fn print_level_row(tag: &str, scores: &[f32], texts: &[&str]) {
    let g = gini(scores);
    let rc = reach_count(scores, 1e-9);
    let tk = top_k(scores, texts, 2);
    let ts: Vec<String> = tk.iter()
        .map(|(s, t)| format!("[{:.4}]{}", s, shorten(t, 20)))
        .collect();
    println!("    {:<12}  Gini={:.3}  到達={:3}  {}", tag, g, rc, ts.join(" | "));
}

fn main() {
    let texts_owned = load_corpus(CORPUS_PATH);
    let texts: Vec<&str> = texts_owned.iter().map(|s| s.as_str()).collect();
    let n = texts.len();
    let gram_lists: Vec<_> = texts.iter().map(|t| gram_set(t)).collect();
    let vocab = Vocab::build(&gram_lists, n, 0);
    let doc_bits: Vec<DocBits> = gram_lists.iter().map(|gl| vocab.to_docbits(gl)).collect();

    // 行正規化済み M_doc (PPR 用)
    let mut m_doc = build_mdoc_idf(&doc_bits, &vocab, n);
    row_normalize(&mut m_doc, n);

    println!("=== 実験No.24: 3レベル統合スコアリング ===");
    println!("コーパス: {}文  語彙: {}  shift K={}  decay={}  PPR λ={}",
        n, vocab.terms.len(), MAX_SHIFT, DECAY, PPR_LAMBDA);
    println!();
    println!("  score = w_l·s_local  +  w_s·s_shift  +  w_g·s_global");
    println!();
    println!("  s_local  = IDF² 完全一致  (k=0 のみ)");
    println!("  s_shift  = Σ_{{k=1}}^{{K}} decay^k · xcorr_idf[k]  (k≥1)");
    println!("  s_global = PPR(v₀=s_local, M_doc, λ={})            (M@v)", PPR_LAMBDA);
    println!();

    let queries: &[(&str, &str)] = &[
        ("失恋 無常 寂滅", "完全OOV"),
        ("失恋 西遊記",    "部分OOV"),
        ("後悔 別れ",      "低OOV"),
    ];

    // ── A. 各レベルの寄与を分解して表示 ─────────────────────────
    println!("━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━");
    println!("[A] 3レベル分解: 各クエリの Gini × 到達数");
    println!();

    for (q_text, label) in queries {
        let gq = gram_set(q_text);
        let qb = vocab.to_docbits(&gq);
        let ls = score_three_level(
            &qb, &doc_bits, &vocab.idf_sq, &m_doc,
            MAX_SHIFT, DECAY, PPR_LAMBDA, PPR_STEPS,
        );
        let (rl, rs, rg) = ls.reach(1e-9);

        println!("  クエリ「{}」({})", q_text, label);
        println!("  レベル        Gini   到達  top-2");
        println!("  ────────────────────────────────────────────────────────────");
        print_level_row("local (k=0)", &ls.local, &texts);
        print_level_row("shift (k≥1)", &ls.shift, &texts);
        print_level_row("global (PPR)", &ls.global, &texts);
        println!();
        println!("    到達数: local={} / shift={} / global={}", rl, rs, rg);
        println!("    → local が 0 の文書を shift が補い、shift が届かない先を global が補う");
        println!();
    }

    // ── B. 重み (w_l, w_s, w_g) グリッド ─────────────────────
    println!("━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━");
    println!("[B] avg Gini (3クエリ) × 重み組み合わせ");
    println!("    (正規化あり: 各レベルを [0,1] に揃えてから合算)");
    println!();

    // 全クエリの LevelScores を事前計算
    let all_ls: Vec<LevelScores> = queries.iter().map(|(q_text, _)| {
        let gq = gram_set(q_text);
        let qb = vocab.to_docbits(&gq);
        score_three_level(
            &qb, &doc_bits, &vocab.idf_sq, &m_doc,
            MAX_SHIFT, DECAY, PPR_LAMBDA, PPR_STEPS,
        )
    }).collect();

    let avg_gini = |w_l: f32, w_s: f32, w_g: f32| -> f32 {
        all_ls.iter().map(|ls| {
            gini(&ls.combine_normalized(w_l, w_s, w_g))
        }).sum::<f32>() / all_ls.len() as f32
    };

    // グリッド探索
    println!("  w_l   w_s   w_g   avg Gini  備考");
    println!("  ──────────────────────────────────────────────────");

    let configs: &[(f32, f32, f32, &str)] = &[
        (1.0, 0.0, 0.0, "local のみ"),
        (0.0, 1.0, 0.0, "shift のみ"),
        (0.0, 0.0, 1.0, "global のみ"),
        (1.0, 1.0, 0.0, "local+shift"),
        (1.0, 0.0, 1.0, "local+global"),
        (0.0, 1.0, 1.0, "shift+global"),
        (1.0, 1.0, 1.0, "全等重み"),
        (2.0, 1.0, 1.0, "local重視"),
        (1.0, 0.5, 2.0, "global重視"),
        (1.0, 1.0, 2.0, "global強め"),
        (2.0, 1.0, 2.0, "local+global"),
    ];

    let mut best = (0.0f32, "", 0.0f32, 0.0f32, 0.0f32);
    for &(wl, ws, wg, note) in configs {
        let g = avg_gini(wl, ws, wg);
        if g > best.0 { best = (g, note, wl, ws, wg); }
        println!("  {:.1}   {:.1}   {:.1}   {:.3}     {}", wl, ws, wg, g, note);
    }
    println!();
    println!("  最高: Gini={:.3}  ({})  w=({:.1},{:.1},{:.1})",
        best.0, best.1, best.2, best.3, best.4);
    println!();

    // ── C. 最良重みでのクエリ結果 ──────────────────────────────
    println!("━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━");
    println!("[C] 最良重みでの検索結果");
    println!("    w_l={:.1}  w_s={:.1}  w_g={:.1}  (正規化後合算)", best.2, best.3, best.4);
    println!();

    for ((q_text, label), ls) in queries.iter().zip(&all_ls) {
        let score = ls.combine_normalized(best.2, best.3, best.4);
        let g = gini(&score);
        let rc = reach_count(&score, 1e-9);
        let tk = top_k(&score, &texts, 3);
        let ts: Vec<String> = tk.iter()
            .map(|(s, t)| format!("[{:.4}]{}", s, shorten(t, 24)))
            .collect();
        println!("  「{}」({})", q_text, label);
        println!("    Gini={:.3}  到達={}  {}", g, rc, ts.join(" | "));
        println!();
    }

    // ── D. 速度計測 ────────────────────────────────────────────
    println!("━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━");
    println!("[D] 速度: 1クエリ × 210文書 × 1000回");
    let reps = 1000usize;
    let (q_text, _) = queries[0];
    let gq = gram_set(q_text);
    let qb = vocab.to_docbits(&gq);

    // local のみ (baseline)
    let t = Instant::now();
    for _ in 0..reps {
        let _: Vec<f32> = doc_bits.iter()
            .map(|db| qb.jaccard_idf(db, &vocab.idf_sq))
            .collect();
    }
    let us_local = t.elapsed().as_micros();

    // 3レベル統合
    let t = Instant::now();
    for _ in 0..reps {
        let _ls = score_three_level(
            &qb, &doc_bits, &vocab.idf_sq, &m_doc,
            MAX_SHIFT, DECAY, PPR_LAMBDA, PPR_STEPS,
        );
    }
    let us_three = t.elapsed().as_micros();

    println!("  手法              µs/回    相対コスト");
    println!("  ────────────────────────────────────────");
    println!("  local のみ        {:.1}µs   1.0x",
        us_local as f32 / reps as f32);
    println!("  3レベル統合       {:.1}µs   {:.1}x",
        us_three as f32 / reps as f32,
        us_three as f64 / us_local.max(1) as f64);
    println!("  (内訳: local+shift ≈ K{}追加パス  global ≈ PPR {} step × n)",
        MAX_SHIFT, PPR_STEPS);
    println!();

    // ── E. 数式まとめ ──────────────────────────────────────────
    println!("━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━");
    println!("[E] 3レベル統合スコアの構造");
    println!();
    println!("  レベル    計算式                                  射程");
    println!("  ──────────────────────────────────────────────────────────────");
    println!("  局所      s_local  = popcount(A & B)              完全一致のみ");
    println!("  中距離    s_shift  = Σ popcount(A & (B << k))     語彙隣接±K");
    println!("  長距離    s_global = M_doc @ v_local              文書グラフ全体");
    println!();
    println!("  最終:  score = w_l·s_local + w_s·s_shift + w_g·s_global");
    println!();
    println!("  各レベルが異なる OOV シナリオを補う:");
    println!("    OOV 全滅:  local=0  → shift が語彙隣接で補う");
    println!("               shift=0  → global が M_doc 伝播で補う");
    println!("    部分OOV:   local が一致文書を種にし global が波及");
    println!("    非OOV:     local が支配的  shift/global は冗長だが無害");
    println!();
    println!("  実装コスト:");
    println!("    local:   O(|Q| × nw)  ≈ 290 u64 AND+scan");
    println!("    shift:   O(K × |Q| × nw)  ≈ K × 290 追加パス");
    println!("    global:  O(PPR_steps × n²)  ≈ 30 × 210² = 1.3M 積和");
}
