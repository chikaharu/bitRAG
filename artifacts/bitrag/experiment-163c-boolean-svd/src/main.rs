// E163c: Boolean SVD via ASSO heuristic
//
// 入力 A ∈ {0,1}^{V × NSEG}  (V=65536 bit position × NSEG=8 leaf segment)
// 分解 A ≈ U ⊙ V  (U: V×k 二値, V: k×NSEG 二値)
//   (U⊙V)[v,j] = OR_l (U[v,l] AND V[l,j])     ← OR-AND 半環
// 目標: 被覆率 1 - |A XOR (U⊙V)| / |A| を k ∈ {4, 8, 16} で測定
//
// ASSO ヒューリスティック (Miettinen, "The Discrete Basis Problem"):
//   1. 列 (leaf) 同士の association matrix C を構築
//        C[i,j] = 1 iff conf(i→j) = popcount(leaf_i AND leaf_j) / popcount(leaf_i) >= τ
//      → C は NSEG × NSEG = 8×8 二値行列。C の各行が「leaf i と高相関な leaf 集合」を示す
//   2. NSEG=8 と小さいため、候補 V_row (k×NSEG 行) として
//      C の 8 行に加え、全ての非零 8-bit パターン 1..=255 を考慮する
//      (τ は 0.5/0.7/0.9 を試して候補集合を生成、最終的に 1..255 の全 255 パターンを
//       貪欲探索する → ASSO の "exhaustive candidate" 拡張)
//   3. 貪欲被覆: 残差 A XOR current を最も減らす (V_row, U_col) を 1 組ずつ選択
//      U_col は V-bit pattern, 各 v で「support(V_row) に含まれる leaf 上で
//      uncovered 1 の数 > false 1 の penalty 数」のとき 1 を立てる
//   4. k 回繰り返し or 利得 ≤ 0 で停止
//
// 浮動小数: 一切なし。conf は popcount × 100 / popcount の整数比。
// 被覆率は basis points (10000 倍整数) で出力。

use std::collections::{BTreeMap, BTreeSet};
use std::fs;

const N: usize = 4;
const WORDS: usize = 1024;
const V: usize = WORDS * 64;     // 65536
const NSEG: usize = 8;

type Bitmap = [u64; WORDS];

// ── n-gram FNV-1a → 16-bit ハッシュ ──────────────────────────────────
fn nhm_u16(s: &[char]) -> u16 {
    let mut h: u64 = 0xcbf29ce484222325;
    for &c in s { h ^= c as u64; h = h.wrapping_mul(0x100000001b3); }
    ((h ^ (h >> 32) ^ (h >> 16)) & 0xffff) as u16
}
#[inline] fn set_bit(b: &mut Bitmap, h: u16) { b[(h >> 6) as usize] |= 1u64 << (h & 63); }
#[inline] fn pop_bm(b: &Bitmap) -> u32 { b.iter().map(|w| w.count_ones()).sum() }
#[inline] fn and_two(a: &Bitmap, b: &Bitmap) -> Bitmap {
    let mut r = [0u64; WORDS]; for w in 0..WORDS { r[w] = a[w] & b[w]; } r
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

// 各 16-bit ハッシュ位置に対して、原コーパスで衝突した 4-gram 文字列集合を収集
// (上位 topic の人間可読化に使用、コーパス全体から構築)
fn build_hash_to_ngrams(chars: &[char]) -> BTreeMap<u16, BTreeSet<String>> {
    let mut map: BTreeMap<u16, BTreeSet<String>> = BTreeMap::new();
    if chars.len() < N { return map; }
    for i in 0..=chars.len() - N {
        let s: String = chars[i..i + N].iter().collect();
        let h = nhm_u16(&chars[i..i + N]);
        map.entry(h).or_default().insert(s);
    }
    map
}

// ── ASSO: per-byte (v) の packed leaf bit 表現を構築 ─────────────
//   pack[v] = u8 with bit j set iff leaves[j] has bit v
fn pack_leaves(leaves: &[Bitmap]) -> Vec<u8> {
    let mut p = vec![0u8; V];
    for j in 0..NSEG {
        for w in 0..WORDS {
            let mut word = leaves[j][w];
            while word != 0 {
                let bit = word.trailing_zeros() as usize;
                p[w * 64 + bit] |= 1u8 << j;
                word &= word - 1;
            }
        }
    }
    p
}

// (UV)[v, j] from packed current[v] (u8)
// current[v] bit j = 1 iff position v is currently covered for leaf j
// residual_pos[v] = a[v] AND NOT current[v]   (uncovered 1)
// residual_neg[v] = NOT a[v] AND NOT current[v]   (uncovered 0 = false 1 候補)
//   (NOT a[v]: 全 j で leaves[j][v]=0、つまり a[v] の補集合 in [0,8))

fn cost_xor(a: &[u8], current: &[u8]) -> u32 {
    a.iter().zip(current).map(|(x, y)| (x ^ y).count_ones()).sum()
}

fn pop_a(a: &[u8]) -> u32 {
    a.iter().map(|&x| x.count_ones()).sum()
}

// ASSO 用 association matrix を出力 (NSEG×NSEG, threshold τ_milli ∈ [0,1000])
fn assoc_matrix(leaves: &[Bitmap], tau_milli: u32) -> [u8; NSEG] {
    let pop: Vec<u32> = leaves.iter().map(pop_bm).collect();
    let mut c = [0u8; NSEG];
    for i in 0..NSEG {
        for j in 0..NSEG {
            let inter = pop_bm(&and_two(&leaves[i], &leaves[j]));
            // conf(i→j) = inter / pop[i]; >= tau_milli/1000 ⇔ inter*1000 >= pop[i]*tau_milli
            if pop[i] > 0 && (inter as u64) * 1000 >= (pop[i] as u64) * (tau_milli as u64) {
                c[i] |= 1u8 << j;
            }
        }
    }
    c
}

// ── 貪欲 ASSO 1 ステップ ─────────────────────────────────────────
// 残差 a, 現在の current から、最良候補 (V_row b, U_col p) と利得 (cost reduction)
// を返す。candidates は 1..=255 の全 8-bit pattern (= NSEG=8 のとき exhaustive)。
fn greedy_step(a: &[u8], current: &[u8]) -> Option<(u8, Vec<bool>, i32)> {
    let mut best: Option<(u8, Vec<bool>, i32)> = None;
    for b in 1u16..=255u16 {
        let b = b as u8;
        let mut p = vec![false; V];
        let mut gain: i32 = 0;
        for v in 0..V {
            let respos = a[v] & !current[v];      // uncovered 1
            let resneg = !a[v] & !current[v];     // uncovered 0 (potential false 1)
            let pos = (respos & b).count_ones() as i32;
            let neg = (resneg & b).count_ones() as i32;
            if pos > neg {
                p[v] = true;
                gain += pos - neg;
            }
        }
        if gain > 0 {
            match &best {
                Some((_, _, g)) if *g >= gain => {}
                _ => { best = Some((b, p, gain)); }
            }
        }
    }
    best
}

// ── 1 (corpus, k) を実行 ──────────────────────────────────────────
struct AssoResult {
    u_cols: Vec<Vec<bool>>,   // V×k (列ごと, 各列は V-bit)
    v_rows: Vec<u8>,          // k×NSEG (各行は u8 mask, NSEG=8)
    recall_bp: u32,           // basis points: 10000 × correctly_covered_1 / |A|
    cost: u32,                // |A XOR UV|
    a_pop: u32,               // |A|
}

fn asso_factorize(a: &[u8], k_max: usize) -> AssoResult {
    let mut current = vec![0u8; V];
    let mut u_cols: Vec<Vec<bool>> = Vec::with_capacity(k_max);
    let mut v_rows: Vec<u8> = Vec::with_capacity(k_max);

    for _ in 0..k_max {
        match greedy_step(a, &current) {
            Some((b, p, _gain)) => {
                for v in 0..V { if p[v] { current[v] |= b; } }
                u_cols.push(p);
                v_rows.push(b);
            }
            None => break,
        }
    }

    let cost = cost_xor(a, &current);
    let a_pop = pop_a(a);
    let covered = a_pop.saturating_sub(false_negatives(a, &current));
    // recall = (correctly covered 1) / |A|  (= 1 - false_negatives/|A|)
    let recall_bp = if a_pop == 0 { 0 } else {
        ((covered as u64) * 10000 / a_pop as u64) as u32
    };
    AssoResult { u_cols, v_rows, recall_bp, cost, a_pop }
}

fn false_negatives(a: &[u8], current: &[u8]) -> u32 {
    a.iter().zip(current).map(|(x, y)| (x & !y).count_ones()).sum()
}

// ── 1 コーパス処理 ────────────────────────────────────────────────
fn run_corpus(label: &str, text: &str, ks: &[usize]) {
    let chars: Vec<char> = text.chars().collect();
    let n = chars.len();
    let seg_w = n / NSEG;
    println!("\n══════ コーパス: {} (chars={}, seg_w={}) ══════", label, n, seg_w);

    let leaves = build_leaves(&chars);
    let pop: Vec<u32> = leaves.iter().map(pop_bm).collect();
    println!("  leaves popcount = {:?}  (合計 {})",
        pop, pop.iter().sum::<u32>());

    // Pack 形式の A ∈ {0,1}^{V × NSEG}
    let a_packed = pack_leaves(&leaves);
    let a_pop = pop_a(&a_packed);
    let total_cells = (V * NSEG) as u64;
    let density_bp = (a_pop as u64) * 10000 / total_cells;
    println!("  |A| = {} ones (V × NSEG = {} cells, density = {}.{:02}%)",
        a_pop, total_cells, density_bp / 100, density_bp % 100);

    // ── Association matrix を τ ∈ {0.5, 0.7, 0.9} で 3 つ報告 ──
    println!("\n─── Association matrix C[i,j] = (conf(i→j) ≥ τ) ───");
    for &tau_milli in &[500u32, 700, 900] {
        let c = assoc_matrix(&leaves, tau_milli);
        println!("  τ=0.{:>3}:  C = [{}]   ({} 個の (i,j) ペアが threshold 越え)",
            tau_milli,
            c.iter().map(|b| format!("0x{:02x}", b)).collect::<Vec<_>>().join(" "),
            c.iter().map(|b| b.count_ones()).sum::<u32>());
    }

    // ── ハッシュ → 4-gram 集合 (上位 topic 解釈用) ──
    let hash_to_ngrams = build_hash_to_ngrams(&chars);

    // ── 各 k で ASSO 分解 ──
    // task spec の被覆率 = 1 - |A XOR UV| / |A|  (= 1 - 残存率)
    // recall = correctly_covered_1 / |A|        (= 偽陰性のみで分母正規化)
    // 二つは false-positive 発生時に分岐する: task coverage は false-positive で低下、
    // recall は影響を受けない。
    let mut prev_cov: i32 = -1;
    let mut prev_rec: i32 = -1;
    let mut mono_cov_ok = true;
    let mut mono_rec_ok = true;
    println!("\n─── ASSO 貪欲分解結果 ───");
    println!("    {:>3} │ {:>10} │ {:>13} │ {:>14} │ {:>11}",
        "k", "rank(used)", "|A XOR UV|", "task coverage", "recall (1 被覆)");
    let mut last_result: Option<AssoResult> = None;
    let mut last_k: usize = 0;
    for &k in ks {
        let r = asso_factorize(&a_packed, k);
        let used = r.u_cols.len();
        // task spec: 被覆率_bp = 10000 - 10000 × cost / |A|  (cost > |A| なら 0 にクランプ)
        let cost_bp = if r.a_pop == 0 { 0 } else {
            ((r.cost as u64) * 10000 / r.a_pop as u64) as u32
        };
        let cov_bp: i32 = 10000_i32 - cost_bp as i32;  // 負値もありうる (false-pos 過多)
        let rec_bp = r.recall_bp as i32;
        // 表示: 負値時は "−X.XX%" を出す
        let cov_str = if cov_bp >= 0 {
            format!("{:>5}.{:02}%", cov_bp / 100, cov_bp % 100)
        } else {
            format!("-{:>4}.{:02}%", (-cov_bp) / 100, (-cov_bp) % 100)
        };
        println!("    {:>3} │ {:>10} │ {:>13} │ {:>14} │ {:>5}.{:02}%",
            k, used, r.cost, cov_str, rec_bp / 100, rec_bp % 100);
        if cov_bp < prev_cov { mono_cov_ok = false; }
        if rec_bp < prev_rec { mono_rec_ok = false; }
        prev_cov = cov_bp;
        prev_rec = rec_bp;
        last_result = Some(r);
        last_k = k;
    }
    println!("  monotonicity (k 単調増加で task coverage 非減少): {}",
        if mono_cov_ok { "✓" } else { "✗" });
    println!("  monotonicity (k 単調増加で recall 非減少):       {}",
        if mono_rec_ok { "✓" } else { "✗" });

    // ── 上位 5 topic を最終 k で解釈 ──
    if let Some(r) = last_result {
        println!("\n─── 最終 k={} の topic 上位 5 (V_row mask, U_col popcount, 例 4-gram) ───", last_k);
        // topic は出力順 = 貪欲選択順 = 利得降順
        let n_show = 5.min(r.v_rows.len());
        for l in 0..n_show {
            let pop_u = r.u_cols[l].iter().filter(|&&b| b).count();
            // U_col の bit 位置 → ハッシュ → 4-gram 集合
            let mut sample_ngrams: Vec<String> = Vec::new();
            'outer: for v in 0..V {
                if r.u_cols[l][v] {
                    if let Some(set) = hash_to_ngrams.get(&(v as u16)) {
                        for s in set.iter().take(2) {
                            let cleaned: String = s.chars()
                                .map(|c| if c == '\n' { '␤' } else if c == ' ' { '␣' } else { c })
                                .collect();
                            sample_ngrams.push(cleaned);
                            if sample_ngrams.len() >= 6 { break 'outer; }
                        }
                    }
                }
            }
            let leaves_in: Vec<usize> = (0..NSEG).filter(|j| (r.v_rows[l] >> j) & 1 == 1).collect();
            println!("  topic[{}]: V_row=0x{:02x} (leaves {:?}), |U_col|={} bit positions",
                l, r.v_rows[l], leaves_in, pop_u);
            println!("            例 4-gram (≤6 個): [{}]",
                sample_ngrams.iter().map(|s| format!("\"{}\"", s)).collect::<Vec<_>>().join(", "));
        }
    }
}

// ── コーパス読み込み ────────────────────────────────────────────────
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
    let mut s = load_law(); s.push('\n'); s.push_str(&load_rust()); s
}

fn main() {
    println!("=== E163c-OUT-START Boolean SVD via ASSO heuristic ===\n");
    println!("  Config: N={} WORDS={} V={} NSEG={}", N, WORDS, V, NSEG);
    println!("  半環: OR-AND  ((U⊙V)[v,j] = OR_l (U[v,l] AND V[l,j]))");
    println!("  全演算: u8 / u32 / u64 整数, 浮動小数なし");
    println!("  候補集合: 1..=255 の全非零 8-bit pattern (NSEG=8 ASSO exhaustive)");
    println!("  cost = |A XOR (U⊙V)| (元素ごと XOR の Hamming 重み)");
    println!("  task coverage = 1 - cost / |A|        (basis points, false-pos も罰する)");
    println!("  recall        = 1 - false_neg / |A|   (basis points, 1 の被覆率のみ)");

    let ks = [4usize, 8, 16];
    let law = load_law();
    let rust = load_rust();
    let mix = load_mixture();
    run_corpus("法律 6法", &law, &ks);
    run_corpus("GitHub Rust", &rust, &ks);
    run_corpus("混合 (法律+Rust)", &mix, &ks);

    println!("\n=== E163c-OUT-END ===");
}
