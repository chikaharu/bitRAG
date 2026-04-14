// 実験No.19: L2 正則化付き伝播 (Personalized PageRank)
//
// 問題: 生の M^k は λ₁ > 1 のため発散し、k≥4 でハブ文書が支配する。
// 実験18 の対策: L1 正規化 + mask → ハブ抑制, 意味経路を顕在化
//
// 本実験の対策: L2 正則化付き伝播
//   v_k = (1-λ) · M_doc · v_{k-1} + λ · v₀
//
// これは Personalized PageRank (PPR) / 正則化ラプラシアン と同じ形。
// λ > 0 だとクエリ依存の固定点 v* に収束し、
// ハブ文書への漂流（= グローバル固有ベクトルへの収束）を防ぐ。
//
// 比較:
//   L1 正規化 + mask  (実験18)
//   L2 ノルム正規化 (本実験 A)
//   L2 正則化伝播 λ 掃引 (本実験 B)  ← 主眼

use std::collections::{BTreeSet, HashMap};
use std::fs;

fn ngrams(text: &str, n: usize) -> Vec<String> {
    let ch: Vec<char> = text.chars().collect();
    if ch.len() < n { return vec![]; }
    (0..=ch.len() - n).map(|i| ch[i..i + n].iter().collect()).collect()
}
fn gram_set(text: &str) -> BTreeSet<String> {
    let mut g = BTreeSet::new();
    for n in [2usize, 3, 4] { for x in ngrams(text, n) { g.insert(x); } }
    g
}

struct Bitset { words: Vec<u64> }
impl Bitset {
    fn new(n: usize) -> Self { Self { words: vec![0u64; n] } }
    fn set(&mut self, i: usize) { self.words[i / 64] |= 1u64 << (i % 64); }
    fn jaccard(&self, o: &Self) -> f32 {
        let (mut inter, mut uni) = (0u32, 0u32);
        for (a, b) in self.words.iter().zip(&o.words) {
            inter += (a & b).count_ones();
            uni   += (a | b).count_ones();
        }
        if uni == 0 { 0.0 } else { inter as f32 / uni as f32 }
    }
}

fn propagate(v: &[f32], m: &[f32], n: usize) -> Vec<f32> {
    let mut out = vec![0.0f32; n];
    for i in 0..n {
        if v[i] < 1e-10 { continue; }
        for j in 0..n { out[j] += v[i] * m[i * n + j]; }
    }
    out
}

// Personalized PageRank: v_k = (1-λ)·M·v_{k-1} + λ·v₀
fn ppr_step(v: &[f32], v0: &[f32], m: &[f32], n: usize, lambda: f32) -> Vec<f32> {
    let prop = propagate(v, m, n);
    prop.iter().zip(v0).map(|(p, q)| (1.0 - lambda) * p + lambda * q).collect()
}

fn l1_norm(v: &[f32]) -> f32 { v.iter().map(|x| x.abs()).sum() }
fn l2_norm(v: &[f32]) -> f32 { v.iter().map(|x| x * x).sum::<f32>().sqrt() }
fn normalize_l1(v: &[f32]) -> Vec<f32> {
    let s = l1_norm(v); if s < 1e-12 { return v.to_vec(); }
    v.iter().map(|x| x / s).collect()
}
fn normalize_l2(v: &[f32]) -> Vec<f32> {
    let s = l2_norm(v); if s < 1e-12 { return v.to_vec(); }
    v.iter().map(|x| x / s).collect()
}

fn top5(scores: &[f32], texts: &[&str]) -> Vec<(f32, String)> {
    let mut v: Vec<(f32, usize)> = scores.iter().enumerate()
        .filter(|(_, &s)| s > 1e-9).map(|(i, &s)| (s, i)).collect();
    v.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());
    v.iter().take(5).map(|(s, i)| (*s, texts[*i].chars().take(42).collect())).collect()
}

fn hub_score(m: &[f32], n: usize) -> (f32, f32, usize) {
    // (avg, max, argmax)
    let row_sums: Vec<f32> = (0..n).map(|i| m[i*n..(i+1)*n].iter().sum()).collect();
    let avg = row_sums.iter().sum::<f32>() / n as f32;
    let (imax, &max) = row_sums.iter().enumerate()
        .max_by(|(_, a), (_, b)| a.partial_cmp(b).unwrap()).unwrap();
    (avg, max, imax)
}

fn reached(v: &[f32]) -> usize { v.iter().filter(|&&s| s > 1e-9).count() }

// スコアベクトル間の cosine 類似度 (収束度の代理指標)
fn cosine(a: &[f32], b: &[f32]) -> f32 {
    let dot: f32 = a.iter().zip(b).map(|(x, y)| x * y).sum();
    let na = l2_norm(a); let nb = l2_norm(b);
    if na < 1e-12 || nb < 1e-12 { 0.0 } else { dot / (na * nb) }
}

fn shorten(s: &str, n: usize) -> String { s.chars().take(n).collect() }

fn main() {
    let corpus_path = concat!(env!("CARGO_MANIFEST_DIR"), "/../corpus.txt");
    let raw = fs::read_to_string(corpus_path).expect("corpus.txt");
    let texts: Vec<&str> = raw.lines().filter(|l| !l.is_empty()).collect();
    let n = texts.len();
    let gram_lists: Vec<BTreeSet<String>> = texts.iter().map(|t| gram_set(t)).collect();

    // 語彙 + df
    let mut df_map: HashMap<String, usize> = HashMap::new();
    for gl in &gram_lists { for g in gl { *df_map.entry(g.clone()).or_default() += 1; } }
    let mut vocab: Vec<String> = df_map.keys().cloned().collect();
    vocab.sort();
    let gram_idx: HashMap<String, usize> =
        vocab.iter().enumerate().map(|(i, g)| (g.clone(), i)).collect();
    let nw = (vocab.len() + 63) / 64;

    // doc bitsets (raw)
    let doc_bits: Vec<Bitset> = gram_lists.iter().map(|gl| {
        let mut b = Bitset::new(nw);
        for g in gl { if let Some(&i) = gram_idx.get(g) { b.set(i); } }
        b
    }).collect();

    // M_doc raw
    let mut m_doc_raw = vec![0.0f32; n * n];
    for i in 0..n {
        for j in i..n {
            let s = doc_bits[i].jaccard(&doc_bits[j]);
            m_doc_raw[i * n + j] = s;
            m_doc_raw[j * n + i] = s;
        }
    }

    // M_doc masked (df > 21 = N/10)
    let df_thr = 21usize;
    let doc_bits_masked: Vec<Bitset> = gram_lists.iter().map(|gl| {
        let mut b = Bitset::new(nw);
        for g in gl {
            if *df_map.get(g).unwrap_or(&0) <= df_thr {
                if let Some(&i) = gram_idx.get(g) { b.set(i); }
            }
        }
        b
    }).collect();
    let mut m_doc_mask = vec![0.0f32; n * n];
    for i in 0..n {
        for j in i..n {
            let s = doc_bits_masked[i].jaccard(&doc_bits_masked[j]);
            m_doc_mask[i * n + j] = s;
            m_doc_mask[j * n + i] = s;
        }
    }

    println!("=== 実験No.19: L2 正則化付き伝播 (PPR) ===");
    println!("コーパス: {}文  語彙: {}", n, vocab.len());
    println!();

    // ── A. L1 vs L2 正規化の比較 ───────────────────────────────
    println!("━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━");
    println!("[A] L1 vs L2 正規化: ハブ抑制効果の比較");
    println!("    クエリ: \"失恋 無常 寂滅\" (完全OOV)");
    println!();

    let q_text = "失恋 無常 寂滅";
    let gq = gram_set(q_text);
    let mut qb = Bitset::new(nw);
    for g in &gq { if let Some(&i) = gram_idx.get(g) { qb.set(i); } }
    let m1: Vec<f32> = doc_bits.iter().map(|db| qb.jaccard(db)).collect();

    println!("  k     L1 top-1                                      L2 top-1");
    println!("  ──────────────────────────────────────────────────────────────");
    let mut vl1 = m1.clone();
    let mut vl2 = m1.clone();
    for k in 1..=6 {
        vl1 = normalize_l1(&propagate(&vl1, &m_doc_raw, n));
        vl2 = normalize_l2(&propagate(&vl2, &m_doc_raw, n));
        let t1 = top5(&vl1, &texts);
        let t2 = top5(&vl2, &texts);
        let s1 = t1.first().map(|(s, t)| format!("[{:.4}] {}", s, shorten(t, 22))).unwrap_or_default();
        let s2 = t2.first().map(|(s, t)| format!("[{:.4}] {}", s, shorten(t, 22))).unwrap_or_default();
        println!("  k={}   {:42}  {}", k, s1, s2);
    }
    println!();

    // ── B. PPR λ 掃引 ──────────────────────────────────────────
    println!("━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━");
    println!("[B] PPR v_k = (1-λ)·M_doc·v_{{k-1}} + λ·v₀  (λ 掃引)");
    println!("    M_doc: raw (mask なし)  クエリ: \"失恋 無常 寂滅\"");
    println!();

    let lambdas = [0.0f32, 0.05, 0.10, 0.20, 0.30, 0.50, 0.90];
    for &lambda in &lambdas {
        let v0 = m1.clone();
        let mut v = v0.clone();

        // k=20 まで回して収束を確認
        let mut history: Vec<Vec<f32>> = vec![v.clone()];
        for _ in 0..20 {
            v = ppr_step(&v, &v0, &m_doc_raw, n, lambda);
            history.push(v.clone());
        }

        // 収束: cos(v_k, v_{k+1}) が 0.999 を超えたホップ
        let converge_k = history.windows(2).position(|w| cosine(&w[0], &w[1]) > 0.9999)
            .map(|i| i + 1).unwrap_or(99);

        let top = top5(&history[converge_k.min(20)], &texts);
        let reach = reached(&history[converge_k.min(20)]);
        let top3_str: Vec<String> = top.iter().take(3)
            .map(|(s, t)| format!("[{:.3}] {}", s, shorten(t, 18))).collect();

        println!("  λ={:.2}  収束k={:>2}  到達={:3}  固定点top-3:", lambda, converge_k, reach);
        for s in &top3_str { println!("         {}", s); }
        println!();
    }

    // ── C. PPR vs mask+L1 の詳細比較 ─────────────────────────
    println!("━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━");
    println!("[C] PPR(λ=0.20, raw M_doc) vs mask+L1 (実験18) の固定点比較");
    println!();

    let queries = [
        ("失恋 無常 寂滅",  "完全OOV"),
        ("失恋 西遊記",     "部分OOV"),
        ("後悔 別れ",       "低OOV"),
    ];

    for (q_text, label) in &queries {
        let gq = gram_set(q_text);
        let mut qb = Bitset::new(nw);
        for g in &gq { if let Some(&i) = gram_idx.get(g) { qb.set(i); } }
        let m1: Vec<f32> = doc_bits.iter().map(|db| qb.jaccard(db)).collect();
        let v0 = m1.clone();

        // PPR (λ=0.20, raw M_doc), 収束まで
        let mut vppr = v0.clone();
        for _ in 0..30 { vppr = ppr_step(&vppr, &v0, &m_doc_raw, n, 0.20); }

        // mask+L1 k=3 (実験18 の推奨)
        let mut vmask = normalize_l1(&m1);
        for _ in 0..2 {
            vmask = normalize_l1(&propagate(&vmask, &m_doc_mask, n));
        }

        println!("  クエリ: \"{}\" ({})", q_text, label);
        println!("  {:45}  {:45}", "PPR (λ=0.20, raw)", "mask+L1 (k=3)");
        let tp = top5(&vppr, &texts);
        let tm = top5(&vmask, &texts);
        let rows = tp.len().max(tm.len());
        for i in 0..rows.min(5) {
            let sp = tp.get(i).map(|(s, t)| format!("[{:.4}] {}", s, shorten(t, 32))).unwrap_or_default();
            let sm = tm.get(i).map(|(s, t)| format!("[{:.4}] {}", s, shorten(t, 32))).unwrap_or_default();
            println!("    {:43}  {}", sp, sm);
        }
        // ランク重複率
        let ppr_set: BTreeSet<String> = tp.iter().map(|(_, t)| t.chars().take(10).collect()).collect();
        let mask_set: BTreeSet<String> = tm.iter().map(|(_, t)| t.chars().take(10).collect()).collect();
        let overlap = ppr_set.intersection(&mask_set).count();
        println!("  top-5 一致: {}/5", overlap);
        println!();
    }

    // ── D. ハブ抑制の定量比較 ──────────────────────────────────
    println!("━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━");
    println!("[D] ハブ度: 各手法の固定点スコアの集中度 (Gini係数)");
    println!("    クエリ: \"失恋 無常 寂滅\"");
    println!();

    // Gini 係数: 0=均一, 1=一点集中
    let gini = |v: &[f32]| -> f32 {
        let mut sorted: Vec<f32> = v.iter().cloned().collect();
        sorted.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let n = sorted.len() as f32;
        let sum: f32 = sorted.iter().sum();
        if sum < 1e-12 { return 0.0; }
        let weighted: f32 = sorted.iter().enumerate()
            .map(|(i, &s)| (2 * i + 1) as f32 * s).sum();
        (weighted / (n * sum)) - (n + 1.0) / n
    };

    let gq = gram_set("失恋 無常 寂滅");
    let mut qb_hub = Bitset::new(nw);
    for g in &gq { if let Some(&i) = gram_idx.get(g) { qb_hub.set(i); } }
    let m1_hub: Vec<f32> = doc_bits.iter().map(|db| qb_hub.jaccard(db)).collect();
    let v0_hub = m1_hub.clone();

    // 各手法の固定点 or k=3
    struct Method<'a> { name: &'a str, scores: Vec<f32> }
    let mut methods: Vec<Method> = vec![];

    // raw k=3 L1
    let mut v = normalize_l1(&m1_hub);
    for _ in 0..2 { v = normalize_l1(&propagate(&v, &m_doc_raw, n)); }
    methods.push(Method { name: "L1 (raw M, k=3)", scores: v.clone() });

    // L2 正規化 k=3
    v = normalize_l2(&m1_hub);
    for _ in 0..2 { v = normalize_l2(&propagate(&v, &m_doc_raw, n)); }
    methods.push(Method { name: "L2 (raw M, k=3)", scores: v.clone() });

    // mask+L1 k=3
    v = normalize_l1(&m1_hub);
    for _ in 0..2 { v = normalize_l1(&propagate(&v, &m_doc_mask, n)); }
    methods.push(Method { name: "L1 (mask M, k=3)", scores: v.clone() });

    // PPR λ=0.10
    v = v0_hub.clone();
    for _ in 0..30 { v = ppr_step(&v, &v0_hub, &m_doc_raw, n, 0.10); }
    methods.push(Method { name: "PPR λ=0.10 (raw M, ∞)", scores: v.clone() });

    // PPR λ=0.20
    v = v0_hub.clone();
    for _ in 0..30 { v = ppr_step(&v, &v0_hub, &m_doc_raw, n, 0.20); }
    methods.push(Method { name: "PPR λ=0.20 (raw M, ∞)", scores: v.clone() });

    // PPR λ=0.20 + mask
    v = v0_hub.clone();
    for _ in 0..30 { v = ppr_step(&v, &v0_hub, &m_doc_mask, n, 0.20); }
    methods.push(Method { name: "PPR λ=0.20 (mask M, ∞)", scores: v.clone() });

    // PPR λ=0.50
    v = v0_hub.clone();
    for _ in 0..30 { v = ppr_step(&v, &v0_hub, &m_doc_raw, n, 0.50); }
    methods.push(Method { name: "PPR λ=0.50 (raw M, ∞)", scores: v.clone() });

    println!("  手法                       Gini    到達  top-1 文書");
    println!("  ──────────────────────────────────────────────────────────────");
    for m in &methods {
        let g = gini(&m.scores);
        let r = reached(&m.scores);
        let t = top5(&m.scores, &texts);
        let top1 = t.first().map(|(s, t)| format!("[{:.4}] {}", s, shorten(t, 28))).unwrap_or_default();
        println!("  {:28}  {:.4}  {:3}   {}", m.name, g, r, top1);
    }
    println!();
    println!("  [解釈] Gini 係数:");
    println!("    高い (→1) = 特定文書にスコア集中  (ハブ支配 or 意味的精度高)");
    println!("    低い (→0) = スコアが均等分散      (収束が全文書に拡散)");
    println!("    目標: 意味的正解文書にのみ集中 = Gini高 + top-1が正解");
    println!();

    println!("━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━");
    println!("[まとめ]");
    println!();
    println!("  L1 vs L2 正規化: どちらもハブ支配を完全には除去できない");
    println!("    → 正規化の種類よりも「M_doc の構造」が支配的");
    println!();
    println!("  PPR (L2 正則化): v* = λ·(I-(1-λ)M_doc)⁻¹·v₀  の閉形式解");
    println!("    λ=0.0: グローバル固有ベクトルに収束 (ハブ支配)");
    println!("    λ=0.2: クエリ依存の固定点に収束 (OOV 救済 + ハブ抑制)");
    println!("    λ=0.5: v₀ に強く引き戻す (救済は弱まるが精度高)");
    println!("    λ=1.0: v₀ のまま (M¹ と同じ、救済なし)");
    println!();
    println!("  PPR + mask の組合せ:");
    println!("    mask: 文体的 hub gram を除去 → 意味経路のみ残す");
    println!("    PPR:  クエリへの引力で hub 文書への漂流を防ぐ");
    println!("    → 相補的な効果、両方適用が最強");
}
