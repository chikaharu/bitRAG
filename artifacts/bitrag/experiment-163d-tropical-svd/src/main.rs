// E163d: Tropical SVD via (max, +) 半環
//
// 目的: AND ルーティングのスコア行列 A ∈ ℤ^{V × N} (V=クエリ数, N=NSEG=8)
//        を tropical 因数化  A ≈ U ⊕ V  に分解する。
//        ⊕ : (UV)[i,j] = max_k (U[i,k] + V[k,j])  (tropical 行列積)
//
// アルゴリズム: Cuninghame-Green 風 greedy rank-1 deflation (整数版)
//   各 rank l で:
//     1. 残差 R[i,j] = A[i,j] - current[i,j] が最大の列 j* を pivot 選択
//     2. u_l[i] = R[i, j*]                       (pivot 列を完全カバー)
//     3. v_l[j] = min_i (R[i,j] - u_l[i])        (Schur complement, sub-approximation 保証)
//     4. current[i,j] = max(current[i,j], u_l[i] + v_l[j])
//   不変条件: current[i,j] ≤ A[i,j] ∀ i,j
//
// 評価:
//   - max-error    = max_{i,j} |A[i,j] - current[i,j]|
//   - sum-error    = Σ_{i,j} (A[i,j] - current[i,j])
//   - top-1 一致率 = Σ_i [argmax_j A[i,j] == argmax_j current[i,j]] / V
//   - Kendall τ     = (concordant - discordant) per-mille (整数比, leaf ペア (j1,j2) を集計)
//   - monotonicity = k 増加で max-error / sum-error 単調非増加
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

// クエリ生成 (E161 と互換: 各セグメント中央付近から QPS 個ずつ)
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
// A[q, j] = popcount(Q_q AND S_j)   (i64 で保持, 値 ≥ 0)
fn build_score_matrix(qs: &[(usize, usize, Bitmap)], leaves: &[Bitmap]) -> Vec<Vec<i64>> {
    qs.iter().map(|(_, _, qb)| {
        leaves.iter().map(|s| pop_bm(&band(qb, s)) as i64).collect()
    }).collect()
}

// ── Tropical プリミティブ ────────────────────────────────────────────
// 内積: max_k (a[k] + b[k])
fn tropical_inner(a: &[i64], b: &[i64]) -> i64 {
    a.iter().zip(b).map(|(x, y)| x.saturating_add(*y)).max().unwrap_or(i64::MIN)
}
// 行列積 (UV)[i,j] = max_k (U[i,k] + V[k,j]) = tropical_inner(U[i,:], V[:,j])
//   U: V×k (Vec<Vec<i64>>, U[i][l]),  V: k×N (Vec<Vec<i64>>, V[l][j])
fn tropical_matmul(u: &[Vec<i64>], v: &[Vec<i64>], rows: usize, cols: usize) -> Vec<Vec<i64>> {
    let k = v.len();
    let mut out = vec![vec![i64::MIN; cols]; rows];
    for i in 0..rows {
        for j in 0..cols {
            // V の列 j を取り出して tropical 内積を取る
            let v_col: Vec<i64> = (0..k).map(|l| v[l][j]).collect();
            out[i][j] = tropical_inner(&u[i], &v_col);
        }
    }
    out
}

// ── Greedy rank-1 deflation ──────────────────────────────────────
// current[i,j] を 0 で初期化 (A ≥ 0 なので 0 は安全な下限近似)。
// この「0 床」は (max,+) の代数的恒等元 (-∞) ではなく実数 0 なので、
// 因数化結果に **bias rank-0 (u≡0, v≡0)** を陽に含めることで
// tropical_matmul(U, V) == current が厳密に成立するようにする。
//
// 返り値の U/V は (k_used + 1) 個のランクを持つ。先頭が bias、後続が
// greedy で追加した残差由来の rank。k_max は **non-bias rank の上限**。
struct Factorization {
    u: Vec<Vec<i64>>,        // V×(k_used+1)
    v: Vec<Vec<i64>>,        // (k_used+1)×N
    current: Vec<Vec<i64>>,  // V×N  (= tropical_matmul(U, V))
    k_nontrivial: usize,     // bias を除いた greedy rank 数
}

// pivot 列の選択戦略
//   SumResidual : Σ_i (A[i,j] - current[i,j]) が最大の列
//   ColVariance: 残差列のサンプル分散が最大の列 (V*Σx² - (Σx)²)
//   RandomLcg  : 残差合計 > 0 の列から決定的 LCG で選択
#[derive(Copy, Clone, Debug)]
enum PivotStrategy { SumResidual, ColVariance, RandomLcg }

fn pick_pivot(strat: PivotStrategy, a: &[Vec<i64>], current: &[Vec<i64>], rng_state: &mut u64) -> Option<usize> {
    let v_dim = a.len();
    let n_dim = if v_dim == 0 { 0 } else { a[0].len() };
    // 各列の残差合計を計算 (打ち切り判定にも使う)
    let sums: Vec<i64> = (0..n_dim).map(|j|
        (0..v_dim).map(|i| a[i][j] - current[i][j]).sum::<i64>()
    ).collect();
    let max_sum = sums.iter().copied().max().unwrap_or(0);
    if max_sum <= 0 { return None; }
    match strat {
        PivotStrategy::SumResidual => {
            let mut bj = 0usize; let mut bv = i64::MIN;
            for j in 0..n_dim { if sums[j] > bv { bv = sums[j]; bj = j; } }
            Some(bj)
        }
        PivotStrategy::ColVariance => {
            let mut bj = 0usize; let mut bv = i64::MIN;
            for j in 0..n_dim {
                if sums[j] <= 0 { continue; }
                let mut s_sq: i64 = 0; let mut s: i64 = 0;
                for i in 0..v_dim {
                    let r = a[i][j] - current[i][j];
                    s += r; s_sq += r * r;
                }
                let var_num = (v_dim as i64) * s_sq - s * s;
                if var_num > bv { bv = var_num; bj = j; }
            }
            Some(bj)
        }
        PivotStrategy::RandomLcg => {
            // 残差合計が正の列のみが候補
            let cand: Vec<usize> = (0..n_dim).filter(|&j| sums[j] > 0).collect();
            if cand.is_empty() { return None; }
            // numerical recipes LCG
            *rng_state = rng_state.wrapping_mul(1664525).wrapping_add(1013904223);
            let idx = (*rng_state >> 32) as usize % cand.len();
            Some(cand[idx])
        }
    }
}

fn tropical_factorize_with(a: &[Vec<i64>], k_max: usize, strat: PivotStrategy, seed: u64) -> Factorization {
    let v_dim = a.len();
    let n_dim = if v_dim == 0 { 0 } else { a[0].len() };
    let mut current = vec![vec![0i64; n_dim]; v_dim];
    let mut u_cols: Vec<Vec<i64>> = vec![vec![0i64; v_dim]];
    let mut v_rows: Vec<Vec<i64>> = vec![vec![0i64; n_dim]];
    let mut k_nontrivial = 0usize;
    let mut rng_state: u64 = seed;
    for _ in 0..k_max {
        let best_j = match pick_pivot(strat, a, &current, &mut rng_state) {
            Some(j) => j, None => break,
        };
        let u_col: Vec<i64> = (0..v_dim).map(|i| a[i][best_j] - current[i][best_j]).collect();
        let mut v_row = vec![0i64; n_dim];
        for j in 0..n_dim {
            v_row[j] = (0..v_dim).map(|i| a[i][j] - current[i][j] - u_col[i]).min().unwrap_or(0);
        }
        debug_assert_eq!(v_row[best_j], 0);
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

fn tropical_factorize(a: &[Vec<i64>], k_max: usize) -> Factorization {
    let v_dim = a.len();
    let n_dim = if v_dim == 0 { 0 } else { a[0].len() };
    let mut current = vec![vec![0i64; n_dim]; v_dim];

    // bias rank-0: u ≡ 0, v ≡ 0  → max term = 0 を tropical_matmul に陽に含める
    let mut u_cols: Vec<Vec<i64>> = vec![vec![0i64; v_dim]];
    let mut v_rows: Vec<Vec<i64>> = vec![vec![0i64; n_dim]];

    let mut k_nontrivial = 0usize;
    for _ in 0..k_max {
        // pivot 列 j*: 残差合計が最大
        let mut best_j: usize = 0;
        let mut best_sum: i64 = i64::MIN;
        for j in 0..n_dim {
            let s: i64 = (0..v_dim).map(|i| a[i][j] - current[i][j]).sum();
            if s > best_sum { best_sum = s; best_j = j; }
        }
        if best_sum <= 0 { break; }

        // u[i] = A[i, j*] - current[i, j*]   (pivot 列での残差, ≥ 0)
        let u_col: Vec<i64> = (0..v_dim).map(|i| a[i][best_j] - current[i][best_j]).collect();
        // v[j] = min_i (A[i,j] - current[i,j] - u[i])   (Schur complement)
        let mut v_row = vec![0i64; n_dim];
        for j in 0..n_dim {
            v_row[j] = (0..v_dim).map(|i| a[i][j] - current[i][j] - u_col[i]).min().unwrap_or(0);
        }
        debug_assert_eq!(v_row[best_j], 0);

        // current[i,j] = max(current[i,j], u[i] + v[j])
        // 不変条件: u[i] + v[j] ≤ A[i,j] - current[i,j] ≤ A[i,j]  かつ
        //          bias 0 がすでに current に格納済みなので
        //          tropical_matmul(U+u, V+v)[i,j]
        //            = max( max_{l in stored} (u_l[i]+v_l[j]),  u[i]+v[j] )
        //            = max( current[i,j],                       u[i]+v[j] )
        //            = new current[i,j]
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

    // u_cols (列) → U[i][l] 形式に転置
    let k_total = u_cols.len();   // = k_nontrivial + 1 (bias を含む)
    let u: Vec<Vec<i64>> = (0..v_dim).map(|i|
        (0..k_total).map(|l| u_cols[l][i]).collect()
    ).collect();
    Factorization { u, v: v_rows, current, k_nontrivial }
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
fn sum_error(a: &[Vec<i64>], c: &[Vec<i64>]) -> i64 {
    let mut s: i64 = 0;
    for i in 0..a.len() {
        for j in 0..a[i].len() { s += (a[i][j] - c[i][j]).abs(); }
    }
    s
}
fn argmax(row: &[i64]) -> usize {
    let mut bi = 0; let mut bv = row[0];
    for j in 1..row.len() { if row[j] > bv { bv = row[j]; bi = j; } }
    bi
}
fn top1_match(a: &[Vec<i64>], c: &[Vec<i64>]) -> u32 {
    a.iter().zip(c).filter(|(ar, cr)| argmax(ar) == argmax(cr)).count() as u32
}

// Kendall τ: 全ペア (j1, j2) j1 < j2 について
//   sign(A[i,j1] - A[i,j2]) と sign(C[i,j1] - C[i,j2]) を比較
//   concordant: 同符号 (タイ含まず), discordant: 逆符号
//   結果は per-mille (1000 倍整数), value = (con - dis) * 1000 / total_nontied
//   total_nontied = a 側でタイでないペア数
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
                // dc == 0 はどちらでもない (タイ): con/dis どちらにも入れない
            }
        }
    }
    let permille = if nontied == 0 { 0 } else {
        (con as i64 - dis as i64) * 1000 / nontied as i64
    };
    (permille, con, dis, nontied)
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

    // ── スコア行列 A ──
    let a = build_score_matrix(&qs, &leaves);
    let max_a = a.iter().flatten().copied().max().unwrap_or(0);
    let min_a = a.iter().flatten().copied().min().unwrap_or(0);
    let sum_a: i64 = a.iter().flatten().sum();
    println!("  A ∈ ℤ^{{{}×{}}}: range [{}, {}], sum={}", v_dim, NSEG, min_a, max_a, sum_a);

    // ── 各 k で因数化 ──
    println!("\n─── Tropical 因数化 (greedy rank-1 deflation) ───");
    println!("    {:>3} │ {:>10} │ {:>10} │ {:>10} │ {:>14} │ {:>14}",
        "k", "rank(used)", "max-err", "sum-err", "top-1 一致", "Kendall τ ‰");
    let mut prev_max: i64 = i64::MAX;
    let mut prev_sum: i64 = i64::MAX;
    let mut mono_max_ok = true;
    let mut mono_sum_ok = true;
    let mut last_factorization: Option<Factorization> = None;
    let mut last_k = 0usize;

    for &k in ks {
        let f = tropical_factorize(&a, k);
        let used = f.k_nontrivial;

        // tropical_matmul で再構成し、greedy で蓄積した current と厳密一致を確認
        // (bias rank-0 が U/V に含まれているので max(0, ...) を取る必要がない)
        let recon = tropical_matmul(&f.u, &f.v, v_dim, NSEG);
        for i in 0..v_dim {
            for j in 0..NSEG {
                assert_eq!(recon[i][j], f.current[i][j],
                    "tropical_matmul(U,V) と current が不一致 (i={}, j={}, k={})", i, j, k);
            }
        }

        // 全評価指標は recon (= U⊕V) から算出する
        let max_e = max_abs_error(&a, &recon);
        let sum_e = sum_error(&a, &recon);
        let t1 = top1_match(&a, &recon);
        let (tau, con, dis, nontied) = kendall_tau_permille(&a, &recon);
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

    // ── AND ルーティング再現精度 (E161 互換) ──
    if let Some(f) = last_factorization {
        let recon = tropical_matmul(&f.u, &f.v, v_dim, NSEG);
        println!("\n─── AND ルーティング再現精度 (k={}, top-1 argmax 一致) ───", last_k);
        let mut hit = 0u32; let mut miss_examples: Vec<(usize, usize, usize, usize)> = Vec::new();
        for i in 0..v_dim {
            let pred_a = argmax(&a[i]);
            let pred_f = argmax(&recon[i]);
            if pred_a == pred_f { hit += 1; }
            else if miss_examples.len() < 5 {
                miss_examples.push((i, qs[i].1, pred_a, pred_f));
            }
        }
        println!("  AND_orig argmax ≡ tropical-recon argmax : {}/{} = {}%",
            hit, v_dim, if v_dim > 0 { 100 * hit as usize / v_dim } else { 0 });
        if !miss_examples.is_empty() {
            println!("  不一致サンプル (≤5):");
            for (i, src, pa, pf) in miss_examples {
                println!("    q{:>2} src={:<8} : AND→leaf{}, tropical→leaf{}", i, src, pa, pf);
            }
        }

        // ── スコア比較表 (最初の 4 query) ──
        let n_show = 4.min(v_dim);
        println!("\n─── スコア比較 (上 {} クエリ): A[i,:] 対 (U⊕V)[i,:] ───", n_show);
        print!("  {:>3} │", "qi");
        for j in 0..NSEG { print!(" {:>4}", format!("L{}", j)); }
        println!(" │ src");
        for i in 0..n_show {
            print!("  q{:>2} │", i);
            for j in 0..NSEG { print!(" {:>4}", a[i][j]); }
            println!(" │ A");
            print!("      │");
            for j in 0..NSEG { print!(" {:>4}", recon[i][j]); }
            println!(" │ U⊕V (k={})", last_k);
            print!("      │");
            for j in 0..NSEG {
                let d = a[i][j] - recon[i][j];
                print!(" {:>+4}", d);
            }
            println!(" │ Δ (= 損失)");
        }

        // ── topic (各 rank l) の解釈 ──
        // l=0 は bias rank (u≡0, v≡0); l≥1 が greedy で追加した実質 rank
        let kk = f.v.len();
        println!("\n─── 因数 (rank l) 解釈: V[l,:] (leaf アクティベーション), |U[:,l]| 統計 ───");
        println!("  (l=0 は bias rank: u≡0, v≡0; tropical_matmul の floor 0 を表現)");
        for l in 0..kk.min(9) {
            let u_col: Vec<i64> = (0..v_dim).map(|i| f.u[i][l]).collect();
            let nz: BTreeSet<usize> = (0..v_dim).filter(|&i| u_col[i] > 0).collect();
            let u_max = u_col.iter().max().copied().unwrap_or(0);
            let u_sum: i64 = u_col.iter().filter(|&&x| x > 0).sum();
            let tag = if l == 0 { " [bias]" } else { "" };
            println!("  rank {:>2}{} │ V[{}]={:?} │ U_col: nz={}, max={}, sum_pos={}",
                l, tag, l, f.v[l], nz.len(), u_max, u_sum);
        }
    }
}

// ── コーパス読み込み (E163c と同一) ────────────────────────────────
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

// ── A 行列を CSV 保存 (i64 整数, header あり) ─────────────────────
fn save_a_csv(path: &str, a: &[Vec<i64>]) {
    let mut s = String::new();
    let n = if a.is_empty() { 0 } else { a[0].len() };
    s.push_str("query");
    for j in 0..n { s.push_str(&format!(",L{}", j)); }
    s.push('\n');
    for (i, row) in a.iter().enumerate() {
        s.push_str(&format!("q{}", i));
        for v in row { s.push_str(&format!(",{}", v)); }
        s.push('\n');
    }
    fs::write(path, s).unwrap_or_else(|e| panic!("write {}: {}", path, e));
    println!("  saved: {}", path);
}

// ── 法律 corpus 用 拡張解析: k 拡張 × pivot 戦略 3 種 ────────────
fn run_law_extended(text: &str) {
    println!("\n══════ 拡張解析: 法律 corpus (k 拡張 × pivot 戦略) ══════");
    let chars: Vec<char> = text.chars().collect();
    let leaves = build_leaves(&chars);
    let qs = build_queries(&chars);
    let v_dim = qs.len();
    let a = build_score_matrix(&qs, &leaves);

    // A 行列を CSV 保存
    save_a_csv("results/A_law.csv", &a);

    let ks: [usize; 5] = [4, 8, 12, 16, 24];
    let strategies: [(PivotStrategy, &str, u64); 4] = [
        (PivotStrategy::SumResidual,  "sum-res",      0),
        (PivotStrategy::ColVariance,  "col-var",      0),
        (PivotStrategy::RandomLcg,    "random(s=1)",  1),
        (PivotStrategy::RandomLcg,    "random(s=42)", 42),
    ];

    println!("\n─── pivot 戦略別 sweep (法律 corpus) ───");
    println!("    {:>12} │ {:>3} │ {:>10} │ {:>10} │ {:>10} │ {:>14} │ {:>14}",
        "strategy", "k", "rank(used)", "max-err", "sum-err", "top-1 一致", "Kendall τ ‰");

    // 戦略 × k → top-1 一致率を保存 (saturation 判定用)
    let mut top1_table: Vec<Vec<u32>> = Vec::new();
    for (strat, name, seed) in strategies.iter() {
        let mut t1_row = Vec::new();
        for &k in &ks {
            let f = tropical_factorize_with(&a, k, *strat, *seed);
            let recon = tropical_matmul(&f.u, &f.v, v_dim, NSEG);
            let max_e = max_abs_error(&a, &recon);
            let sum_e = sum_error(&a, &recon);
            let t1 = top1_match(&a, &recon);
            let (tau, con, dis, nontied) = kendall_tau_permille(&a, &recon);
            println!("    {:>12} │ {:>3} │ {:>10} │ {:>10} │ {:>10} │   {:>3}/{:<3} ({:>3}%) │ {:>+5}‰ ({}/{} 非tied)",
                name, k, f.k_nontrivial, max_e, sum_e, t1, v_dim,
                if v_dim > 0 { 100 * t1 as usize / v_dim } else { 0 },
                tau, con + dis, nontied);
            t1_row.push(t1);
        }
        top1_table.push(t1_row);
    }

    // saturation 判定
    println!("\n─── 飽和判定 (top-1 一致率の k 依存) ───");
    println!("    {:>12} │{}", "strategy",
        ks.iter().map(|k| format!(" k={:>2} ", k)).collect::<String>());
    for (idx, (_strat, name, _seed)) in strategies.iter().enumerate() {
        print!("    {:>12} │", name);
        for &t1 in &top1_table[idx] { print!("  {:>3}/{:<2} ", t1, v_dim); }
        println!();
    }
    let max_t1: u32 = top1_table.iter().flatten().copied().max().unwrap_or(0);
    let best_at_nseg: u32 = top1_table.iter().map(|r| r[1]).max().unwrap_or(0); // k=8
    let best_at_24: u32 = top1_table.iter().map(|r| r[4]).max().unwrap_or(0);   // k=24
    println!("\n  max top-1 (全戦略×全 k 中の最良) = {}/{}", max_t1, v_dim);
    println!("  k=NSEG=8 best  = {}/{}", best_at_nseg, v_dim);
    println!("  k=24    best   = {}/{}", best_at_24, v_dim);
    let verdict = if best_at_24 > best_at_nseg + 1 {
        "k>NSEG で改善 → 法律 corpus は tropical rank > NSEG"
    } else if best_at_24 <= best_at_nseg + 1 && max_t1 < (v_dim as u32 * 2 / 3) {
        "k>>NSEG でも飽和 → tropical rank-deficient ではなく leaf 均質性が本質的限界"
    } else {
        "中間 (一部改善あり)"
    };
    println!("  → 結論: {}", verdict);
}

fn main() {
    println!("=== E163d-OUT-START Tropical SVD ((max,+) 半環) ===\n");
    println!("  Config: N={} WORDS={} NSEG={} QPS={}", N, WORDS, NSEG, QPS);
    println!("  半環: (max, +)  ((U⊕V)[i,j] = max_l (U[i,l] + V[l,j]))");
    println!("  全演算: i64/u32/u64 整数, 浮動小数なし");
    println!("  アルゴリズム: greedy rank-1 deflation (Cuninghame-Green Schur 補集合)");
    println!("  不変条件: U[i,l] + V[l,j] ≤ A[i,j] ∀ i,j (sub-approximation)");
    println!("  評価: max-err / sum-err / top-1 一致 / Kendall τ ‰ / AND ルーティング再現");

    let ks = [4usize, 8];
    let law = load_law();
    let rust = load_rust();
    let mix = load_mixture();
    run_corpus("法律 6法", &law, &ks);
    run_corpus("GitHub Rust", &rust, &ks);
    run_corpus("混合 (法律+Rust)", &mix, &ks);

    // Task #102 拡張: 法律 corpus を k ∈ {4,8,12,16,24} × pivot 戦略 3 種 で sweep
    run_law_extended(&law);

    println!("\n=== E163d-OUT-END ===");
}
