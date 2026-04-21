// E163e: Tropical SVD via (min, +) 半環 (E163d の双対)
//
// 目的: OR / XOR ルーティングのスコア行列を (min, +) 半環で因数化し、
//        E161 で「density 誘引」と特徴付けられた OR/XOR の代数構造を
//        E163d ((max,+) on AND) と並べて比較する。
//
//   A_OR [q, j] = popcount(Q_q OR  S_j)   (argmin で最小重複度の leaf を選ぶ)
//   A_XOR[q, j] = popcount(Q_q XOR S_j)   (argmin で最も類似 (= 対称差最小) な leaf)
//
// (min, +) 半環:
//   ⊕ : (UV)[i,j] = min_l (U[i,l] + V[l,j])
//   ⊗ : 加算 (整数)
//
// アルゴリズム: greedy rank-1 deflation (Cuninghame-Green の双対)
//   各 rank l で:
//     1. 残差 R[i,j] = current[i,j] - A[i,j] が最大の列 j* を pivot 選択
//     2. u_l[i] = A[i, j*]                      (pivot 列を完全カバー: u+0 = A)
//     3. v_l[j] = max_i (A[i,j] - u_l[i])       (Schur 補, super-approximation 保証)
//     4. current[i,j] = min(current[i,j], u_l[i] + v_l[j])
//   不変条件: U[i,l] + V[l,j] ≥ A[i,j] ∀ i,j  → min_l ≥ A[i,j] (super-approximation)
//
// 評価:
//   - max-error    = max_{i,j} |A[i,j] - current[i,j]|
//   - sum-error    = Σ_{i,j} (current[i,j] - A[i,j])
//   - argmin 一致率 = Σ_i [argmin_j A[i,j] == argmin_j current[i,j]] / V
//   - Kendall τ     = (concordant - discordant) per-mille
//
// 浮動小数: 一切なし。i64 と u32 のみ。

use std::collections::BTreeSet;
use std::fs;

const N: usize = 4;
const WORDS: usize = 1024;
const NSEG: usize = 8;
const QPS: usize = 2;          // queries per segment

type Bitmap = [u64; WORDS];

fn nhm_u16(s: &[char]) -> u16 {
    let mut h: u64 = 0xcbf29ce484222325;
    for &c in s { h ^= c as u64; h = h.wrapping_mul(0x100000001b3); }
    ((h ^ (h >> 32) ^ (h >> 16)) & 0xffff) as u16
}
#[inline] fn set_bit(b: &mut Bitmap, h: u16) { b[(h >> 6) as usize] |= 1u64 << (h & 63); }
#[inline] fn pop_bm(b: &Bitmap) -> u32 { b.iter().map(|w| w.count_ones()).sum() }
#[inline] fn bor(a: &Bitmap, b: &Bitmap) -> Bitmap {
    let mut r = [0u64; WORDS]; for i in 0..WORDS { r[i] = a[i] | b[i]; } r
}
#[inline] fn bxor(a: &Bitmap, b: &Bitmap) -> Bitmap {
    let mut r = [0u64; WORDS]; for i in 0..WORDS { r[i] = a[i] ^ b[i]; } r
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

// クエリ生成 (E163d と同一)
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

// ── スコア行列構築 ──────────────────────────────────────────────────
// A_OR [q, j] = popcount(Q_q OR  S_j)
// A_XOR[q, j] = popcount(Q_q XOR S_j)
fn build_or_matrix(qs: &[(usize, usize, Bitmap)], leaves: &[Bitmap]) -> Vec<Vec<i64>> {
    qs.iter().map(|(_, _, qb)| {
        leaves.iter().map(|s| pop_bm(&bor(qb, s)) as i64).collect()
    }).collect()
}
fn build_xor_matrix(qs: &[(usize, usize, Bitmap)], leaves: &[Bitmap]) -> Vec<Vec<i64>> {
    qs.iter().map(|(_, _, qb)| {
        leaves.iter().map(|s| pop_bm(&bxor(qb, s)) as i64).collect()
    }).collect()
}

// ── (min, +) Tropical プリミティブ ──────────────────────────────────
// 内積: min_k (a[k] + b[k])
fn tropical_inner_min(a: &[i64], b: &[i64]) -> i64 {
    a.iter().zip(b).map(|(x, y)| x.saturating_add(*y)).min().unwrap_or(i64::MAX)
}
// 行列積 (UV)[i,j] = min_k (U[i,k] + V[k,j])
fn tropical_matmul_min(u: &[Vec<i64>], v: &[Vec<i64>], rows: usize, cols: usize) -> Vec<Vec<i64>> {
    let k = v.len();
    let mut out = vec![vec![i64::MAX; cols]; rows];
    for i in 0..rows {
        for j in 0..cols {
            let v_col: Vec<i64> = (0..k).map(|l| v[l][j]).collect();
            out[i][j] = tropical_inner_min(&u[i], &v_col);
        }
    }
    out
}

// ── Greedy rank-1 deflation ((min, +) 双対) ─────────────────────
// current[i,j] を ceiling = max(A) で初期化 (A の上界, super-approx の安全な開始点)。
// bias rank-0: u ≡ 0, v ≡ ceiling   → tropical_matmul_min に陽に含めることで
// tropical_matmul_min(U, V) == current が厳密に成立する。
//
// 返り値の U/V は (k_used + 1) 個のランクを持つ。先頭が bias、後続が
// greedy で追加した残差由来の rank。k_max は **non-bias rank の上限**。
struct Factorization {
    u: Vec<Vec<i64>>,        // V×(k_used+1)
    v: Vec<Vec<i64>>,        // (k_used+1)×N
    current: Vec<Vec<i64>>,  // V×N  (= tropical_matmul_min(U, V))
    k_nontrivial: usize,     // bias を除いた greedy rank 数
    ceiling: i64,            // bias 値
}
fn tropical_factorize_min(a: &[Vec<i64>], k_max: usize) -> Factorization {
    let v_dim = a.len();
    let n_dim = if v_dim == 0 { 0 } else { a[0].len() };
    let ceiling: i64 = a.iter().flatten().copied().max().unwrap_or(0);
    let mut current = vec![vec![ceiling; n_dim]; v_dim];

    // bias rank-0: u ≡ 0, v ≡ ceiling  → min(ceiling, others) を表現
    let mut u_cols: Vec<Vec<i64>> = vec![vec![0i64; v_dim]];
    let mut v_rows: Vec<Vec<i64>> = vec![vec![ceiling; n_dim]];

    let mut k_nontrivial = 0usize;
    for _ in 0..k_max {
        // pivot 列 j*: 残差合計 (current - A) が最大
        let mut best_j: usize = 0;
        let mut best_sum: i64 = i64::MIN;
        for j in 0..n_dim {
            let s: i64 = (0..v_dim).map(|i| current[i][j] - a[i][j]).sum();
            if s > best_sum { best_sum = s; best_j = j; }
        }
        if best_sum <= 0 { break; }

        // u[i] = A[i, j*]   → u[i] + v[j*] (with v[j*]=0) = A[i, j*]   (pivot 列を完全カバー)
        let u_col: Vec<i64> = (0..v_dim).map(|i| a[i][best_j]).collect();
        // v[j] = max_i (A[i,j] - u[i])   → u[i] + v[j] ≥ A[i,j] ∀ i  (super-approx 保証)
        let mut v_row = vec![0i64; n_dim];
        for j in 0..n_dim {
            v_row[j] = (0..v_dim).map(|i| a[i][j] - u_col[i]).max().unwrap_or(0);
        }
        debug_assert_eq!(v_row[best_j], 0);

        // current[i,j] = min(current[i,j], u[i] + v[j])
        // 不変条件: u[i] + v[j] ≥ A[i,j]  かつ  bias ceiling がすでに current に格納済み
        //           → tropical_matmul_min(U+u, V+v)[i,j]
        //               = min( min_{l in stored} (u_l[i]+v_l[j]),  u[i]+v[j] )
        //               = min( current[i,j],                       u[i]+v[j] )
        //               = new current[i,j]
        for i in 0..v_dim {
            for j in 0..n_dim {
                let cand = u_col[i].saturating_add(v_row[j]);
                if cand < current[i][j] { current[i][j] = cand; }
            }
        }
        u_cols.push(u_col);
        v_rows.push(v_row);
        k_nontrivial += 1;
    }

    // u_cols (列) → U[i][l] 形式に転置
    let k_total = u_cols.len();   // = k_nontrivial + 1 (bias を含む)
    let u: Vec<Vec<i64>> = (0..v_dim).map(|i|
        (0..k_total).map(|l| u_cols[l][i]).collect()
    ).collect();
    Factorization { u, v: v_rows, current, k_nontrivial, ceiling }
}

// ── 評価指標 ──────────────────────────────────────────────────────
fn max_abs_error(a: &[Vec<i64>], c: &[Vec<i64>]) -> i64 {
    let mut m: i64 = 0;
    for i in 0..a.len() {
        for j in 0..a[i].len() {
            let d = (a[i][j] - c[i][j]).abs();
            if d > m { m = d; }
        }
    }
    m
}
// 符号付き super-approx 残差 Σ (current - A)
// 不変条件 current ≥ A により非負であり |A - current| と数値一致するが、
// 「(min,+) は上方近似」という意味論を残すため signed のまま定義する。
fn sum_error(a: &[Vec<i64>], c: &[Vec<i64>]) -> i64 {
    let mut s: i64 = 0;
    for i in 0..a.len() {
        for j in 0..a[i].len() {
            let d = c[i][j] - a[i][j];
            debug_assert!(d >= 0, "super-approx invariant 違反: current[{},{}]={} < A={}",
                i, j, c[i][j], a[i][j]);
            s += d;
        }
    }
    s
}
fn argmin(row: &[i64]) -> usize {
    let mut bi = 0; let mut bv = row[0];
    for j in 1..row.len() { if row[j] < bv { bv = row[j]; bi = j; } }
    bi
}
fn top1_match_min(a: &[Vec<i64>], c: &[Vec<i64>]) -> u32 {
    a.iter().zip(c).filter(|(ar, cr)| argmin(ar) == argmin(cr)).count() as u32
}

// Kendall τ: sign(da) と sign(dc) の比較は (max, min) どちらでも同じ
// (大小関係の保存度を測る指標であり、ranking 方向に非依存)
fn kendall_tau_permille(a: &[Vec<i64>], c: &[Vec<i64>]) -> (i64, u32, u32, u32) {
    let mut con: u32 = 0;
    let mut dis: u32 = 0;
    let mut nontied: u32 = 0;
    let n = if a.is_empty() { 0 } else { a[0].len() };
    for i in 0..a.len() {
        for j1 in 0..n {
            for j2 in (j1 + 1)..n {
                let da = a[i][j1] - a[i][j2];
                let dc = c[i][j1] - c[i][j2];
                if da == 0 { continue; }
                nontied += 1;
                if (da > 0 && dc > 0) || (da < 0 && dc < 0) { con += 1; }
                else if (da > 0 && dc < 0) || (da < 0 && dc > 0) { dis += 1; }
            }
        }
    }
    let permille = if nontied == 0 { 0 } else {
        (con as i64 - dis as i64) * 1000 / nontied as i64
    };
    (permille, con, dis, nontied)
}

// ── 1 行列 (OR or XOR) 処理 ──────────────────────────────────────
fn run_matrix(op_label: &str, a: &[Vec<i64>], qs: &[(usize, usize, Bitmap)], ks: &[usize]) {
    let v_dim = a.len();
    let max_a = a.iter().flatten().copied().max().unwrap_or(0);
    let min_a = a.iter().flatten().copied().min().unwrap_or(0);
    let sum_a: i64 = a.iter().flatten().sum();
    println!("\n────── 演算子: {} ──────", op_label);
    println!("  A_{} ∈ ℤ^{{{}×{}}}: range [{}, {}], sum={}",
        op_label, v_dim, NSEG, min_a, max_a, sum_a);

    println!("    {:>3} │ {:>10} │ {:>10} │ {:>10} │ {:>14} │ {:>14}",
        "k", "rank(used)", "max-err", "sum-err", "argmin 一致", "Kendall τ ‰");
    let mut prev_max: i64 = i64::MAX;
    let mut prev_sum: i64 = i64::MAX;
    let mut mono_max_ok = true;
    let mut mono_sum_ok = true;
    let mut last_factorization: Option<Factorization> = None;
    let mut last_k = 0usize;

    for &k in ks {
        let f = tropical_factorize_min(a, k);
        let used = f.k_nontrivial;

        // tropical_matmul_min で再構成し current と厳密一致を確認
        // かつ super-approximation 不変条件 (recon ≥ A) を陽に検査する。
        let recon = tropical_matmul_min(&f.u, &f.v, v_dim, NSEG);
        for i in 0..v_dim {
            for j in 0..NSEG {
                assert_eq!(recon[i][j], f.current[i][j],
                    "tropical_matmul_min(U,V) と current が不一致 (i={}, j={}, k={})", i, j, k);
                assert!(recon[i][j] >= a[i][j],
                    "super-approx 不変条件違反: recon[{},{}]={} < A={} (k={})",
                    i, j, recon[i][j], a[i][j], k);
            }
        }

        let max_e = max_abs_error(a, &recon);
        let sum_e = sum_error(a, &recon);
        let t1 = top1_match_min(a, &recon);
        let (tau, con, dis, nontied) = kendall_tau_permille(a, &recon);
        println!("    {:>3} │ {:>10} │ {:>10} │ {:>10} │   {:>3}/{:<3} ({:>3}%) │ {:>+5}‰ ({}/{} 非tied)",
            k, used, max_e, sum_e, t1, v_dim,
            if v_dim > 0 { 100 * t1 as usize / v_dim } else { 0 },
            tau, con + dis, nontied);
        if max_e > prev_max { mono_max_ok = false; }
        if sum_e > prev_sum { mono_sum_ok = false; }
        prev_max = max_e;
        prev_sum = sum_e;
        last_factorization = Some(f);
        last_k = k;
    }
    println!("  monotonicity (max-err 単調非増加): {}", if mono_max_ok { "✓" } else { "✗" });
    println!("  monotonicity (sum-err 単調非増加): {}", if mono_sum_ok { "✓" } else { "✗" });

    if let Some(f) = last_factorization {
        let recon = tropical_matmul_min(&f.u, &f.v, v_dim, NSEG);
        println!("\n  ─── {} ルーティング再現精度 (k={}, top-1 argmin 一致) ───",
            op_label, last_k);
        let mut hit = 0u32; let mut miss_examples: Vec<(usize, usize, usize, usize)> = Vec::new();
        for i in 0..v_dim {
            let pred_a = argmin(&a[i]);
            let pred_f = argmin(&recon[i]);
            if pred_a == pred_f { hit += 1; }
            else if miss_examples.len() < 5 {
                miss_examples.push((i, qs[i].1, pred_a, pred_f));
            }
        }
        println!("    {}_orig argmin ≡ tropical-recon argmin : {}/{} = {}%",
            op_label, hit, v_dim, if v_dim > 0 { 100 * hit as usize / v_dim } else { 0 });
        if !miss_examples.is_empty() {
            println!("    不一致サンプル (≤5):");
            for (i, src, pa, pf) in miss_examples {
                println!("      q{:>2} src={:<8} : {}→leaf{}, tropical→leaf{}",
                    i, src, op_label, pa, pf);
            }
        }

        // スコア比較表
        let n_show = 4.min(v_dim);
        println!("\n  ─── スコア比較 (上 {} クエリ): A[i,:] 対 (U⊕V)[i,:] ───", n_show);
        print!("    {:>3} │", "qi");
        for j in 0..NSEG { print!(" {:>4}", format!("L{}", j)); }
        println!(" │ src");
        for i in 0..n_show {
            print!("    q{:>2} │", i);
            for j in 0..NSEG { print!(" {:>4}", a[i][j]); }
            println!(" │ A_{}", op_label);
            print!("        │");
            for j in 0..NSEG { print!(" {:>4}", recon[i][j]); }
            println!(" │ U⊕V (k={})", last_k);
            print!("        │");
            for j in 0..NSEG {
                let d = recon[i][j] - a[i][j];
                print!(" {:>+4}", d);
            }
            println!(" │ Δ (= 上方差)");
        }

        // rank 解釈
        let kk = f.v.len();
        println!("\n  ─── 因数 (rank l) 解釈: V[l,:] (leaf アクティベーション), U[:,l] 統計 ───");
        println!("    (l=0 は bias rank: u≡0, v≡{} (= ceiling); tropical_min の天井)", f.ceiling);
        for l in 0..kk.min(9) {
            let u_col: Vec<i64> = (0..v_dim).map(|i| f.u[i][l]).collect();
            let nz: BTreeSet<usize> = (0..v_dim).filter(|&i| u_col[i] > 0).collect();
            let u_max = u_col.iter().max().copied().unwrap_or(0);
            let u_min = u_col.iter().min().copied().unwrap_or(0);
            let u_sum: i64 = u_col.iter().sum();
            let tag = if l == 0 { " [bias]" } else { "" };
            println!("    rank {:>2}{} │ V[{}]={:?} │ U_col: nz={}, range=[{}, {}], sum={}",
                l, tag, l, f.v[l], nz.len(), u_min, u_max, u_sum);
        }
    }
}

// ── 1 コーパス処理 ────────────────────────────────────────────────
fn run_corpus(label: &str, text: &str, ks: &[usize]) {
    let chars: Vec<char> = text.chars().collect();
    let n = chars.len();
    let seg_w = n / NSEG;
    println!("\n══════ コーパス: {} (chars={}, seg_w={}) ══════", label, n, seg_w);

    let leaves = build_leaves(&chars);
    let qs = build_queries(&chars);
    let v_dim = qs.len();
    let pop_leaves: Vec<u32> = leaves.iter().map(pop_bm).collect();
    let pop_q: Vec<u32> = qs.iter().map(|(_, _, q)| pop_bm(q)).collect();
    println!("  leaves popcount: {:?}", pop_leaves);
    println!("  queries: V={} (各 leaf 中央付近 {} 個), pop(Q) range: [{}, {}]",
        v_dim, QPS,
        pop_q.iter().min().unwrap_or(&0), pop_q.iter().max().unwrap_or(&0));

    let a_or = build_or_matrix(&qs, &leaves);
    let a_xor = build_xor_matrix(&qs, &leaves);
    run_matrix("OR",  &a_or,  &qs, ks);
    run_matrix("XOR", &a_xor, &qs, ks);
}

// ── コーパス読み込み (E163d と同一) ────────────────────────────────
fn load_law() -> String {
    let dir = "/home/runner/workspace/artifacts/bitrag/experiment-135/data";
    let names = ["kenpo", "minpo", "shoho", "keiho", "minso", "keiso"];
    let mut s = String::new();
    for n in names {
        let p = format!("{}/{}.txt", dir, n);
        let t = fs::read_to_string(&p).unwrap_or_else(|e| panic!("read {}: {}", p, e));
        s.push_str(&t); s.push('\n');
    }
    s
}
fn load_rust() -> String {
    let dir = "/home/runner/workspace/artifacts/bitrag/experiment-36/github_corpus";
    let repos = ["bore", "git-absorb", "htmlq", "starship", "xh"];
    let mut s = String::new();
    for r in repos {
        let sub = format!("{}/{}", dir, r);
        let mut entries: Vec<_> = fs::read_dir(&sub).unwrap()
            .filter_map(|e| e.ok()).map(|e| e.path()).collect();
        entries.sort();
        for p in entries {
            if p.extension().map(|e| e == "rs").unwrap_or(false) {
                if let Ok(t) = fs::read_to_string(&p) { s.push_str(&t); s.push('\n'); }
            }
        }
    }
    s
}
fn load_mixture() -> String { let mut s = load_law(); s.push('\n'); s.push_str(&load_rust()); s }

fn main() {
    println!("=== E163e-OUT-START Tropical SVD ((min,+) 半環, OR/XOR 双対) ===\n");
    println!("  Config: N={} WORDS={} NSEG={} QPS={}", N, WORDS, NSEG, QPS);
    println!("  半環: (min, +)  ((U⊕V)[i,j] = min_l (U[i,l] + V[l,j]))");
    println!("  全演算: i64/u32/u64 整数, 浮動小数なし");
    println!("  アルゴリズム: greedy rank-1 deflation (Cuninghame-Green Schur 補集合, 双対版)");
    println!("  不変条件: U[i,l] + V[l,j] ≥ A[i,j] ∀ i,j (super-approximation)");
    println!("  入力: A_OR  [q,j] = popcount(Q_q OR  S_j)");
    println!("        A_XOR [q,j] = popcount(Q_q XOR S_j)");
    println!("  評価: max-err / sum-err / argmin 一致 / Kendall τ ‰ / OR/XOR ルーティング再現");

    let ks = [4usize, 8];
    let law = load_law();
    let rust = load_rust();
    let mix = load_mixture();
    run_corpus("法律 6法", &law, &ks);
    run_corpus("GitHub Rust", &rust, &ks);
    run_corpus("混合 (法律+Rust)", &mix, &ks);

    println!("\n=== E163e-OUT-END ===");
}
