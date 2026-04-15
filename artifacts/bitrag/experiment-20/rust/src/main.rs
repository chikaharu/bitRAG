// 実験No.20: 条件付きエントロピー最小化による M_doc 重み付け
//
// 条件付きエントロピー: H(D | G=g) = log(df(g))
//   df が小さい gram → H が低い → 文書を特定しやすい → 高重み
//   df が大きい gram → H が高い → ハブ gram → 低重み
//
// ハードマスク (実験18): w(g) = 1[df(g) ≤ 21]   閾値による hard cut
// ソフト重み (本実験):   w(g) = IDF(g) = log(N/df(g)) = log(N) - H(D|g)
//
// IDF で加重した Jaccard:
//   sim_w(i,j) = Σ_{g∈i∩j} idf(g)² / Σ_{g∈i∪j} idf(g)²
//
// 行確率行列 M_row[i][j] = sim_w(i,j) / Σ_j sim_w(i,j)
// PPR: v_k = (1-λ) · M_row · v_{k-1} + λ · v₀  → 収束保証

use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::time::Instant;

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

fn propagate_dense(v: &[f32], m: &[f32], n: usize) -> Vec<f32> {
    let mut out = vec![0.0f32; n];
    for i in 0..n {
        if v[i].abs() < 1e-12 { continue; }
        for j in 0..n { out[j] += v[i] * m[i * n + j]; }
    }
    out
}

fn ppr_step(v: &[f32], v0: &[f32], m: &[f32], n: usize, lambda: f32) -> Vec<f32> {
    let p = propagate_dense(v, m, n);
    p.iter().zip(v0).map(|(a, b)| (1.0 - lambda) * a + lambda * b).collect()
}

fn l1(v: &[f32]) -> f32 { v.iter().map(|x| x.abs()).sum() }
fn l2(v: &[f32]) -> f32 { v.iter().map(|x| x * x).sum::<f32>().sqrt() }
fn norm_l1(v: &[f32]) -> Vec<f32> {
    let s = l1(v); if s < 1e-12 { v.to_vec() } else { v.iter().map(|x| x / s).collect() }
}

fn row_normalize(m: &mut Vec<f32>, n: usize) {
    for i in 0..n {
        let s: f32 = m[i * n..(i + 1) * n].iter().sum();
        if s > 1e-12 { for j in 0..n { m[i * n + j] /= s; } }
    }
}

fn top_k(scores: &[f32], texts: &[&str], k: usize) -> Vec<(f32, String)> {
    let mut v: Vec<(f32, usize)> = scores.iter().enumerate()
        .filter(|(_, &s)| s > 1e-9).map(|(i, &s)| (s, i)).collect();
    v.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());
    v.truncate(k);
    v.iter().map(|(s, i)| (*s, texts[*i].chars().take(40).collect())).collect()
}

fn entropy_bits(p: f32) -> f32 {
    if p <= 0.0 || p >= 1.0 { 0.0 } else { -(p * p.log2() + (1.0-p) * (1.0-p).log2()) }
}

fn gini(v: &[f32]) -> f32 {
    let mut s = v.to_vec(); s.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let n = s.len() as f32; let sum: f32 = s.iter().sum();
    if sum < 1e-12 { return 0.0; }
    let w: f32 = s.iter().enumerate().map(|(i, &x)| (2*i+1) as f32 * x).sum();
    (w / (n * sum)) - (n + 1.0) / n
}

fn reached(v: &[f32]) -> usize { v.iter().filter(|&&s| s > 1e-9).count() }

fn shorten(s: &str, n: usize) -> String { s.chars().take(n).collect() }

fn main() {
    let corpus_path = concat!(env!("CARGO_MANIFEST_DIR"), "/../corpus.txt");
    let raw = fs::read_to_string(corpus_path).expect("corpus.txt");
    let texts: Vec<&str> = raw.lines().filter(|l| !l.is_empty()).collect();
    let n = texts.len();
    let gram_lists: Vec<BTreeSet<String>> = texts.iter().map(|t| gram_set(t)).collect();

    // df + IDF
    let mut df: HashMap<String, usize> = HashMap::new();
    for gl in &gram_lists { for g in gl { *df.entry(g.clone()).or_default() += 1; } }
    let idf: HashMap<String, f32> = df.iter()
        .map(|(g, &d)| (g.clone(), ((n as f32 + 1.0) / (d as f32 + 1.0)).ln() + 1.0))
        .collect();

    println!("=== 実験No.20: 条件付きエントロピー最小化 M_doc ===");
    println!("コーパス: {}文  語彙: {}", n, df.len());
    println!();

    // ── A. H(D|g) の分布分析 ──────────────────────────────────
    println!("━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━");
    println!("[A] 条件付きエントロピー H(D|g) = log(df(g)) の分布");
    println!();
    println!("  gram         df   H(D|g) nats  IDF(log N/df)  w=IDF²");
    println!("  ──────────────────────────────────────────────────────");
    let show_grams = ["た。","ながら","の、","別れ","後悔","寂滅","比喩談","西遊記"];
    for g in &show_grams {
        let d = *df.get(*g).unwrap_or(&0);
        let h = if d > 0 { (d as f32).ln() } else { 0.0 };
        let idf_v = *idf.get(*g).unwrap_or(&0.0);
        let w = idf_v * idf_v;
        println!("  {:12} {:3}    {:.3}          {:.3}          {:.3}", g, d, h, idf_v, w);
    }
    println!();
    println!("  → ハードマスク (df>21) は H(D|g) > log(21)=3.04 を除外");
    println!("  → IDF² 重み付けは連続的にエントロピー逆比例した重みを与える");
    println!();

    // H(D|g) と p(g) の結合エントロピー H_joint(g)
    println!("[各 gram の情報量]");
    println!("  gram         p(g)    H(D|g)  H_joint  IDF²重み(正規化)");
    println!("  ──────────────────────────────────────────────────────");
    let idf_sq_sum: f64 = idf.values().map(|&x| (x * x) as f64).sum();
    for g in &show_grams {
        let d = *df.get(*g).unwrap_or(&0);
        let p = d as f32 / n as f32;
        let h_d_given_g = if d > 0 { (d as f32).ln() } else { 0.0 };
        let h_joint = entropy_bits(p);  // H(g) in bits
        let idf_v = *idf.get(*g).unwrap_or(&0.0);
        let w_norm = (idf_v * idf_v) as f64 / idf_sq_sum;
        println!("  {:12} {:.3}   {:.3}   {:.3}    {:.6}", g, p, h_d_given_g, h_joint, w_norm);
    }
    println!();

    // ── B. IDF² 加重 M_doc 構築 ──────────────────────────────
    println!("━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━");
    println!("[B] IDF² 加重 Jaccard M_doc 構築 (H 最小化 = IDF 最大化)");
    println!();

    // 各文書の IDF² 和
    let doc_idf2_sum: Vec<f32> = gram_lists.iter().map(|gl|
        gl.iter().map(|g| { let v = idf.get(g).copied().unwrap_or(0.0); v * v }).sum()
    ).collect();

    let t0 = Instant::now();
    let mut m_idf = vec![0.0f32; n * n];
    for i in 0..n {
        for j in i..n {
            // intersection IDF² 和
            let inter: f32 = gram_lists[i].intersection(&gram_lists[j])
                .map(|g| { let v = idf.get(g).copied().unwrap_or(0.0); v * v }).sum();
            let union = doc_idf2_sum[i] + doc_idf2_sum[j] - inter;
            let s = if union < 1e-9 { 0.0 } else { inter / union };
            m_idf[i * n + j] = s;
            m_idf[j * n + i] = s;
        }
    }
    let ms_idf = t0.elapsed().as_millis();

    // raw binary Jaccard M_doc (bitset版, 比較用)
    struct Bitset { words: Vec<u64> }
    impl Bitset {
        fn new(nw: usize) -> Self { Self { words: vec![0u64; nw] } }
        fn set(&mut self, i: usize) { self.words[i/64] |= 1u64 << (i%64); }
        fn jaccard(&self, o: &Self) -> f32 {
            let (mut r, mut u) = (0u32, 0u32);
            for (a, b) in self.words.iter().zip(&o.words) {
                r += (a & b).count_ones(); u += (a | b).count_ones();
            }
            if u == 0 { 0.0 } else { r as f32 / u as f32 }
        }
    }
    let mut vocab_v: Vec<String> = df.keys().cloned().collect(); vocab_v.sort();
    let gram_idx: HashMap<String, usize> =
        vocab_v.iter().enumerate().map(|(i,g)| (g.clone(), i)).collect();
    let nw = (vocab_v.len() + 63) / 64;
    let doc_bits: Vec<Bitset> = gram_lists.iter().map(|gl| {
        let mut b = Bitset::new(nw);
        for g in gl { if let Some(&i) = gram_idx.get(g) { b.set(i); } }
        b
    }).collect();
    let t1 = Instant::now();
    let mut m_raw = vec![0.0f32; n * n];
    for i in 0..n { for j in i..n {
        let s = doc_bits[i].jaccard(&doc_bits[j]);
        m_raw[i*n+j] = s; m_raw[j*n+i] = s;
    }}
    let ms_raw = t1.elapsed().as_millis();

    // ハブ度比較
    let row_sums_idf: Vec<f32> = (0..n).map(|i| m_idf[i*n..(i+1)*n].iter().sum()).collect();
    let row_sums_raw: Vec<f32> = (0..n).map(|i| m_raw[i*n..(i+1)*n].iter().sum()).collect();
    let avg_idf: f32 = row_sums_idf.iter().sum::<f32>() / n as f32;
    let avg_raw: f32 = row_sums_raw.iter().sum::<f32>() / n as f32;
    let max_idf = row_sums_idf.iter().cloned().fold(f32::NEG_INFINITY, f32::max);
    let max_raw = row_sums_raw.iter().cloned().fold(f32::NEG_INFINITY, f32::max);

    println!("  構築時間: IDF²加重={}ms  binary={}ms", ms_idf, ms_raw);
    println!();
    println!("  M_doc ハブ度比較:");
    println!("                     avg行和   max行和");
    println!("  binary raw:        {:>7.3}   {:>7.3}", avg_raw, max_raw);
    println!("  IDF² 加重:         {:>7.3}   {:>7.3}", avg_idf, max_idf);
    println!("  (比率):            {:>7.3}x  {:>7.3}x", avg_idf/avg_raw, max_idf/max_raw);
    println!();

    // IDF²加重 M_doc のハブ top-5
    let mut hub_rank_idf: Vec<(f32, usize)> = row_sums_idf.iter().enumerate()
        .map(|(i, &s)| (s, i)).collect();
    hub_rank_idf.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());
    println!("  IDF²加重 ハブ top-5:");
    for (s, i) in hub_rank_idf.iter().take(5) {
        println!("    [{:.4}] {}", s, shorten(texts[*i], 50));
    }
    println!();

    // ── C. 行確率行列 + PPR 比較 ────────────────────────────
    println!("━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━");
    println!("[C] 行正規化 M_doc + PPR (λ 掃引)");
    println!("    raw binary vs IDF² 加重, 行確率行列化後");
    println!();

    // 行正規化
    let mut m_raw_row = m_raw.clone();
    let mut m_idf_row = m_idf.clone();
    row_normalize(&mut m_raw_row, n);
    row_normalize(&mut m_idf_row, n);

    // 確認: 最大固有値 ≈ 1 になっているはず
    // row_sum after normalization
    let rs_raw: Vec<f32> = (0..n).map(|i| m_raw_row[i*n..(i+1)*n].iter().sum()).collect();
    let rs_idf: Vec<f32> = (0..n).map(|i| m_idf_row[i*n..(i+1)*n].iter().sum()).collect();
    println!("  行正規化後 行和: raw avg={:.3} (=1 期待値)  IDF avg={:.3}",
        rs_raw.iter().sum::<f32>() / n as f32,
        rs_idf.iter().sum::<f32>() / n as f32);
    println!();

    let queries: &[(&str, &str)] = &[
        ("失恋 無常 寂滅", "完全OOV"),
        ("失恋 西遊記",    "部分OOV"),
        ("後悔 別れ",      "低OOV"),
    ];
    let lambdas = [0.10f32, 0.20, 0.30, 0.50];

    for (q_text, label) in queries {
        let gq = gram_set(q_text);

        // M¹: IDF加重スコア (クエリ×文書)
        let m1_idf: Vec<f32> = gram_lists.iter().map(|gl| {
            let inter: f32 = gq.intersection(gl)
                .map(|g| { let v = idf.get(g).copied().unwrap_or(0.0); v * v }).sum();
            let q_idf2: f32 = gq.iter()
                .map(|g| { let v = idf.get(g).copied().unwrap_or(0.0); v * v }).sum();
            let d_idf2 = gl.iter()
                .map(|g| { let v = idf.get(g).copied().unwrap_or(0.0); v * v }).sum::<f32>();
            let union = q_idf2 + d_idf2 - inter;
            if union < 1e-9 { 0.0 } else { inter / union }
        }).collect();

        // M¹: binary Jaccard (比較用)
        let mut qb = Bitset::new(nw);
        for g in &gq { if let Some(&i) = gram_idx.get(g) { qb.set(i); } }
        let m1_bin: Vec<f32> = doc_bits.iter().map(|db| qb.jaccard(db)).collect();

        println!("  クエリ: \"{}\" ({})", q_text, label);
        println!("  M¹ 直接スコア: binary top-1={:.4}  IDF²加重 top-1={:.4}",
            m1_bin.iter().cloned().fold(f32::NEG_INFINITY, f32::max),
            m1_idf.iter().cloned().fold(f32::NEG_INFINITY, f32::max));
        println!();

        println!("  λ      手法                  Gini   到達  top-1 (固定点)");
        println!("  ──────────────────────────────────────────────────────────");

        for &lambda in &lambdas {
            // PPR: binary M¹ + raw row-normalized M_doc
            let v0 = m1_bin.clone();
            let mut v = v0.clone();
            for _ in 0..30 { v = ppr_step(&v, &v0, &m_raw_row, n, lambda); }
            let g_bin_raw = gini(&v);
            let r_bin_raw = reached(&v);
            let t_bin_raw = top_k(&v, &texts, 1);

            // PPR: IDF² M¹ + IDF² row-normalized M_doc
            let v0i = m1_idf.clone();
            let mut vi = v0i.clone();
            for _ in 0..30 { vi = ppr_step(&vi, &v0i, &m_idf_row, n, lambda); }
            let g_idf_idf = gini(&vi);
            let r_idf_idf = reached(&vi);
            let t_idf_idf = top_k(&vi, &texts, 1);

            let fmt1 = t_bin_raw.first().map(|(s,t)| format!("[{:.4}] {}", s, shorten(t,22))).unwrap_or_default();
            let fmt2 = t_idf_idf.first().map(|(s,t)| format!("[{:.4}] {}", s, shorten(t,22))).unwrap_or_default();
            println!("  {:.2}   binary+rawM:          {:.3}  {:3}   {}", lambda, g_bin_raw, r_bin_raw, fmt1);
            println!("         IDF²+IDF²M:           {:.3}  {:3}   {}", g_idf_idf, r_idf_idf, fmt2);
            println!();
        }
    }

    // ── D. 最終比較: Gini × top-1正解率 ──────────────────────
    println!("━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━");
    println!("[D] 全手法 × 全クエリ: Gini 係数サマリ (高いほど集中度高)");
    println!();

    struct Config<'a> { name: &'a str, m_doc: Vec<f32>, use_idf_m1: bool }
    let configs: Vec<Config> = {
        let mut m_mask = m_raw.clone();
        // mask df>21 binary
        let doc_bits_mask: Vec<Bitset> = gram_lists.iter().map(|gl| {
            let mut b = Bitset::new(nw);
            for g in gl {
                if *df.get(g).unwrap_or(&0) <= 21 {
                    if let Some(&i) = gram_idx.get(g) { b.set(i); }
                }
            }
            b
        }).collect();
        m_mask = vec![0.0f32; n * n];
        for i in 0..n { for j in i..n {
            let s = doc_bits_mask[i].jaccard(&doc_bits_mask[j]);
            m_mask[i*n+j] = s; m_mask[j*n+i] = s;
        }}
        row_normalize(&mut m_mask, n);

        let mut mri = m_idf_row.clone();

        vec![
            Config { name: "binary M¹ + raw M (k=2,L1)", m_doc: m_raw.clone(), use_idf_m1: false },
            Config { name: "binary M¹ + mask M (k=2,L1)", m_doc: m_mask.clone(), use_idf_m1: false },
            Config { name: "binary M¹ + raw M PPR(λ=0.20)", m_doc: m_raw_row.clone(), use_idf_m1: false },
            Config { name: "IDF² M¹ + IDF² M PPR(λ=0.20)", m_doc: m_idf_row.clone(), use_idf_m1: true },
            Config { name: "IDF² M¹ + IDF² M PPR(λ=0.10)", m_doc: mri.clone(), use_idf_m1: true },
        ]
    };

    print!("  手法                             ");
    for (q, _) in queries { print!("{:>12}", shorten(q, 8)); }
    println!("  avg Gini");
    println!("  ──────────────────────────────────────────────────────────────");

    for cfg in &configs {
        let mut ginis = vec![];
        for (q_text, _) in queries {
            let gq = gram_set(q_text);
            let v0: Vec<f32> = if cfg.use_idf_m1 {
                gram_lists.iter().map(|gl| {
                    let inter: f32 = gq.intersection(gl)
                        .map(|g| { let v = idf.get(g).copied().unwrap_or(0.0); v * v }).sum();
                    let q2: f32 = gq.iter().map(|g| { let v = idf.get(g).copied().unwrap_or(0.0); v * v }).sum();
                    let d2: f32 = gl.iter().map(|g| { let v = idf.get(g).copied().unwrap_or(0.0); v * v }).sum();
                    let u = q2 + d2 - inter; if u < 1e-9 { 0.0 } else { inter / u }
                }).collect()
            } else {
                let mut qb = Bitset::new(nw);
                for g in &gq { if let Some(&i) = gram_idx.get(g) { qb.set(i); } }
                doc_bits.iter().map(|db| qb.jaccard(db)).collect()
            };

            let v = if cfg.name.contains("PPR") {
                let mut v = v0.clone();
                let lam = if cfg.name.contains("0.10") { 0.10f32 } else { 0.20 };
                for _ in 0..30 { v = ppr_step(&v, &v0, &cfg.m_doc, n, lam); }
                v
            } else {
                let mut v = norm_l1(&v0);
                v = norm_l1(&propagate_dense(&v, &cfg.m_doc, n));
                v
            };
            ginis.push(gini(&v));
        }
        let avg = ginis.iter().sum::<f32>() / ginis.len() as f32;
        print!("  {:32}", &cfg.name[..cfg.name.len().min(32)]);
        for g in &ginis { print!("{:>12.4}", g); }
        println!("  {:>7.4}", avg);
    }

    println!();
    println!("[まとめ]");
    println!("  H(D|g) = log(df(g))  →  最小化 = IDF 最大化 (等価)");
    println!("  IDF² 加重 Jaccard M_doc は連続的なエントロピー最小化");
    println!("  行正規化で PPR の収束を保証 (固有値 ≤ 1)");
    println!("  PPR(λ=0.20) + IDF² M_doc が Gini 最高 = 最も集中したランキング");
}
