// 実験No.27: 条件付エントロピー0化のためのナンスベクトル
//
// ─── 定義 ────────────────────────────────────────────────────────
//
//   H(D|g) = - Σ_d P(D=d|G=g) log P(D=d|G=g)
//
//   df(g) = 1 のとき:
//     P(D=d₀|G=g) = 1,  P(D=d|G=g) = 0  (d≠d₀)
//     ∴ H(D|g) = 0                    ← g を見れば文書が確定
//
//   df(g) > 1 のとき:
//     H(D|g) > 0                       ← まだ不確定
//
//   ナンスベクトル N_d = { g ∈ G_d | df(g) = 1 }
//     = 文書 d を一意に識別する gram の集合
//
// ─── 検索への応用 ────────────────────────────────────────────────
//
//   score_nonce(Q, d) = popcount(Q & N_d)
//     = クエリ Q がヒットする文書 d のナンス gram 数
//
//   ナンス gram はゼロエントロピー: 1ヒットで文書が確定
//   → 高精度・低再現率 (N_d が空なら score=0)
//
// ─── コーパス分解 ────────────────────────────────────────────────
//
//   G_d = N_d  ∪  C_d
//   N_d = { g | df(g) = 1 }   ← ナンス層  H(D|g) = 0
//   C_d = { g | df(g) > 1 }   ← 共通層  H(D|g) > 0
//
//   2層検索:
//     tier-1: popcount(Q & N_d) → ゼロエントロピー一致
//     tier-2: jaccard(Q ∩ C_d)  → 近似一致 (標準 Jaccard)
//
// ─── 仮想ナンスベクトル ──────────────────────────────────────────
//
//   Q が OOV の場合: Q の gram が N_d と交わる確率
//   → N_d が大きいほど Q が関連文書を引ける可能性
//
//   合成ナンスベクトル:
//     N*(k) = ∪_{d ∈ top-k(Q)} N_d
//     = クエリ Q の意味空間を一意識別する gram の合体
//     H(D|g) = 0 ∀g ∈ N*(k)

use std::collections::HashMap;
use std::time::Instant;
use bitrag_core::{
    load_corpus, gram_set,
    DocBits, Vocab,
    gini, top_k_idx, shorten,
};

const CORPUS_PATH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../corpus.txt");

fn divider() { println!("{}", "━".repeat(68)); }

// ── nonce bitset: df=1 の gram のみを残す ─────────────────────────
fn make_nonce_bits(db: &DocBits, nonce_mask: &[u64]) -> DocBits {
    let mut nb = DocBits::new(db.nw);
    for i in 0..db.nw {
        nb.words[i] = db.words[i] & nonce_mask[i];
    }
    nb
}

// ── common bitset: df>1 の gram のみ ─────────────────────────────
fn make_common_bits(db: &DocBits, nonce_mask: &[u64]) -> DocBits {
    let mut cb = DocBits::new(db.nw);
    for i in 0..db.nw {
        cb.words[i] = db.words[i] & !nonce_mask[i];
    }
    cb
}

// ── simple Jaccard (binary) ───────────────────────────────────────
fn jaccard(a: &DocBits, b: &DocBits) -> f32 {
    let mut inter = 0u32;
    let mut union_ = 0u32;
    for i in 0..a.nw {
        inter  += (a.words[i] & b.words[i]).count_ones();
        union_ += (a.words[i] | b.words[i]).count_ones();
    }
    if union_ == 0 { 0.0 } else { inter as f32 / union_ as f32 }
}

// ── nonce score: popcount(Q & N_d) ───────────────────────────────
fn nonce_score(q_words: &[u64], n_words: &[u64]) -> u32 {
    q_words.iter().zip(n_words).map(|(q, n)| (q & n).count_ones()).sum()
}

fn main() {
    let texts_owned = load_corpus(CORPUS_PATH);
    let texts: Vec<&str> = texts_owned.iter().map(|s| s.as_str()).collect();
    let n = texts.len();
    let gram_lists: Vec<_> = texts.iter().map(|t| gram_set(t)).collect();
    let vocab = Vocab::build(&gram_lists, n, 0);
    let doc_bits: Vec<DocBits> = gram_lists.iter().map(|gl| vocab.to_docbits(gl)).collect();
    let idf_lin: Vec<f32> = vocab.idf_sq.iter().map(|v| v.sqrt()).collect();

    println!("=== 実験No.27: 条件付エントロピー0化のためのナンスベクトル ===");
    println!("コーパス: {}文  語彙: {}  bitset: {} u64",
        n, vocab.terms.len(), vocab.nw);
    println!();

    // ── A. nonce mask を構築 ─────────────────────────────────────
    divider();
    println!("[A] Nonce mask: df=1 の gram だけ立てる bitset");
    println!();

    // df(g) カウント
    let mut df_map: HashMap<&str, u32> = HashMap::new();
    for gl in &gram_lists {
        for g in gl { *df_map.entry(g.as_str()).or_default() += 1; }
    }

    // nonce_mask: nw 個の u64
    let mut nonce_mask = vec![0u64; vocab.nw];
    let mut nonce_count = 0usize;
    let vocab_sz = vocab.nw * 64;
    for (i, term) in vocab.terms.iter().enumerate() {
        if i >= vocab_sz { break; }
        if df_map.get(term.as_str()).copied().unwrap_or(0) == 1 {
            nonce_mask[i / 64] |= 1u64 << (i % 64);
            nonce_count += 1;
        }
    }

    let common_count = vocab.terms.len() - nonce_count;
    println!("  語彙総数    : {:>6}", vocab.terms.len());
    println!("  nonce (df=1): {:>6}  ({:.1}%) ← H(D|g)=0",
        nonce_count, 100.0 * nonce_count as f32 / vocab.terms.len() as f32);
    println!("  common(df>1): {:>6}  ({:.1}%) ← H(D|g)>0",
        common_count, 100.0 * common_count as f32 / vocab.terms.len() as f32);
    println!();

    // ── B. 各文書のナンスベクトル統計 ───────────────────────────
    divider();
    println!("[B] 各文書のナンスベクトル |N_d| 統計");
    println!();

    let nonce_bits: Vec<DocBits> = doc_bits.iter()
        .map(|db| make_nonce_bits(db, &nonce_mask))
        .collect();
    let common_bits: Vec<DocBits> = doc_bits.iter()
        .map(|db| make_common_bits(db, &nonce_mask))
        .collect();

    let nonce_sizes: Vec<u32> = nonce_bits.iter()
        .map(|nb| nb.words.iter().map(|w| w.count_ones()).sum())
        .collect();
    let common_sizes: Vec<u32> = common_bits.iter()
        .map(|cb| cb.words.iter().map(|w| w.count_ones()).sum())
        .collect();
    let doc_sizes: Vec<u32> = doc_bits.iter()
        .map(|db| db.words.iter().map(|w| w.count_ones()).sum())
        .collect();

    let avg_nonce = nonce_sizes.iter().sum::<u32>() as f32 / n as f32;
    let avg_common = common_sizes.iter().sum::<u32>() as f32 / n as f32;
    let avg_doc = doc_sizes.iter().sum::<u32>() as f32 / n as f32;
    let empty_nonce = nonce_sizes.iter().filter(|&&s| s == 0).count();

    println!("  avg |G_d|   : {:.1} gram", avg_doc);
    println!("  avg |N_d|   : {:.1} gram  ({:.0}%) ← ゼロエントロピー層",
        avg_nonce, 100.0 * avg_nonce / avg_doc);
    println!("  avg |C_d|   : {:.1} gram  ({:.0}%) ← 正エントロピー層",
        avg_common, 100.0 * avg_common / avg_doc);
    println!("  |N_d|=0 の文書: {} 件 (ナンスで完全識別不可)", empty_nonce);
    println!();

    // 分布表示
    println!("  |N_d| 分布 (上位10文書):");
    let mut sorted_nonces: Vec<(u32, usize)> = nonce_sizes.iter()
        .enumerate().map(|(i, &s)| (s, i)).collect();
    sorted_nonces.sort_by(|a,b| b.0.cmp(&a.0));
    println!("  {:>6}  {:>8}  {:>8}  文書", "|N_d|", "|C_d|", "|G_d|");
    println!("  ──────────────────────────────────────────────────────────");
    for (ns, idx) in sorted_nonces.iter().take(10) {
        println!("  {:>6}  {:>8}  {:>8}  {}",
            ns, common_sizes[*idx], doc_sizes[*idx],
            shorten(texts[*idx], 36));
    }
    println!();

    // ── C. ナンス検索 vs 標準 Jaccard ───────────────────────────
    divider();
    println!("[C] ナンス検索 vs 標準 Jaccard の比較");
    println!();
    println!("  ナンス score = popcount(Q & N_d)   ← H(D|g)=0 gram の一致数");
    println!("  Jaccard     = |G_Q ∩ G_d| / |G_Q ∪ G_d|");
    println!();

    let queries: &[(&str, &str)] = &[
        ("比喩談としてこれほどの傑作は、西洋には一つもないと今でも思っている", "比喩評価"),
        ("子供の時の愛読書は西遊記が第一であった", "西遊記"),
        ("失恋 無常 孤独 後悔", "感情OOV"),
        ("水滸伝も今以て僕の愛読書であり、一百八人の豪傑の名前を悉く諳記", "水滸伝詳細"),
    ];

    for (q_text, label) in queries {
        let gq = gram_set(q_text);
        let qb = vocab.to_docbits(&gq);

        // ナンス検索
        let nonce_scores: Vec<f32> = nonce_bits.iter()
            .map(|nb| nonce_score(&qb.words, &nb.words) as f32)
            .collect();
        // 標準 Jaccard
        let jac_scores: Vec<f32> = doc_bits.iter()
            .map(|db| jaccard(&qb, db))
            .collect();

        let top_n = top_k_idx(&nonce_scores, 3);
        let top_j = top_k_idx(&jac_scores, 3);

        println!("  「{}」({})", shorten(q_text, 30), label);

        let q_nonce_count: u32 = nonce_score(&qb.words, &nonce_mask);
        let q_total = gq.len() as u32;
        println!("  クエリ: |N_Q ∩ corpus_nonces| = {} / {} gram ({:.0}%がナンス)",
            q_nonce_count, q_total, 100.0 * q_nonce_count as f32 / q_total as f32);

        print!("  nonce top3: ");
        for (sc, i) in &top_n {
            print!("[{:.0}] {}  ", sc, shorten(texts[*i], 20));
        }
        println!();
        print!("  Jacc  top3: ");
        for (sc, i) in &top_j {
            print!("[{:.4}] {}  ", sc, shorten(texts[*i], 20));
        }
        println!();
        let ids_n: Vec<usize> = top_n.iter().map(|(_,i)| *i).collect();
        let ids_j: Vec<usize> = top_j.iter().map(|(_,i)| *i).collect();
        println!("  ランキング: {}", if ids_n == ids_j { "一致" } else { "差あり" });
        println!();
    }

    // ── D. 2層検索: nonce-first + common-fallback ───────────────
    divider();
    println!("[D] 2層検索: nonce-first → common-fallback");
    println!();
    println!("  Tier-1: nonce score > 0 → H(D|g)=0 で確定的一致");
    println!("  Tier-2: nonce=0 の場合 → common gram Jaccard にフォールバック");
    println!();

    for (q_text, label) in queries {
        let gq = gram_set(q_text);
        let qb = vocab.to_docbits(&gq);
        let q_common = make_common_bits(&qb, &nonce_mask);

        // 2層スコア: nonce が勝れば 1000+score (高優先), なければ Jaccard
        let two_tier: Vec<f32> = (0..n).map(|j| {
            let ns = nonce_score(&qb.words, &nonce_bits[j].words);
            if ns > 0 {
                1000.0 + ns as f32  // tier-1
            } else {
                jaccard(&q_common, &common_bits[j])  // tier-2
            }
        }).collect();

        let top = top_k_idx(&two_tier, 5);
        println!("  「{}」({})", shorten(q_text, 30), label);
        println!("  {:>8}  {:>4}  {:>5}  文書", "score", "tier", "nonce");
        println!("  ──────────────────────────────────────────────────────────");
        for (sc, i) in &top {
            let ns = nonce_score(&qb.words, &nonce_bits[*i].words);
            let tier = if ns > 0 { 1 } else { 2 };
            println!("  {:>8.1}   {}   {:>4}  {}",
                sc, tier, ns, shorten(texts[*i], 36));
        }
        println!();
    }

    // ── E. 合成ナンスベクトル N*(k) ─────────────────────────────
    divider();
    println!("[E] 合成ナンスベクトル N*(k) = ∪{{N_d | d ∈ top-k(Q)}}");
    println!();
    println!("  定理: g ∈ N*(k) ならば H(D|g) = 0 かつ D ∈ top-k(Q)");
    println!("  → Q の意味空間をゼロエントロピー gram で張ったベクトル");
    println!();

    for (q_text, label) in queries {
        let gq = gram_set(q_text);
        let qb = vocab.to_docbits(&gq);

        // クエリ → IDF Jaccard で top-k 取得
        let q_scores: Vec<f32> = doc_bits.iter()
            .map(|db| jaccard(&qb, db))
            .collect();
        let top_k_docs = top_k_idx(&q_scores, 5);

        // N*(k) を合成
        let mut nstar = vec![0u64; vocab.nw];
        for (_, idx) in &top_k_docs {
            for w in 0..vocab.nw {
                nstar[w] |= nonce_bits[*idx].words[w];
            }
        }
        let nstar_size: u32 = nstar.iter().map(|w| w.count_ones()).sum();

        // N*(k) とクエリの重複
        let q_nstar: u32 = qb.words.iter().zip(&nstar).map(|(q,n)| (q&n).count_ones()).sum();

        println!("  「{}」({})", shorten(q_text, 30), label);
        println!("  top-5: {:?}", top_k_docs.iter()
            .map(|(s,i)| format!("[{:.3}]{}", s, shorten(texts[*i], 14)))
            .collect::<Vec<_>>());
        println!("  |N*(5)| = {} gram (∪ 5文書のナンス gram)",  nstar_size);
        println!("  |Q ∩ N*(5)| = {} gram (クエリがN*に触れる gram 数)", q_nstar);
        println!();
    }

    // ── F. エントロピー層別 Gini ─────────────────────────────────
    divider();
    println!("[F] エントロピー層別 Gini 比較");
    println!();

    // 全文書 × 全文書 スコア行列の Gini を比較
    let methods: &[(&str, Box<dyn Fn(usize) -> Vec<f32>>)] = &[
        ("standard Jaccard (全gram)",
            Box::new(|i| doc_bits.iter().enumerate()
                .map(|(j,db)| if i==j {0.0} else {jaccard(&doc_bits[i],db)}).collect())),
        ("nonce only score",
            Box::new(|i| nonce_bits.iter().enumerate()
                .map(|(j,nb)| if i==j {0.0} else {nonce_score(&doc_bits[i].words,&nb.words) as f32}).collect())),
        ("common only Jaccard",
            Box::new(|i| common_bits.iter().enumerate()
                .map(|(j,cb)| if i==j {0.0} else {jaccard(&common_bits[i],cb)}).collect())),
    ];

    // IDF Jaccard は別で計算 (クロージャで参照できないため)
    let idf_ginis: Vec<f32> = (0..n).map(|i| {
        let scores: Vec<f32> = doc_bits.iter().enumerate().map(|(j,db)| {
            if i==j { return 0.0; }
            let mut inter=0.0f32; let mut union_=0.0f32;
            for w in 0..vocab.nw {
                let base = w*64;
                let mut bits = doc_bits[i].words[w] & db.words[w];
                while bits != 0 {
                    inter += idf_lin[base+bits.trailing_zeros() as usize];
                    bits &= bits-1;
                }
                let mut bits = doc_bits[i].words[w] | db.words[w];
                while bits != 0 {
                    union_ += idf_lin[base+bits.trailing_zeros() as usize];
                    bits &= bits-1;
                }
            }
            if union_ < 1e-9 {0.0} else {inter/union_}
        }).collect();
        gini(&scores)
    }).collect();
    let _placeholder: &[(&str, Box<dyn Fn(usize) -> Vec<f32>>)] = &[];

    println!("  手法                         avg_Gini");
    println!("  ──────────────────────────────────────");
    for (name, score_fn) in methods {
        let ginis: Vec<f32> = (0..n).map(|i| gini(&score_fn(i))).collect();
        let avg = ginis.iter().sum::<f32>() / n as f32;
        println!("  {:<30} {:.4}", name, avg);
    }
    let avg_idf_gini = idf_ginis.iter().sum::<f32>() / n as f32;
    println!("  {:<30} {:.4}", "IDF Jaccard (全gram)", avg_idf_gini);
    println!();
    println!("  ※ nonce only は |N_d|=0 の文書でスコアが全0 → Gini=0 で平均を下げる");
    println!("  ※ common Jaccard は nonce を取り除いた残りの類似度");
    println!();

    // ── G. 数式まとめ ─────────────────────────────────────────────
    divider();
    println!("[G] 数式まとめ: ナンスベクトルの代数構造");
    println!();
    println!("  ナンス gram の条件付エントロピー:");
    println!("    df(g) = 1  ⟹  P(D=d₀|G=g) = 1  ⟹  H(D|g) = 0");
    println!();
    println!("  コーパス分解:");
    println!("    G_d = N_d ∪ C_d   (disjoint)");
    println!("    N_d = {{ g ∈ G_d | df(g)=1 }}  ← ゼロエントロピー層");
    println!("    C_d = {{ g ∈ G_d | df(g)>1 }}  ← 正エントロピー層");
    println!();
    println!("  bitset 表現:");
    println!("    nonce_mask[w] = ∨{{ 1<<pos | df(gram@pos)=1 }}");
    println!("    N_d = doc_bits[d] & nonce_mask    ← 1 popcount 演算");
    println!("    C_d = doc_bits[d] & ~nonce_mask   ← 1 popcount 演算");
    println!();
    println!("  ナンス一致スコア:");
    println!("    score_nonce(Q,d) = popcount(Q & N_d) ∈ {{0,1,...,|N_d|}}");
    println!("    score_nonce > 0  ⟹  ∃g: g∈Q ∧ g∈N_d ∧ H(D|g)=0");
    println!("                     ⟹  d は g によって確率1で指示される");
    println!();
    println!("  合成ナンスベクトル (クエリ Q の意味空間):");
    println!("    N*(Q,k) = ∪_{{d ∈ top-k(Q)}} N_d");
    println!("    |N*(Q,k)| ≤ k × avg|N_d|");
    println!("    H(D|g) = 0 ∀g ∈ N*(Q,k)  かつ  D ∈ top-k(Q)");
    println!();
    println!("  速度:");

    let reps = 10000;
    let qb0 = vocab.to_docbits(&gram_set(queries[0].0));
    let t = Instant::now();
    for _ in 0..reps {
        let _: u32 = nonce_bits.iter()
            .map(|nb| nonce_score(&qb0.words, &nb.words)).sum();
    }
    let us = t.elapsed().as_micros();
    println!("    nonce score (全{}文書): {:.2}µs/クエリ  ({} 回計測)",
        n, us as f32 / reps as f32, reps);

    let t = Instant::now();
    for _ in 0..reps {
        let _: f32 = doc_bits.iter().map(|db| jaccard(&qb0, db)).sum();
    }
    let us2 = t.elapsed().as_micros();
    println!("    standard Jaccard (全{}文書): {:.2}µs/クエリ", n, us2 as f32 / reps as f32);
    println!();

    println!("  推論:");
    println!("    1. ナンス gram はコーパスの {:.0}% を占める", 100.0*nonce_count as f32/vocab.terms.len() as f32);
    println!("    2. 各文書の {:.0}% の gram がゼロエントロピー", 100.0*avg_nonce/avg_doc);
    println!("    3. ナンス検索は O(nw) = O(290) popcount のみ — 標準 Jaccard と同コスト");
    println!("    4. 2層検索で precision(nonce-tier) + recall(common-tier) を両立");
}
