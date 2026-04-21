// E163a: 整数 Power Iteration on Gram (no float, no logarithm of floats)
//
// 目的:
//   3 コーパス (法律 / GitHub Rust / 混合) について、leaf bitmap 行列 B (NSEG×V) から
//   3 種の Gram 行列を構築し、上位 K=4 個の固有値・固有ベクトルを完全整数演算で求める。
//
//     G_doc  = B B^T                       NSEG×NSEG  popcount のみ
//     G_idf  = B diag(idf²) B^T            NSEG×NSEG  IDF² 重み付き
//     G_ngram= B^T B                       V×V        非ゼロスペクトルは G_doc と一致
//
// アルゴリズム:
//   1. v_0 = (1,...,1) << SCALE_BITS
//   2. v_{n+1} = G v_n           (i128 アキュムレータ)
//   3. max|v[i]| のビット長から右シフト量を決め、桁あふれを抑制 (bit-shift 正規化)
//   4. 64 反復後 Rayleigh: σ ≈ (v^T G v)/(v^T v)
//   5. Deflation: G ← G − (σ_num/σ_den) v v^T / (v^T v)  (整数で実行)
//
// 出力:
//   - 各コーパス × 各 Gram の上位 K=4 σ_i / 寄与率 σ_i² / Σσ_j²
//   - K=7 dyadic offset 平均
//   - E161 の OR 系 12.5% 壁 (= 1/NSEG ベースライン) との対応
//
// 浮動小数演算: 一切なし (run.sh で grep f32/f64 を assert)。

use std::fs;

const N: usize = 4;
const WORDS: usize = 1024;
const NSEG: usize = 8;
const K_OFFSETS: usize = 7;
const TOP_K: usize = 4;
const POWER_ITERS: usize = 64;

const SCALE_BITS: u32 = 14;
const SCALE: i128 = 1i128 << SCALE_BITS;
// 桁あふれ余裕: i128 は 127bit。SCALE_BITS=14 + ガード幅 で max|v| を抑え、
// 行列乗算 G v が i128 内に収まるよう正規化を行う。
// (renormalize() がシフト量を動的に決定するため定数は不要)

type Bitmap = [u64; WORDS];

fn nhm_u16(s: &[char]) -> u16 {
    let mut h: u64 = 0xcbf29ce484222325;
    for &c in s { h ^= c as u64; h = h.wrapping_mul(0x100000001b3); }
    ((h ^ (h >> 32) ^ (h >> 16)) & 0xffff) as u16
}
#[inline] fn set_bit(b: &mut Bitmap, h: u16) { b[(h >> 6) as usize] |= 1u64 << (h & 63); }
#[inline] fn pop_bm(b: &Bitmap) -> u32 { b.iter().map(|w| w.count_ones()).sum() }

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
fn dyadic_offsets_anti(seg_w: usize) -> Vec<usize> {
    vec![0, seg_w >> 7, seg_w >> 6, seg_w >> 5, seg_w >> 4, seg_w >> 3, seg_w >> 2]
}

fn build_leaves(chars: &[char], offset: usize) -> Vec<Bitmap> {
    let n = chars.len(); let seg_w = n / NSEG;
    (0..NSEG).map(|i| {
        let s = (offset + i * seg_w) % n;
        let elen = if i == NSEG - 1 { n - i * seg_w } else { seg_w };
        build_bitmap_wrap(chars, s, s + elen)
    }).collect()
}

// ── IDF² (整数 ilog2 ベース) ─────────────────────────────────────────────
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

// ── Gram 行列構築 ────────────────────────────────────────────────────────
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

// ── 整数 Power Iteration ────────────────────────────────────────────────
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
            // 桁あふれ検査
            let prod = g[i][j].checked_mul(v[j]);
            match prod {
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
    if shift > 0 {
        for x in v.iter_mut() { *x >>= shift; }
    }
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
    // Rayleigh
    let mut num: i128 = 0;
    let mut den: i128 = 0;
    for i in 0..NSEG {
        den = den.saturating_add(v[i].saturating_mul(v[i]));
        let mut row: i128 = 0;
        for j in 0..NSEG { row = row.saturating_add(g[i][j].saturating_mul(v[j])); }
        num = num.saturating_add(v[i].saturating_mul(row));
    }
    // Guard sign of σ
    let den_abs = den.max(1);
    let sigma_num = num;
    EigPair { sigma_num, sigma_den: den_abs, eigvec: v, overflow_safe }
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

// 整数平方根 (Newton 法、float 不使用)
fn isqrt_i128(x: i128) -> i128 {
    if x <= 0 { return 0; }
    let bits = 128 - (x as u128).leading_zeros();
    let mut s: i128 = 1i128 << ((bits / 2) + 1);
    loop {
        let ns = (s + x / s) / 2;
        if ns >= s { return s; }
        s = ns;
    }
}

// G_ngram = B^T B の上位 K 固有ペアを明示構築:
//   v_i ∈ R^NSEG (G_doc の固有ベクトル, 既算) → u_i = B^T v_i ∈ Z^V
//   代数恒等式: σ_i²(G_ngram) = σ_i²(G_doc) = ‖u_i‖²/‖v_i‖²
// アキュムレータは i128 (deflation 後の v_i は符号付きのため u128 単独では不足)。
// ただし符号付き加算における絶対値 envelope を u128 で同時追跡し、
// max|u[v]| < 2^127 (= i128::MAX) を「u128 境界一致」として明示検証する。
fn print_g_ngram(leaves: &[Bitmap], doc_pairs: &[EigPair]) -> bool {
    let v_dim = WORDS * 64;
    println!("─── G_ngram = B^T B (V×V={}, 明示展開 u_i = B^T v_i) ───", v_dim);
    let mut all_safe = true;
    let mut max_abs_global: u128 = 0;

    for (i, ep) in doc_pairs.iter().enumerate() {
        // u[v] = Σ_{j: bit v ∈ leaf_j} eigvec[j]
        let mut u: Vec<i128> = vec![0i128; v_dim];
        let mut safe = true;
        for j in 0..NSEG {
            let coef = ep.eigvec[j];
            for w_idx in 0..WORDS {
                let mut w = leaves[j][w_idx];
                while w != 0 {
                    let bit = w.trailing_zeros() as usize;
                    let pos = w_idx * 64 + bit;
                    match u[pos].checked_add(coef) {
                        Some(s) => u[pos] = s,
                        None => { safe = false; u[pos] = u[pos].saturating_add(coef); }
                    }
                    w &= w - 1;
                }
            }
        }
        all_safe = all_safe && safe;

        // ‖u‖², ‖v‖²
        let mut uu: i128 = 0;
        let mut max_abs: u128 = 0;
        for &x in &u {
            uu = uu.saturating_add(x.saturating_mul(x));
            let a = x.unsigned_abs();
            if a > max_abs { max_abs = a; }
        }
        if max_abs > max_abs_global { max_abs_global = max_abs; }
        let mut vv: i128 = 0;
        for &x in &ep.eigvec { vv = vv.saturating_add(x.saturating_mul(x)); }

        // Rayleigh quotient on G_doc は λ_i = σ_i²(B) を直接返すため、
        // ‖u‖²/‖v‖² = v^T B^T B v / v^T v = λ_i(G_doc) と数値一致するはず。
        let lam_est = if vv > 0 { uu / vv } else { 0 };
        let lam_doc = sigma_int(ep);
        let agree = (lam_est - lam_doc).unsigned_abs() <= 2; // 整数丸めで ±1 以内
        let sigma_b = isqrt_i128(lam_doc); // 参考: B 自体の特異値 σ_i(B)

        // 上位 16 個の |u[v]| (8 leaves の subset 構造により値の縮退が起きる点に注意)
        let mut idx: Vec<usize> = (0..v_dim).filter(|&p| u[p] != 0).collect();
        idx.sort_by(|&a, &b| u[b].unsigned_abs().cmp(&u[a].unsigned_abs()));
        idx.truncate(16);

        println!("    λ_{} 検証: ‖u‖²/‖v‖² = {}  vs  λ(G_doc) = {}   一致: {}   参考 σ_i(B) = √λ ≈ {}",
            i + 1, lam_est, lam_doc, if agree { "✓" } else { "✗" }, sigma_b);
        println!("      非ゼロ位置数 = {}  /  V = {}  (= |⋃_j leaf_j|)",
            u.iter().filter(|&&x| x != 0).count(), v_dim);
        print!("      top-16 |u_{}[v]| 位置:i128値 →", i + 1);
        for &p in &idx { print!(" [{}]={:+}", p, u[p]); }
        println!();
    }

    // u128 境界: 全 u_i の絶対値の最大が i128::MAX = 2^127 - 1 未満であることを明示
    let i128_max_u: u128 = i128::MAX as u128;
    let bound_ok = max_abs_global < i128_max_u;
    let bits_used = 128 - max_abs_global.leading_zeros();
    println!("    u128 envelope: max|u[v]| = {} (使用 bit 幅 = {}/127)  →  i128 域内: {}",
        max_abs_global, bits_used, if bound_ok { "✓" } else { "✗" });
    println!("    overflow-safe (checked_add 全パス): {}", if all_safe { "✓" } else { "✗" });
    println!();
    all_safe && bound_ok
}

fn print_gram_table(name: &str, g: &[[u64; NSEG]; NSEG]) {
    println!("─── {} (NSEG×NSEG, 整数) ───", name);
    print!("        "); for j in 0..NSEG { print!("{:>10}", format!("L{}", j)); } println!();
    for i in 0..NSEG {
        print!("    L{}  ", i);
        for j in 0..NSEG { print!("{:>10}", g[i][j]); }
        println!();
    }
}

fn print_spectrum(name: &str, pairs: &[EigPair], safe: bool) -> (i128, Vec<i128>) {
    let sigmas: Vec<i128> = pairs.iter().map(sigma_int).collect();
    let total_sq: i128 = sigmas.iter().map(|&s| s.saturating_mul(s)).sum::<i128>().max(1);
    println!("  {} 上位 K={} 固有値 (Power Iteration):", name, sigmas.len());
    println!("    {:>3} │ {:>14} │ {:>10} │ eigvec (右シフト後の整数)", "i", "σ_i", "σ_i²寄与率");
    for (i, p) in pairs.iter().enumerate() {
        let s = sigmas[i];
        let pct = (s.saturating_mul(s).saturating_mul(10000)) / total_sq;
        print!("    {:>3} │ {:>14} │ {:>7}.{:02}% │", i + 1, s, pct / 100, pct % 100);
        for &x in &p.eigvec { print!(" {:>+8}", x); }
        println!();
    }
    println!("    overflow-safe: {}", if safe { "✓ (i128 アキュムレータ内に収束)" } else { "✗ (再スケール推奨)" });
    println!();
    (total_sq, sigmas)
}

// ── コーパス読み込み ────────────────────────────────────────────────────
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
fn load_mixture() -> String {
    let mut s = load_law();
    s.push('\n');
    s.push_str(&load_rust());
    s
}

fn run_corpus(label: &str, text: &str) -> Vec<(String, i128, Vec<i128>)> {
    let chars: Vec<char> = text.chars().collect();
    let n = chars.len();
    let seg_w = n / NSEG;
    let offsets = dyadic_offsets_anti(seg_w);
    println!("\n══════ コーパス: {} (chars={}, seg_w={}) ══════", label, n, seg_w);
    println!("  K={} dyadic offsets = {:?}", K_OFFSETS, offsets);

    let mut summary: Vec<(String, i128, Vec<i128>)> = Vec::new();

    // offset=0 のみ詳細を出力、残りは寄与率の平均だけ集計
    let mut sum_doc_pct = vec![0i128; TOP_K];
    let mut sum_idf_pct = vec![0i128; TOP_K];
    let mut all_safe_doc = true;
    let mut all_safe_idf = true;

    for (k, &off) in offsets.iter().enumerate() {
        let leaves = build_leaves(&chars, off);
        let idf2 = compute_idf2(&leaves);
        let g_doc = gram_doc(&leaves);
        let g_idf = gram_idf(&leaves, &idf2);

        if k == 0 {
            println!("\n[offset k=0] leaves popcount = {:?}",
                leaves.iter().map(|b| pop_bm(b)).collect::<Vec<_>>());
            print_gram_table("G_doc", &g_doc);
            let (doc_pairs, doc_safe) = top_k(&g_doc);
            let (doc_total, doc_sigs) = print_spectrum("G_doc", &doc_pairs, doc_safe);
            print_gram_table("G_idf", &g_idf);
            let (idf_pairs, idf_safe) = top_k(&g_idf);
            let (idf_total, idf_sigs) = print_spectrum("G_idf", &idf_pairs, idf_safe);
            // G_ngram = B^T B の上位 K 固有ペア明示展開 (u_i = B^T v_i)
            let _ng_safe = print_g_ngram(&leaves, &doc_pairs);
            // 累積
            for i in 0..doc_sigs.len() {
                let pct = (doc_sigs[i].saturating_mul(doc_sigs[i]).saturating_mul(10000)) / doc_total.max(1);
                sum_doc_pct[i] += pct;
            }
            for i in 0..idf_sigs.len() {
                let pct = (idf_sigs[i].saturating_mul(idf_sigs[i]).saturating_mul(10000)) / idf_total.max(1);
                sum_idf_pct[i] += pct;
            }
            all_safe_doc = all_safe_doc && doc_safe;
            all_safe_idf = all_safe_idf && idf_safe;
            summary.push((format!("{}/G_doc", label), doc_total, doc_sigs));
            summary.push((format!("{}/G_idf", label), idf_total, idf_sigs));
        } else {
            let (doc_pairs, doc_safe) = top_k(&g_doc);
            let doc_sigs: Vec<i128> = doc_pairs.iter().map(sigma_int).collect();
            let doc_total: i128 = doc_sigs.iter().map(|&s| s.saturating_mul(s)).sum::<i128>().max(1);
            for i in 0..doc_sigs.len() {
                let pct = (doc_sigs[i].saturating_mul(doc_sigs[i]).saturating_mul(10000)) / doc_total;
                sum_doc_pct[i] += pct;
            }
            let (idf_pairs, idf_safe) = top_k(&g_idf);
            let idf_sigs: Vec<i128> = idf_pairs.iter().map(sigma_int).collect();
            let idf_total: i128 = idf_sigs.iter().map(|&s| s.saturating_mul(s)).sum::<i128>().max(1);
            for i in 0..idf_sigs.len() {
                let pct = (idf_sigs[i].saturating_mul(idf_sigs[i]).saturating_mul(10000)) / idf_total;
                sum_idf_pct[i] += pct;
            }
            all_safe_doc = all_safe_doc && doc_safe;
            all_safe_idf = all_safe_idf && idf_safe;
        }
    }

    println!("─── K={} オフセット平均 寄与率 ({}) ───", K_OFFSETS, label);
    println!("    {:>5} │ {:>15} │ {:>15}", "i", "σ_i²/Σ (G_doc)", "σ_i²/Σ (G_idf)");
    for i in 0..TOP_K {
        let d = sum_doc_pct[i] / K_OFFSETS as i128;
        let f = sum_idf_pct[i] / K_OFFSETS as i128;
        println!("    {:>5} │ {:>11}.{:02}% │ {:>11}.{:02}%", i + 1, d / 100, d % 100, f / 100, f % 100);
    }
    println!("    overflow-safe: G_doc={} G_idf={}",
        if all_safe_doc { "✓" } else { "✗" }, if all_safe_idf { "✓" } else { "✗" });

    summary
}

fn main() {
    println!("=== E163a-OUT-START 整数 Power Iteration on Gram ===\n");
    println!("  N={} WORDS={} ({} bit) NSEG={} K={} TOP_K={} POWER_ITERS={} SCALE_BITS={}",
        N, WORDS, WORDS * 64, NSEG, K_OFFSETS, TOP_K, POWER_ITERS, SCALE_BITS);
    // ベースライン 1/NSEG を整数百分率 (basis points) で表示
    let baseline_bp: u64 = 10000 / NSEG as u64;
    println!("  ベースライン (一様分布): 1/NSEG = {}.{:02}% (E161 OR/XOR/NOR が崩れた水準)\n",
        baseline_bp / 100, baseline_bp % 100);

    let law = load_law();
    let rust = load_rust();
    let mixture = load_mixture();

    let mut all_summary: Vec<(String, i128, Vec<i128>)> = Vec::new();
    all_summary.extend(run_corpus("法律 6法", &law));
    all_summary.extend(run_corpus("GitHub Rust", &rust));
    all_summary.extend(run_corpus("混合 (法律+Rust)", &mixture));

    println!("\n══════ E161 12.5% 壁との対応 ══════");
    println!("  E161 OR/XOR/NOR/XNOR/NAND の多数決一致率はおよそ 12.5% (= 1/NSEG)。");
    println!("  仮説: σ_1²/Σσ_j² が支配的 (≧60%) のとき、内積系スコアの argmax/argmin は");
    println!("        ほぼ第一固有方向 (= popcount 比例) に収束する → 全クエリが同一 leaf へ。");
    println!();
    println!("  {:>30} │ {:>12} │ {:>12}", "コーパス/Gram (offset=0)", "σ_1²/Σ", "σ_1/σ_2");
    for (label, total, sigs) in &all_summary {
        if sigs.is_empty() { continue; }
        let s1 = sigs[0];
        let s2 = if sigs.len() >= 2 { sigs[1] } else { 1 };
        let total_v: i128 = (*total).max(1);
        let pct = s1.saturating_mul(s1).saturating_mul(10000) / total_v;
        let ratio = if s2.abs() > 0 { s1 * 100 / s2 } else { 0 };
        println!("  {:>30} │ {:>9}.{:02}% │ {:>9}.{:02}",
            label, pct / 100, pct % 100, ratio / 100, ratio % 100);
    }

    println!("\n=== E163a-OUT-END ===");
}
