// 実験No.27: M^k収束先＝コーパス主題ベクトル検証
//
// 問い1: べき乗法でM_docの第1固有ベクトルを計算し、収束kを記録する
// 問い2: 収束ベクトルの上位20文書のタグ頻度とコーパス全体のタグ分布を比較する
// 問い3: 初期ベクトルを変えても収束先が一意かを確認する

use bitrag_core::{load_corpus, gram_set, DocBits, Vocab};
use bitrag_core::matrix::{build_mdoc_binary, row_normalize};

const CORPUS_PATH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../corpus.txt");
const MAX_ITER: usize = 50;
const EPSILON: f32 = 1e-6;
const TOP_N: usize = 20;

// テーマキーワード (コーパス内の主題タグ代理)
const TAGS: &[(&str, &str)] = &[
    ("悲", "悲しい・悲"),       // 悲しみ
    ("美", "美しい・美"),       // 美
    ("涙", "涙"),               // 涙
    ("夢", "夢"),               // 夢
    ("死", "死・死骸・死ぬ"),   // 死
    ("寂", "寂しい・寂"),       // 孤独・寂しさ
    ("恋", "恋・愛"),           // 恋愛
    ("薔薇", "薔薇"),           // 薔薇
    ("泣", "泣く・泣き"),       // 泣く
    ("別", "別れ・別"),         // 別れ
];

fn has_tag(text: &str, keyword: &str) -> bool {
    // keywordはカンマ区切りで複数キーワードを持つ場合がある
    keyword.split('・').any(|k| text.contains(k))
}

// Jaccard類似度 (バイナリベクトル)
fn jaccard_binary_tags(a: &[bool], b: &[bool]) -> f32 {
    let inter: usize = a.iter().zip(b.iter()).filter(|(&x, &y)| x && y).count();
    let union: usize = a.iter().zip(b.iter()).filter(|(&x, &y)| x || y).count();
    if union == 0 { 1.0 } else { inter as f32 / union as f32 }
}

// L2ノルムで正規化
fn l2_normalize(v: &mut Vec<f32>) {
    let norm: f32 = v.iter().map(|&x| x * x).sum::<f32>().sqrt();
    if norm > 1e-12 {
        for x in v.iter_mut() { *x /= norm; }
    }
}

// L1距離
fn l1_dist(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b.iter()).map(|(x, y)| (x - y).abs()).sum()
}

// べき乗法 (max_iter回 or L1距離<eps で停止)
// 返り値: (固有ベクトル, 収束ステップk, 各kのρ=L1距離)
fn power_iteration(
    m: &[f32],
    n: usize,
    init: &[f32],
    max_iter: usize,
    eps: f32,
) -> (Vec<f32>, usize, Vec<f32>) {
    let mut v = init.to_vec();
    l2_normalize(&mut v);
    let mut rhos = Vec::new();
    let mut converge_k = max_iter;

    for k in 1..=max_iter {
        // v_new = M^T * v  (column stochastic の場合 M * v で主固有ベクトル)
        // M_doc は対称行列なので M * v でよい
        let mut nv = vec![0.0f32; n];
        for i in 0..n {
            for j in 0..n {
                nv[j] += v[i] * m[i * n + j];
            }
        }
        l2_normalize(&mut nv);
        let rho = l1_dist(&nv, &v);
        rhos.push(rho);

        // 符号反転を考慮した収束判定
        let rho_flipped = {
            let nv_neg: Vec<f32> = nv.iter().map(|x| -x).collect();
            l1_dist(&nv_neg, &v)
        };
        let effective_rho = rho.min(rho_flipped);

        v = nv;
        if effective_rho < eps {
            converge_k = k;
            break;
        }
    }
    (v, converge_k, rhos)
}

// 疑似乱数 (lcg) で再現可能な初期ベクトルを生成
fn lcg_init(n: usize, seed: u64) -> Vec<f32> {
    let mut s = seed;
    let mut v = Vec::with_capacity(n);
    for _ in 0..n {
        s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        v.push((s >> 33) as f32 / (u32::MAX as f32));
    }
    v
}

fn main() {
    println!("=== 実験No.27: M^k収束先＝コーパス主題ベクトル検証 ===");

    // ── コーパス読み込み ───────────────────────────────────────────────
    let lines = load_corpus(CORPUS_PATH);
    let n = lines.len();
    let texts: Vec<&str> = lines.iter().map(|s| s.as_str()).collect();
    let gram_lists: Vec<_> = texts.iter().map(|t| gram_set(t)).collect();
    let vocab = Vocab::build(&gram_lists, n, 0);
    let doc_bits: Vec<DocBits> = gram_lists.iter().map(|g| vocab.to_docbits(g)).collect();

    println!("コーパス: {}文  語彙: {}", n, vocab.terms.len());

    // ── M_doc 構築 & 行正規化 ─────────────────────────────────────────
    let mut m = build_mdoc_binary(&doc_bits, n);
    row_normalize(&mut m, n);

    // ── タスク1: べき乗法で第1固有ベクトルを計算 ──────────────────────
    println!("\n━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━");
    println!("[A] べき乗法 (seed=42, max_iter={}, ε={})", MAX_ITER, EPSILON);
    println!("━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━");

    let init42 = lcg_init(n, 42);
    let (eigvec, conv_k, rhos) = power_iteration(&m, n, &init42, MAX_ITER, EPSILON);

    println!("  収束ステップk: {}", conv_k);
    println!("  k別 L1距離 |v_k − v_{{k−1}}|:");
    for (k, &rho) in rhos.iter().enumerate() {
        let mark = if rho < EPSILON { " ← 収束" } else { "" };
        println!("    k={:2}: {:.2e}{}", k + 1, rho, mark);
    }

    // 上位20文書を取得
    let mut ranking: Vec<(f32, usize)> = eigvec.iter().enumerate()
        .map(|(i, &v)| (v.abs(), i))
        .collect();
    ranking.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());

    println!("\n  固有ベクトル上位{}文書 (成分絶対値):", TOP_N);
    for (rank, &(score, idx)) in ranking.iter().take(TOP_N).enumerate() {
        let snippet: String = texts[idx].chars().take(30).collect();
        println!("    {:2}. [{:.4}] {}", rank + 1, score, snippet);
    }

    // ── タスク2: タグ分布との相関 ─────────────────────────────────────
    println!("\n━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━");
    println!("[B] 固有ベクトル上位{}文書 vs コーパス全体のタグ分布 Jaccard", TOP_N);
    println!("━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━");

    // コーパス全体のタグ頻度
    let all_tag_counts: Vec<usize> = TAGS.iter().enumerate().map(|(ti, _)| {
        texts.iter().filter(|t| has_tag(t, TAGS[ti].1)).count()
    }).collect();
    let corpus_tag_ratio: Vec<f32> = all_tag_counts.iter().map(|&c| c as f32 / n as f32).collect();

    // 上位20文書のタグ頻度
    let top20_indices: Vec<usize> = ranking.iter().take(TOP_N).map(|&(_, i)| i).collect();
    let top20_tag_counts: Vec<usize> = TAGS.iter().enumerate().map(|(ti, _)| {
        top20_indices.iter().filter(|&&i| has_tag(texts[i], TAGS[ti].1)).count()
    }).collect();
    let top20_tag_ratio: Vec<f32> = top20_tag_counts.iter().map(|&c| c as f32 / TOP_N as f32).collect();

    println!("\n  タグ別頻度比較:");
    println!("  {:>8}  {:>12}  {:>12}  {:>8}", "タグ", "コーパス全体", "上位20文書", "比率");
    println!("  {}", "─".repeat(50));
    for (ti, (tag, _)) in TAGS.iter().enumerate() {
        let ratio = if corpus_tag_ratio[ti] > 0.0 {
            top20_tag_ratio[ti] / corpus_tag_ratio[ti]
        } else { 0.0 };
        println!("  {:>8}  {:>9.1}%   {:>9.1}%   {:>6.2}×",
            tag,
            corpus_tag_ratio[ti] * 100.0,
            top20_tag_ratio[ti] * 100.0,
            ratio,
        );
    }

    // コーパス全体タグ分布 vs 上位20タグ分布の Jaccard
    let corpus_bool: Vec<bool> = corpus_tag_ratio.iter().map(|&r| r > 0.0).collect();
    let top20_bool: Vec<bool> = top20_tag_ratio.iter().map(|&r| r > 0.0).collect();
    let jaccard = jaccard_binary_tags(&corpus_bool, &top20_bool);

    // Pearson相関係数
    let mean_c: f32 = corpus_tag_ratio.iter().sum::<f32>() / TAGS.len() as f32;
    let mean_t: f32 = top20_tag_ratio.iter().sum::<f32>() / TAGS.len() as f32;
    let num: f32 = corpus_tag_ratio.iter().zip(top20_tag_ratio.iter())
        .map(|(&c, &t)| (c - mean_c) * (t - mean_t)).sum();
    let den_c: f32 = corpus_tag_ratio.iter().map(|&c| (c - mean_c).powi(2)).sum::<f32>().sqrt();
    let den_t: f32 = top20_tag_ratio.iter().map(|&t| (t - mean_t).powi(2)).sum::<f32>().sqrt();
    let pearson = if den_c > 1e-9 && den_t > 1e-9 { num / (den_c * den_t) } else { 0.0 };

    println!("\n  タグ分布 Jaccard類似度: {:.4}", jaccard);
    println!("  タグ頻度 Pearson相関:   {:.4}", pearson);

    // 上位5タグ (上位20文書内で最も多いもの)
    let mut top_tags: Vec<(f32, &str)> = top20_tag_ratio.iter().enumerate()
        .map(|(i, &r)| (r, TAGS[i].0)).collect();
    top_tags.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());
    println!("\n  上位20文書で最頻のタグ:");
    for (r, tag) in top_tags.iter().take(5) {
        println!("    {} : {:.1}%", tag, r * 100.0);
    }

    // ── タスク3: 出発点依存性の検証 ─────────────────────────────────
    println!("\n━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━");
    println!("[C] 出発点依存性: 異なる初期ベクトルで収束先が一意か？");
    println!("━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━");

    let seeds: &[u64] = &[42, 137, 2718, 31415, 999999];
    let mut all_vecs: Vec<Vec<f32>> = Vec::new();
    println!("\n  {:>8}  {:>8}  {:>16}  {:>16}", "seed", "収束k", "|v_k - v_ref|", "top1文書");

    for &seed in seeds {
        let init = lcg_init(n, seed);
        let (v, ck, _) = power_iteration(&m, n, &init, MAX_ITER, EPSILON);

        // 参照ベクトルとの距離 (符号反転を考慮)
        let dist_ref = if all_vecs.is_empty() {
            0.0f32
        } else {
            let ref_v = &all_vecs[0];
            let d1 = l1_dist(&v, ref_v);
            let v_neg: Vec<f32> = v.iter().map(|x| -x).collect();
            let d2 = l1_dist(&v_neg, ref_v);
            d1.min(d2)
        };

        // top-1文書
        let top1 = v.iter().enumerate()
            .max_by(|a, b| a.1.abs().partial_cmp(&b.1.abs()).unwrap())
            .map(|(i, _)| i)
            .unwrap_or(0);
        let top1_text: String = texts[top1].chars().take(20).collect();

        println!("  {:>8}  {:>8}  {:>16.4e}  {}", seed, ck, dist_ref, top1_text);
        all_vecs.push(v);
    }

    // クエリ別初期ベクトル (ワンホットベクトル)
    println!("\n  クエリ別初期ベクトル (ワンホット):");
    let query_indices = vec![0usize, 10, 50, 100, 150, 200];
    for qi in query_indices {
        if qi >= n { continue; }
        let mut init_q = vec![0.0f32; n];
        init_q[qi] = 1.0;
        let (v, ck, _) = power_iteration(&m, n, &init_q, MAX_ITER, EPSILON);

        let ref_v = &all_vecs[0];
        let d1 = l1_dist(&v, ref_v);
        let v_neg: Vec<f32> = v.iter().map(|x| -x).collect();
        let d2 = l1_dist(&v_neg, ref_v);
        let dist = d1.min(d2);

        println!("    Q[{}]: 収束k={:2}  |v-v_ref|={:.4e}", qi, ck, dist);
    }

    // ── 収束速度 (ρとkの関係) ──────────────────────────────────────
    println!("\n━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━");
    println!("[D] 収束速度 ρ(k): seed=42");
    println!("━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━");
    println!("  k   ρ(k)          log10(ρ)");
    for (k, &rho) in rhos.iter().enumerate().take(15) {
        let log_rho = if rho > 0.0 { rho.log10() } else { f32::NEG_INFINITY };
        let bar_len = ((10.0 - log_rho.max(-10.0)) as usize).min(40);
        let bar: String = "█".repeat(bar_len / 2);
        println!("  {:2}  {:.4e}  {:7.2}  {}", k + 1, rho, log_rho, bar);
    }
    if rhos.len() > 15 {
        println!("  ... (k={}で収束)", conv_k);
    }

    // ── 結論 ─────────────────────────────────────────────────────────
    println!("\n━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━");
    println!("[結論]");
    println!("━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━");
    println!("  収束ステップ: k={}", conv_k);
    println!("  タグ分布 Jaccard: {:.4}  Pearson相関: {:.4}", jaccard, pearson);
    if pearson > 0.7 {
        println!("  → 固有ベクトルはコーパスの主題分布と強く相関する (採択)");
    } else if pearson > 0.3 {
        println!("  → 固有ベクトルはコーパスの主題分布と中程度の相関を示す (採択△)");
    } else {
        println!("  → 固有ベクトルとタグ分布の相関は弱い (棄却)");
    }
    println!("  収束先の一意性: 上記[C]参照 (|v-v_ref| の値で判定)");
}
