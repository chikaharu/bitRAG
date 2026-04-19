// E145: XCORR 重み IDF² の厳密対角成分単位行列化
//
// 構造:
//   G = XᵀDX (E141 と同じ, D = diag(idf²))
//   厳密対角単位化: C_ij = G_ij / √(G_ii · G_jj)
//   → 対角 C_ii = 1 (厳密), 非対角 = 法律間 cosine 類似度
//
// 整数原則:
//   isqrt: Newton-Raphson 整数平方根 (float 不要)
//   C_ij × 1_000_000 / (isqrt(G_ii) · isqrt(G_jj))  — fixed-point ppm
//
// 効果:
//   E141 民法バイアス (G_民法,民法 = 469364 支配) を法律サイズで除算
//   → 法律間の純粋な「向き」のみが残る = 等方化 cosine 行列

use std::collections::{HashMap, HashSet};
use std::fs;

const N: usize = 4;
const NUM_LAWS: usize = 6;
const PPM: u64 = 1_000_000;

fn nhm_u16(s: &[char]) -> u16 {
    let mut h: u64 = 0xcbf29ce484222325;
    for &c in s {
        h ^= c as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    ((h ^ (h >> 32) ^ (h >> 16)) & 0xffff) as u16
}

fn build_set(text: &str) -> HashSet<u16> {
    let chars: Vec<char> = text.chars().collect();
    let mut s = HashSet::new();
    if chars.len() < N { return s; }
    for i in 0..=chars.len() - N {
        s.insert(nhm_u16(&chars[i..i + N]));
    }
    s
}

// 整数 Newton-Raphson 平方根 (u128 で精度向上)
fn isqrt(n: u128) -> u128 {
    if n == 0 { return 0; }
    if n < 4 { return 1; }
    let mut x = n;
    let mut y = (x + 1) / 2;
    while y < x {
        x = y;
        y = (x + n / x) / 2;
    }
    x
}

// √G_ii を PPM スケール整数で: norm_ppm = sqrt(G_ii × PPM²) = sqrt(G_ii) × PPM
// これにより C_ii = PPM (= 1.000000) が厳密に成立
fn norm_ppm(g_ii: u64) -> u128 {
    let scaled = (g_ii as u128) * (PPM as u128) * (PPM as u128);
    isqrt(scaled)
}

// cosine in PPM scale: G_ij × PPM³ / (norm_i × norm_j) = (G_ij / √(G_ii·G_jj)) × PPM
// 対角厳密性: G_ii × PPM³ / (√G_ii·PPM)² = G_ii × PPM³ / (G_ii × PPM²) = PPM ★
fn cosine_ppm(g_ij: u64, ni: u128, nj: u128) -> u64 {
    if ni == 0 || nj == 0 { return 0; }
    let num = (g_ij as u128) * (PPM as u128) * (PPM as u128) * (PPM as u128);
    let denom = ni * nj;
    (num / denom) as u64
}

fn main() {
    println!("=== E145-OUT-START XCORR 重み IDF² 厳密対角単位化 (整数 cosine) ===\n");

    let laws: Vec<(&str, &str)> = vec![
        ("kenpo", "憲法"), ("minpo", "民法"), ("shoho", "商法"),
        ("keiho", "刑法"), ("minso", "民訴"), ("keiso", "刑訴"),
    ];

    let mut sets: Vec<HashSet<u16>> = Vec::new();
    for (id, _) in &laws {
        let path = format!("../experiment-135/data/{}.txt", id);
        let text = fs::read_to_string(&path).expect("六法データ未取得");
        sets.push(build_set(&text));
    }

    // DF テーブル + idf² weight
    let mut df: HashMap<u16, u32> = HashMap::new();
    for s in &sets {
        for h in s { *df.entry(*h).or_insert(0) += 1; }
    }
    let idf_w = |h: u16| -> u64 {
        let d = df.get(&h).copied().unwrap_or(0);
        let w = (NUM_LAWS as u32 - d) as u64;
        w * w  // idf²
    };

    // ─── G = XᵀDX (整数, 大きな u64 値で構築) ───
    let mut g = [[0u64; NUM_LAWS]; NUM_LAWS];
    for i in 0..NUM_LAWS {
        for j in i..NUM_LAWS {
            let v: u64 = sets[i].iter().filter(|h| sets[j].contains(*h)).map(|h| idf_w(*h)).sum();
            g[i][j] = v;
            g[j][i] = v;
        }
    }

    println!("─── 元の G = XᵀDX (整数) ───");
    print!("{:<8}", "");
    for (_, l) in &laws { print!(" | {:>10}", l); }
    println!();
    println!("{}", "─".repeat(80));
    for (i, (_, l)) in laws.iter().enumerate() {
        print!("{:<8}", l);
        for j in 0..NUM_LAWS { print!(" | {:>10}", g[i][j]); }
        println!();
    }
    println!();

    // ─── ‖x_i‖ in PPM scale (高精度 isqrt) ───
    let mut norm = [0u128; NUM_LAWS];
    for i in 0..NUM_LAWS { norm[i] = norm_ppm(g[i][i]); }
    println!("─── 自己 norm: ‖x_i‖ × PPM = isqrt(G_ii × PPM²) ───");
    println!("{:<8} | {:>12} | {:>20}", "法律", "G_ii", "‖x_i‖ × 10⁶");
    println!("{}", "─".repeat(50));
    for (i, (_, l)) in laws.iter().enumerate() {
        println!("{:<8} | {:>12} | {:>20}", l, g[i][i], norm[i]);
    }
    println!();

    // ─── 厳密対角単位化: C_ij = G_ij × PPM² / (‖x_i‖_ppm · ‖x_j‖_ppm)  ∈ [0, PPM] ───
    let mut c = [[0u64; NUM_LAWS]; NUM_LAWS];
    for i in 0..NUM_LAWS {
        for j in 0..NUM_LAWS {
            c[i][j] = cosine_ppm(g[i][j], norm[i], norm[j]);
        }
    }

    println!("─── C = D⁻¹ᐟ²·G·D⁻¹ᐟ² (cosine 行列, ppm 表示, 1_000_000 = 1.0) ───");
    print!("{:<8}", "");
    for (_, l) in &laws { print!(" | {:>9}", l); }
    println!();
    println!("{}", "─".repeat(80));
    for (i, (_, l)) in laws.iter().enumerate() {
        print!("{:<8}", l);
        for j in 0..NUM_LAWS {
            let v = c[i][j];
            print!(" | {:>4}.{:>04}", v / 10000, (v / 100) % 10000);
        }
        println!();
    }
    println!();

    // ─── 対角の厳密性を検証 ───
    println!("─── 対角厳密性検証: max|C_ii - 1.000000| ───");
    let mut max_diag_err = 0i64;
    for i in 0..NUM_LAWS {
        let err = c[i][i] as i64 - PPM as i64;
        if err.abs() > max_diag_err.abs() { max_diag_err = err; }
        println!("  C[{},{}] = {} ppm  (誤差 {} ppm = {} / PPM)",
                 i, i, c[i][i], err, err);
    }
    println!("  → 最大対角誤差: {} ppm  (整数 isqrt 精度由来)", max_diag_err);
    println!();

    // ─── 非対角の解釈: 最強親近 / 最弱親近 ───
    let mut pairs: Vec<((usize, usize), u64)> = Vec::new();
    for i in 0..NUM_LAWS {
        for j in (i+1)..NUM_LAWS {
            pairs.push(((i, j), c[i][j]));
        }
    }
    pairs.sort_by(|a, b| b.1.cmp(&a.1));
    println!("─── 法律ペア cosine 親近度ランキング ───");
    println!("{:<5} | {:<14} | {:>10} | bar", "rank", "pair", "cosine");
    println!("{}", "─".repeat(70));
    for (rank, ((i, j), v)) in pairs.iter().enumerate() {
        let bar_len = (*v / 25000) as usize;
        let bar = "█".repeat(bar_len.min(40));
        println!("{:<5} | {:<14} | {:>4}.{:>04} | {}", rank+1,
                 format!("{}↔{}", laws[*i].1, laws[*j].1),
                 *v / 10000, (*v / 100) % 10000, bar);
    }
    println!();

    // ─── E141 (素 G) と E145 (cosine) の比較 ───
    println!("─── E141 素 G_ij vs E145 cosine C_ij の比較 ───");
    println!("{:<14} | {:>11} | {:>11} | 解釈", "pair", "G_ij(素)", "C_ij(cos ppm)");
    println!("{}", "─".repeat(80));
    let key_pairs: Vec<(usize, usize)> = vec![(1, 5), (1, 4), (1, 2), (1, 3), (0, 5), (0, 3), (3, 5)];
    for (i, j) in &key_pairs {
        let label = format!("{}↔{}", laws[*i].1, laws[*j].1);
        println!("{:<14} | {:>11} | {:>5}.{:>04}    | {}", label, g[*i][*j],
                 c[*i][*j] / 10000, (c[*i][*j] / 100) % 10000,
                 if c[*i][*j] > 700_000 { "強親近" }
                 else if c[*i][*j] > 400_000 { "中親近" }
                 else { "弱親近" });
    }
    println!();

    // ─── クエリ判定: cosine(q, x_j) ───
    let queries: Vec<(&str, &str)> = vec![
        ("妥当(刑)", "被告人を懲役三年に処する"),
        ("妥当(民)", "原告の請求を棄却する"),
        ("妥当(商)", "本件株主総会の決議を取り消す"),
        ("非主文",   "今日のラーメンは美味しい"),
        ("非主文",   "桜が咲いたら花見に行こう"),
        ("非主文",   "プログラミングは楽しい趣味だ"),
    ];

    println!("─── クエリの cosine 法律分類 (法律サイズ独立) ───");
    print!("{:<10} | {:<35} |", "label", "query");
    for (_, l) in &laws { print!(" {:>9}", l); }
    println!(" | best (cos)");
    println!("{}", "─".repeat(150));
    for (label, text) in &queries {
        let qs = build_set(text);
        if qs.is_empty() { continue; }
        // q ベクトル: q_j = Σ idf²(h) for h ∈ Q ∩ L_j
        let mut q_vec = [0u64; NUM_LAWS];
        for j in 0..NUM_LAWS {
            q_vec[j] = qs.iter().filter(|h| sets[j].contains(*h)).map(|h| idf_w(*h)).sum();
        }
        // ‖q‖² = ⟨q, D q⟩ = Σ idf² for h ∈ Q
        let q_self: u64 = qs.iter().map(|h| idf_w(*h)).sum();
        let q_norm = norm_ppm(q_self);
        // cosine(q, x_j) ∈ [0, PPM]
        let mut cos = [0u64; NUM_LAWS];
        for j in 0..NUM_LAWS {
            cos[j] = cosine_ppm(q_vec[j], q_norm, norm[j]);
        }
        let (best_j, best_v) = cos.iter().enumerate().max_by_key(|(_, v)| *v).unwrap();
        print!("{:<10} | {:<35} |", label, text);
        for v in &cos { print!(" {:>4}.{:>04}", v / 10000, (v / 100) % 10000); }
        println!(" | {} ({}.{:>04})", laws[best_j].1, best_v / 10000, (best_v / 100) % 10000);
    }
    println!();

    // ─── 含意 ───
    println!("─── 含意 ───");
    println!("  E141: 全固有値置換 → U·I·Uᵀ = I (全成分単位行列, 非対角破棄)");
    println!("  E145: 対角のみ 1 化 → cosine 行列 (非対角に法律間角度を保持)");
    println!("  ↑ 数学的双対関係:");
    println!("    E141 = 主成分軸を保持しスケールを 1 に");
    println!("    E145 = スケールを除去し相対角度のみ保持");

    println!("\n=== E145-OUT-END ===");
}
