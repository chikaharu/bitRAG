// E164: A6/A7/A8 反証ベンチ on 新コーパス (English: Pride and Prejudice)
//
// 目的:
//   THEORY_FORMALIZATION.md §6.2 で提案された追加公理 A6 / A7 / A8 は
//   3 コーパス (法律・Rust・混合) の観察に基づくため、別ドメインのコーパスで
//   同じ計算を回して、公理として一般化できるか反証できるかを確認する。
//
//   - A6 (測度有界性):  μ_top60% / μ_total ≥ 0.6
//   - A7 (tropical rank 支配): tropical SVD k=8 で AND argmax 復元率 ≥ 80%
//                              (Rust 87% パターン)
//   - A8 (Gram 第一固有方向支配): σ_1²(BB^T) / Σ σ_j² ≥ 60%
//
// 浮動小数演算: 一切なし (run.sh で grep f32/f64 を assert)。
// アルゴリズムは E163a (整数 power iteration) と E163d (greedy tropical SVD)
// から最小限を vendoring した。詳細はそれぞれの README を参照。

use std::fs;

const N: usize = 4;
const WORDS: usize = 1024;
const NSEG: usize = 8;
const TOP_K: usize = 4;
const POWER_ITERS: usize = 64;
const QPS: usize = 2;
const SCALE_BITS: u32 = 14;
const SCALE: i128 = 1i128 << SCALE_BITS;

type Bitmap = [u64; WORDS];

// ── ハッシュ・bitmap (E163a/d 互換) ─────────────────────────────────────
fn nhm_u16(s: &[char]) -> u16 {
    let mut h: u64 = 0xcbf29ce484222325;
    for &c in s { h ^= c as u64; h = h.wrapping_mul(0x100000001b3); }
    ((h ^ (h >> 32) ^ (h >> 16)) & 0xffff) as u16
}
#[inline] fn set_bit(b: &mut Bitmap, h: u16) { b[(h >> 6) as usize] |= 1u64 << (h & 63); }
#[inline] fn pop_bm(b: &Bitmap) -> u32 { b.iter().map(|w| w.count_ones()).sum() }
#[inline] fn band(a: &Bitmap, b: &Bitmap) -> Bitmap {
    let mut r = [0u64; WORDS]; for i in 0..WORDS { r[i] = a[i] & b[i]; } r
}
fn build_bitmap(chars: &[char]) -> Bitmap {
    let mut b = [0u64; WORDS];
    if chars.len() < N { return b; }
    for i in 0..=chars.len() - N { set_bit(&mut b, nhm_u16(&chars[i..i + N])); }
    b
}
fn build_bitmap_wrap(chars: &[char], start: usize, end: usize) -> Bitmap {
    let n = chars.len();
    if end <= n { return build_bitmap(&chars[start..end]); }
    let mut v: Vec<char> = Vec::with_capacity(end - start);
    v.extend_from_slice(&chars[start..n]);
    v.extend_from_slice(&chars[0..end - n]);
    build_bitmap(&v)
}
fn build_leaves(chars: &[char]) -> Vec<Bitmap> {
    let n = chars.len(); let seg_w = n / NSEG;
    (0..NSEG).map(|i| {
        let s = i * seg_w;
        let elen = if i == NSEG - 1 { n - i * seg_w } else { seg_w };
        build_bitmap_wrap(chars, s, s + elen)
    }).collect()
}
fn build_queries(chars: &[char]) -> Vec<(usize, usize, Bitmap)> {
    let n = chars.len();
    let mut qs = Vec::new();
    for i in 0..NSEG {
        for j in 0..QPS {
            let center = (2 * i + 1) * n / (2 * NSEG);
            let off = j * 31;
            let s = center.saturating_sub(20).saturating_add(off).min(n.saturating_sub(40));
            let e = (s + 40).min(n);
            if e > s + N {
                let qchars: Vec<char> = chars[s..e].to_vec();
                qs.push((i, (s + e) / 2, build_bitmap(&qchars)));
            }
        }
    }
    qs
}

// ── IDF² (E163a 互換) ────────────────────────────────────────────────
fn compute_idf2(leaves: &[Bitmap]) -> Vec<u64> {
    let v = WORDS * 64;
    let mut df = vec![0u32; v];
    for b in leaves {
        for w_idx in 0..WORDS {
            let mut w = b[w_idx];
            while w != 0 {
                let bit = w.trailing_zeros() as usize;
                df[w_idx * 64 + bit] += 1;
                w &= w - 1;
            }
        }
    }
    df.iter().map(|&d| {
        if d == 0 { 0 }
        else {
            let r = (NSEG as u32 / d).max(1);
            let lg = r.ilog2().max(1) as u64;
            lg * lg
        }
    }).collect()
}

// ── Gram 行列 (E163a 互換) ───────────────────────────────────────────
fn gram_doc(leaves: &[Bitmap]) -> [[u64; NSEG]; NSEG] {
    let mut g = [[0u64; NSEG]; NSEG];
    for i in 0..NSEG {
        for j in i..NSEG {
            let mut p = 0u64;
            for w in 0..WORDS { p += (leaves[i][w] & leaves[j][w]).count_ones() as u64; }
            g[i][j] = p; g[j][i] = p;
        }
    }
    g
}
fn gram_idf(leaves: &[Bitmap], idf2: &[u64]) -> [[u64; NSEG]; NSEG] {
    let mut g = [[0u64; NSEG]; NSEG];
    for i in 0..NSEG {
        for j in i..NSEG {
            let mut p = 0u64;
            for w in 0..WORDS {
                let mut x = leaves[i][w] & leaves[j][w];
                while x != 0 {
                    let bit = x.trailing_zeros() as usize;
                    p += idf2[w * 64 + bit];
                    x &= x - 1;
                }
            }
            g[i][j] = p; g[j][i] = p;
        }
    }
    g
}

// ── Power Iteration (E163a 互換, 整数のみ) ───────────────────────────
#[derive(Clone, Debug)]
struct EigPair {
    sigma_num: i128,
    sigma_den: i128,
    eigvec: [i128; NSEG],
    overflow_safe: bool,
}
fn matvec(g: &[[i128; NSEG]; NSEG], v: &[i128; NSEG]) -> ([i128; NSEG], bool) {
    let mut out = [0i128; NSEG];
    let mut safe = true;
    for i in 0..NSEG {
        let mut s: i128 = 0;
        for j in 0..NSEG {
            match g[i][j].checked_mul(v[j]) {
                Some(p) => match s.checked_add(p) {
                    Some(ns) => s = ns,
                    None => { safe = false; s = s.saturating_add(p); }
                },
                None => { safe = false; }
            }
        }
        out[i] = s;
    }
    (out, safe)
}
fn renormalize(v: &mut [i128; NSEG]) {
    let max_abs = v.iter().map(|x| x.unsigned_abs()).max().unwrap_or(1);
    if max_abs == 0 { return; }
    let bits = 128 - max_abs.leading_zeros() as i32;
    let target = SCALE_BITS as i32 + 4;
    let shift = (bits - target).max(0);
    if shift > 0 { for x in v.iter_mut() { *x >>= shift; } }
}
fn power_iter(g: &[[i128; NSEG]; NSEG]) -> EigPair {
    let mut v = [SCALE; NSEG];
    let mut overflow_safe = true;
    for _ in 0..POWER_ITERS {
        let (mut nv, safe) = matvec(g, &v);
        overflow_safe = overflow_safe && safe;
        renormalize(&mut nv);
        v = nv;
    }
    let mut num: i128 = 0;
    let mut den: i128 = 0;
    for i in 0..NSEG {
        den = den.saturating_add(v[i].saturating_mul(v[i]));
        let mut row: i128 = 0;
        for j in 0..NSEG { row = row.saturating_add(g[i][j].saturating_mul(v[j])); }
        num = num.saturating_add(v[i].saturating_mul(row));
    }
    EigPair { sigma_num: num, sigma_den: den.max(1), eigvec: v, overflow_safe }
}
fn deflate(g: &mut [[i128; NSEG]; NSEG], ep: &EigPair) {
    let mut vv: i128 = 0;
    for i in 0..NSEG { vv = vv.saturating_add(ep.eigvec[i].saturating_mul(ep.eigvec[i])); }
    if vv == 0 { return; }
    let den = ep.sigma_den.saturating_mul(vv).max(1);
    for i in 0..NSEG {
        for j in 0..NSEG {
            let num = ep.sigma_num.saturating_mul(ep.eigvec[i]).saturating_mul(ep.eigvec[j]);
            g[i][j] -= num / den;
        }
    }
}
fn top_k(g_in: &[[u64; NSEG]; NSEG]) -> (Vec<EigPair>, bool) {
    let mut g: [[i128; NSEG]; NSEG] = [[0; NSEG]; NSEG];
    for i in 0..NSEG { for j in 0..NSEG { g[i][j] = g_in[i][j] as i128; } }
    let mut out = Vec::new();
    let mut all_safe = true;
    for _ in 0..TOP_K {
        let ep = power_iter(&g);
        all_safe = all_safe && ep.overflow_safe;
        if ep.sigma_num.abs() <= 1 { break; }
        deflate(&mut g, &ep);
        out.push(ep);
    }
    (out, all_safe)
}
fn sigma_int(p: &EigPair) -> i128 { p.sigma_num / p.sigma_den.max(1) }

// ── Tropical SVD (E163d 互換, greedy rank-1 deflation) ───────────────
fn tropical_inner(a: &[i64], b: &[i64]) -> i64 {
    a.iter().zip(b).map(|(x, y)| x.saturating_add(*y)).max().unwrap_or(i64::MIN)
}
fn tropical_matmul(u: &[Vec<i64>], v: &[Vec<i64>], rows: usize, cols: usize) -> Vec<Vec<i64>> {
    let k = v.len();
    let mut out = vec![vec![i64::MIN; cols]; rows];
    for i in 0..rows {
        for j in 0..cols {
            let v_col: Vec<i64> = (0..k).map(|l| v[l][j]).collect();
            out[i][j] = tropical_inner(&u[i], &v_col);
        }
    }
    out
}
struct Factorization {
    u: Vec<Vec<i64>>,
    v: Vec<Vec<i64>>,
    #[allow(dead_code)] current: Vec<Vec<i64>>,
    #[allow(dead_code)] k_nontrivial: usize,
}
fn build_score_matrix(qs: &[(usize, usize, Bitmap)], leaves: &[Bitmap]) -> Vec<Vec<i64>> {
    qs.iter().map(|(_, _, qb)| {
        leaves.iter().map(|s| pop_bm(&band(qb, s)) as i64).collect()
    }).collect()
}
fn tropical_factorize(a: &[Vec<i64>], k_max: usize) -> Factorization {
    let v_dim = a.len();
    let n_dim = if v_dim == 0 { 0 } else { a[0].len() };
    let mut current = vec![vec![0i64; n_dim]; v_dim];
    let mut u_cols: Vec<Vec<i64>> = vec![vec![0i64; v_dim]];
    let mut v_rows: Vec<Vec<i64>> = vec![vec![0i64; n_dim]];
    let mut k_nontrivial = 0usize;
    for _ in 0..k_max {
        let mut best_j: usize = 0;
        let mut best_sum: i64 = i64::MIN;
        for j in 0..n_dim {
            let s: i64 = (0..v_dim).map(|i| a[i][j] - current[i][j]).sum();
            if s > best_sum { best_sum = s; best_j = j; }
        }
        if best_sum <= 0 { break; }
        let u_col: Vec<i64> = (0..v_dim).map(|i| a[i][best_j] - current[i][best_j]).collect();
        let mut v_row = vec![0i64; n_dim];
        for j in 0..n_dim {
            v_row[j] = (0..v_dim).map(|i| a[i][j] - current[i][j] - u_col[i]).min().unwrap_or(0);
        }
        for i in 0..v_dim {
            for j in 0..n_dim {
                let cand = u_col[i].saturating_add(v_row[j]);
                if cand > current[i][j] { current[i][j] = cand; }
            }
        }
        u_cols.push(u_col);
        v_rows.push(v_row);
        k_nontrivial += 1;
    }
    let k_total = u_cols.len();
    let u: Vec<Vec<i64>> = (0..v_dim).map(|i|
        (0..k_total).map(|l| u_cols[l][i]).collect()
    ).collect();
    Factorization { u, v: v_rows, current, k_nontrivial }
}
fn argmax(row: &[i64]) -> usize {
    let mut bi = 0; let mut bv = row[0];
    for j in 1..row.len() { if row[j] > bv { bv = row[j]; bi = j; } }
    bi
}

// ── A6 評価: μ_top / μ_total (top 60% IDF² 質量集中度) ───────────────
// μ(S) = Σ_{v∈S} idf2[v]   とし、|S| = ceil(0.6 * 非ゼロ語彙数) を
// idf2 値の降順に取った集合とする。A6 PASS: μ_top / μ_total ≥ 0.6。
//
// (注) 本式は §6.2 A6 の上界 |S|·(ln((N+1)/2)+1)² を直接検証していないが、
// 付録 D の PASS 条件 「4 コーパスで μ_top/μ_total ≥ 0.6」 の運用化である。
fn mu_concentration(idf2: &[u64]) -> (u128, u128, u32, u32) {
    let mut nz: Vec<u64> = idf2.iter().copied().filter(|&x| x > 0).collect();
    nz.sort_by(|a, b| b.cmp(a));
    let total: u128 = nz.iter().map(|&x| x as u128).sum();
    let nz_count = nz.len() as u32;
    let s_size = (((nz_count as u64) * 6 + 9) / 10) as usize; // ceil(0.6 * nz_count)
    let top: u128 = nz.iter().take(s_size).map(|&x| x as u128).sum();
    (top, total, s_size as u32, nz_count)
}

// ── コーパス読み込み ─────────────────────────────────────────────────
fn load_english() -> String {
    let p = "/home/runner/workspace/artifacts/bitrag/corpora/english_pride_prejudice.txt";
    fs::read_to_string(p).unwrap_or_else(|e| panic!("read {}: {}", p, e))
}

// ── ベースライン (既存 3 コーパス) との比較表 ───────────────────────
struct PriorResult {
    label: &'static str,
    sigma1_pct_doc_x100: u32, // σ_1²/Σ on G_doc, 中央値 (%×100)
    sigma1_pct_idf_x100: u32, // σ_1²/Σ on G_idf
    tropical_top1_pct: u32,   // tropical SVD k=8 AND argmax 一致率 (%)
}
const PRIOR: &[PriorResult] = &[
    // E163a/d の result.txt (offset=0) から取得した既知の値
    PriorResult { label: "法律 6 法",         sigma1_pct_doc_x100: 9348, sigma1_pct_idf_x100: 7656, tropical_top1_pct: 37 },
    PriorResult { label: "GitHub Rust",       sigma1_pct_doc_x100: 0,    sigma1_pct_idf_x100: 0,    tropical_top1_pct: 87 },
    PriorResult { label: "混合 (法律+Rust)",  sigma1_pct_doc_x100: 0,    sigma1_pct_idf_x100: 0,    tropical_top1_pct: 50 },
];

fn main() {
    println!("=== E164-OUT-START A6/A7/A8 反証ベンチ on 新コーパス ===\n");
    println!("  N={} WORDS={} NSEG={} TOP_K={} QPS={}", N, WORDS, NSEG, TOP_K, QPS);
    println!("  対象: English literature (Project Gutenberg #1342, Pride and Prejudice)");
    println!("  ファイル: corpora/english_pride_prejudice.txt (≤ 1 MB)\n");

    let text = load_english();
    let chars: Vec<char> = text.chars().collect();
    let n = chars.len();
    println!("  chars={}, seg_w={}\n", n, n / NSEG);

    let leaves = build_leaves(&chars);
    let pop_leaves: Vec<u32> = leaves.iter().map(pop_bm).collect();
    println!("  leaves popcount: {:?}", pop_leaves);

    // ── A8: σ_1²/Σ on G_doc, G_idf ─────────────────────────────────
    let idf2 = compute_idf2(&leaves);
    let g_doc = gram_doc(&leaves);
    let g_idf = gram_idf(&leaves, &idf2);
    let (doc_pairs, doc_safe) = top_k(&g_doc);
    let (idf_pairs, idf_safe) = top_k(&g_idf);
    let doc_sigs: Vec<i128> = doc_pairs.iter().map(sigma_int).collect();
    let idf_sigs: Vec<i128> = idf_pairs.iter().map(sigma_int).collect();
    let doc_total: i128 = doc_sigs.iter().map(|&s| s.saturating_mul(s)).sum::<i128>().max(1);
    let idf_total: i128 = idf_sigs.iter().map(|&s| s.saturating_mul(s)).sum::<i128>().max(1);
    let doc_pct = (doc_sigs[0].saturating_mul(doc_sigs[0]).saturating_mul(10000)) / doc_total;
    let idf_pct = (idf_sigs[0].saturating_mul(idf_sigs[0]).saturating_mul(10000)) / idf_total;

    println!("\n─── A8 検証 (Gram 第一固有方向支配): σ_1²/Σ ≥ 60% ───");
    println!("  G_doc 上位 σ_i: {:?}", doc_sigs);
    println!("  G_idf 上位 σ_i: {:?}", idf_sigs);
    println!("  σ_1²/Σ (G_doc) = {}.{:02}%   overflow-safe: {}",
        doc_pct / 100, doc_pct % 100, if doc_safe { "✓" } else { "✗" });
    println!("  σ_1²/Σ (G_idf) = {}.{:02}%   overflow-safe: {}",
        idf_pct / 100, idf_pct % 100, if idf_safe { "✓" } else { "✗" });
    let a8_doc_pass = doc_pct >= 6000;
    let a8_idf_pass = idf_pct >= 6000;
    println!("  A8 verdict: G_doc {}, G_idf {}",
        if a8_doc_pass { "PASS (≥60%)" } else { "FAIL (<60%, A8 反証)" },
        if a8_idf_pass { "PASS (≥60%)" } else { "FAIL (<60%, A8 反証)" });

    // ── A6: μ_top / μ_total ──────────────────────────────────────
    let (mu_top, mu_total, s_size, nz_count) = mu_concentration(&idf2);
    let mu_pct = if mu_total > 0 { (mu_top * 10000) / mu_total } else { 0 };
    println!("\n─── A6 検証 (測度有界性): μ_top60% / μ_total ≥ 60% ───");
    println!("  非ゼロ語彙数 = {}, |S| = ceil(0.6·V_nz) = {}", nz_count, s_size);
    println!("  μ_total = {}, μ_top = {}", mu_total, mu_top);
    println!("  μ_top / μ_total = {}.{:02}%", mu_pct / 100, mu_pct % 100);
    let a6_pass = mu_pct >= 6000;
    println!("  A6 verdict: {}",
        if a6_pass { "PASS (≥60%)" } else { "FAIL (<60%, A6 反証)" });

    // ── A7: tropical SVD k=8 AND argmax 復元率 ──────────────────
    let qs = build_queries(&chars);
    let v_dim = qs.len();
    let a = build_score_matrix(&qs, &leaves);
    let f4 = tropical_factorize(&a, 4);
    let f8 = tropical_factorize(&a, 8);
    let recon4 = tropical_matmul(&f4.u, &f4.v, v_dim, NSEG);
    let recon8 = tropical_matmul(&f8.u, &f8.v, v_dim, NSEG);
    let hit4 = (0..v_dim).filter(|&i| argmax(&a[i]) == argmax(&recon4[i])).count() as u32;
    let hit8 = (0..v_dim).filter(|&i| argmax(&a[i]) == argmax(&recon8[i])).count() as u32;
    let pct8 = if v_dim > 0 { 100 * hit8 as usize / v_dim } else { 0 };
    println!("\n─── A7 検証 (tropical rank 支配): k=8 で AND argmax 一致 ≥ 80% (Rust 87% パターン) ───");
    println!("  V (queries) = {}", v_dim);
    println!("  k=4: AND argmax 一致 = {}/{} ({}%)", hit4, v_dim,
        if v_dim > 0 { 100 * hit4 as usize / v_dim } else { 0 });
    println!("  k=8: AND argmax 一致 = {}/{} ({}%)", hit8, v_dim, pct8);
    let a7_pass = pct8 >= 80;
    println!("  A7 verdict: {}",
        if a7_pass { "PASS (≥80%, Rust パターン再現)" } else { "FAIL (<80%, A7 反証)" });

    // ── 比較表 ────────────────────────────────────────────────
    println!("\n══════ 既存 3 コーパス + 新コーパス 比較表 ══════");
    println!("  {:>22} │ {:>14} │ {:>14} │ {:>16}",
        "コーパス", "σ_1²/Σ G_doc", "σ_1²/Σ G_idf", "tropical k=8 top-1");
    for p in PRIOR {
        let d = if p.sigma1_pct_doc_x100 == 0 { "  (未集計)".to_string() }
                else { format!("{:>10}.{:02}%", p.sigma1_pct_doc_x100/100, p.sigma1_pct_doc_x100%100) };
        let f = if p.sigma1_pct_idf_x100 == 0 { "  (未集計)".to_string() }
                else { format!("{:>10}.{:02}%", p.sigma1_pct_idf_x100/100, p.sigma1_pct_idf_x100%100) };
        println!("  {:>22} │ {} │ {} │ {:>14}%", p.label, d, f, p.tropical_top1_pct);
    }
    println!("  {:>22} │ {:>10}.{:02}% │ {:>10}.{:02}% │ {:>14}%",
        "English (P&P, 新)",
        doc_pct/100, doc_pct%100, idf_pct/100, idf_pct%100, pct8);

    println!("\n══════ A6/A7/A8 verdict サマリ ══════");
    println!("  A6 (μ_top60% / μ_total ≥ 60%):    {}", if a6_pass { "PASS" } else { "FAIL → A6 反証" });
    println!("  A7 (tropical k=8 top-1 ≥ 80%):    {}", if a7_pass { "PASS" } else { "FAIL → A7 反証" });
    println!("  A8 (σ_1²/Σ ≥ 60%, G_doc & G_idf): {}",
        if a8_doc_pass && a8_idf_pass { "PASS"
        } else if a8_doc_pass { "PARTIAL (G_idf FAIL → A8 反証)"
        } else if a8_idf_pass { "PARTIAL (G_doc FAIL → A8 反証)"
        } else { "FAIL → A8 反証" });

    println!("\n=== E164-OUT-END ===");
}
