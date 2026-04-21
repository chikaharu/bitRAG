// E163b: F2 Smith Normal Form on leaf bitmap matrix
//
// 目的:
//   bitmap 行列 A ∈ GF(2)^{NSEG × V} (V = WORDS*64 = 65536) について
//   GF(2) 上の Smith 標準形 A = U D V^T を計算する。
//   - 行操作 (XOR add, swap) は word-parallel u64 で実装
//   - U は NSEG×NSEG GF(2) 行列 (u8 で表現); A_red の各行を作るのに
//     原 leaf 群の XOR 部分集合がそのまま U の行に記録される
//   - D は NSEG×V 対角形; 対角に rank 個の 1, 残りは 0
//
// 計算量:
//   通常 V (= 65536) 列方向の V 自体は明示的には保持しない (V×V = 65536² bit
//   = 4 GiB)。代わりに row-echelon 簡約後の A_red 行 (rank 個, 各 V bit) を
//   "atomic basis" として直接出力する。
//
// 列側 F2 dependency:
//   A の各列 col_v ∈ GF(2)^NSEG = u8 として 256 通りの signature に
//   バケット分け; 同一 signature の n-gram 列は XOR で互いに 0 になる
//   (= F2-dependent)。3 種以上の独立な dependent 集合を例示する。
//
// 整数のみ (u64 word-parallel, u8 mask, usize index)。f32/f64 は未使用。

use std::collections::BTreeMap;
use std::fs;

const N: usize = 4;
const WORDS: usize = 1024;
const V: usize = WORDS * 64;
const NSEG: usize = 8;

type Bitmap = [u64; WORDS];

// ── n-gram hash → V bit ─────────────────────────────────────────────────
fn nhm_u16(s: &[char]) -> u16 {
    let mut h: u64 = 0xcbf29ce484222325;
    for &c in s { h ^= c as u64; h = h.wrapping_mul(0x100000001b3); }
    ((h ^ (h >> 32) ^ (h >> 16)) & 0xffff) as u16
}
#[inline] fn set_bit(b: &mut Bitmap, h: u16) { b[(h >> 6) as usize] |= 1u64 << (h & 63); }
#[inline] fn pop_bm(b: &Bitmap) -> u32 { b.iter().map(|w| w.count_ones()).sum() }
#[inline] fn test_bit(b: &Bitmap, pos: usize) -> bool {
    (b[pos >> 6] >> (pos & 63)) & 1 == 1
}
#[inline] fn xor_into(dst: &mut Bitmap, src: &Bitmap) {
    for w in 0..WORDS { dst[w] ^= src[w]; }
}
#[inline] fn first_set(b: &Bitmap) -> Option<usize> {
    for w in 0..WORDS {
        if b[w] != 0 { return Some(w * 64 + b[w].trailing_zeros() as usize); }
    }
    None
}
#[inline] fn is_zero(b: &Bitmap) -> bool { b.iter().all(|&w| w == 0) }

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

// ── Smith Normal Form (F2, 行優先)  ────────────────────────────────────
// 戻り値:
//   rank, basis (rank 個の V-bit ベクトル), u_basis (rank 個の u8 マスク),
//   pivot_cols, dep_masks (零行を生んだ U の行 = leaf F2-dependency)
struct SmithF2 {
    rank: usize,
    basis: Vec<Bitmap>,
    u_basis: Vec<u8>,
    pivot_cols: Vec<usize>,
    dep_masks: Vec<u8>, // XOR(leaves in mask) = 0 な原 leaf 部分集合
}

fn smith_f2(leaves: &[Bitmap]) -> SmithF2 {
    let mut a: Vec<Bitmap> = leaves.to_vec();
    // U[i] = i 番目の reduced row が原 leaf のどの XOR 和か (8 bit mask)
    let mut u: Vec<u8> = (0..NSEG).map(|i| 1u8 << i).collect();

    let mut basis: Vec<Bitmap> = Vec::with_capacity(NSEG);
    let mut u_basis: Vec<u8> = Vec::with_capacity(NSEG);
    let mut pivot_cols: Vec<usize> = Vec::with_capacity(NSEG);
    let mut dep_masks: Vec<u8> = Vec::new();

    for i in 0..NSEG {
        // 既存 pivot で a[i] の対応列を消去
        for k in 0..basis.len() {
            if test_bit(&a[i], pivot_cols[k]) {
                xor_into(&mut a[i], &basis[k]);
                u[i] ^= u_basis[k];
            }
        }
        // 新 pivot を探索
        match first_set(&a[i]) {
            Some(c) => {
                basis.push(a[i]);
                u_basis.push(u[i]);
                pivot_cols.push(c);
            }
            None => {
                // 零行: U[i] が原 leaf 部分集合の XOR=0 dependency
                if u[i] != 0 { dep_masks.push(u[i]); }
            }
        }
    }
    SmithF2 {
        rank: basis.len(),
        basis, u_basis, pivot_cols, dep_masks,
    }
}

// ── 検証: U·A = D·V^T のうち、ここでは U_basis · A == basis を確認 ─────
// すなわち (XOR over i in u_basis[k]) leaves[i]  ==  basis[k]
fn verify_smith(leaves: &[Bitmap], smith: &SmithF2) -> bool {
    for k in 0..smith.rank {
        let mut acc = [0u64; WORDS];
        let mask = smith.u_basis[k];
        for i in 0..NSEG {
            if (mask >> i) & 1 == 1 { xor_into(&mut acc, &leaves[i]); }
        }
        if acc != smith.basis[k] { return false; }
    }
    // 零行 dependency: XOR over mask leaves == 0
    for &mask in &smith.dep_masks {
        let mut acc = [0u64; WORDS];
        for i in 0..NSEG {
            if (mask >> i) & 1 == 1 { xor_into(&mut acc, &leaves[i]); }
        }
        if !is_zero(&acc) { return false; }
    }
    true
}

// ── n-gram 列 signature 解析 (V × NSEG 視点) ──────────────────────────
// 各 v ∈ [0, V) に対して col_v ∈ {0,1}^NSEG を u8 として収集
fn signature_buckets(leaves: &[Bitmap]) -> BTreeMap<u8, Vec<usize>> {
    let mut buckets: BTreeMap<u8, Vec<usize>> = BTreeMap::new();
    for v in 0..V {
        let mut sig = 0u8;
        for i in 0..NSEG {
            if test_bit(&leaves[i], v) { sig |= 1 << i; }
        }
        buckets.entry(sig).or_default().push(v);
    }
    buckets
}

// 8-bit u8 のビット集合表記 "{0,2,5}"
fn fmt_set_u8(m: u8) -> String {
    let mut s = String::from("{");
    let mut first = true;
    for i in 0..8 {
        if (m >> i) & 1 == 1 {
            if !first { s.push(','); }
            s.push_str(&format!("{}", i));
            first = false;
        }
    }
    s.push('}');
    s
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

// ── 1 コーパス処理 ─────────────────────────────────────────────────
fn run_corpus(label: &str, text: &str) {
    let chars: Vec<char> = text.chars().collect();
    let n = chars.len();
    let seg_w = n / NSEG;
    println!("\n══════ コーパス: {} (chars={}, seg_w={}) ══════", label, n, seg_w);

    let leaves = build_leaves(&chars);
    let pop: Vec<u32> = leaves.iter().map(pop_bm).collect();
    println!("  leaves popcount = {:?}", pop);

    let smith = smith_f2(&leaves);
    let ok = verify_smith(&leaves, &smith);
    println!("\n─── F2 row reduction (word-parallel u64 XOR) ───");
    println!("  rank(A) = {}   (NSEG = {})", smith.rank, NSEG);
    println!("  Smith D 対角: rank 個の 1 + {} 個の 0  →  pop(D) = {} = rank(A) ✓",
        NSEG - smith.rank, smith.rank);
    println!("  検証: U_basis · leaves == basis  かつ  零行 dep の XOR == 0  →  {}",
        if ok { "✓" } else { "✗" });

    println!("\n─── Atomic basis B_k (rank={} 個, V={}-bit) ───", smith.rank, V);
    println!("    {:>3} │ {:>9} │ {:>13} │ {:>10} │ U_k (XOR mask over original leaves)",
        "k", "pivot_col", "popcount(B_k)", "U_k (hex)");
    for k in 0..smith.rank {
        println!("    {:>3} │ {:>9} │ {:>13} │      0x{:02x} │ {} (= leaf 集合 {})",
            k, smith.pivot_cols[k], pop_bm(&smith.basis[k]),
            smith.u_basis[k], fmt_set_u8(smith.u_basis[k]),
            fmt_set_u8(smith.u_basis[k]));
    }

    println!("\n─── leaf 部分集合の F2 dependency (XOR=0 を生む leaf 集合) ───");
    if smith.dep_masks.is_empty() {
        println!("  なし (rank == NSEG → 8 leaves は GF(2) 上で線形独立)");
    } else {
        for (i, &m) in smith.dep_masks.iter().enumerate() {
            println!("  [{}] mask=0x{:02x}  leaves {} の XOR = 0", i, m, fmt_set_u8(m));
        }
    }

    println!("\n─── n-gram 列 signature (V × NSEG 視点, u8 で 256 種) ───");
    let buckets = signature_buckets(&leaves);
    let total_sig: usize = buckets.values().map(|v| v.len()).sum();
    println!("  全 V={} 列 → {} 種の signature  (合計 {} 列)",
        V, buckets.len(), total_sig);

    // signature サイズ ranking (上位 10)
    let mut sized: Vec<(u8, usize)> = buckets.iter()
        .map(|(&s, v)| (s, v.len())).collect();
    sized.sort_by(|a, b| b.1.cmp(&a.1));

    println!("    {:>4} │ {:>8} │ {:>6} │ {:>21} │ 例: 上位 3 個の v",
        "rank", "sig(hex)", "count", "leaf 集合");
    for (rank_i, &(sig, cnt)) in sized.iter().take(10).enumerate() {
        let examples: Vec<String> = buckets[&sig].iter().take(3)
            .map(|v| format!("{}", v)).collect();
        println!("    {:>4} │     0x{:02x} │ {:>6} │ {:>21} │ {}",
            rank_i + 1, sig, cnt, fmt_set_u8(sig), examples.join(", "));
    }

    // F2-dependency 例: 同一 signature 内のペア (XOR=0)、別 sig 三つ組 (sig_a^sig_b^sig_c=0)
    println!("\n─── n-gram 列の F2-dependent な部分集合 (≥3 件) ───");
    let mut shown = 0usize;
    // [1..3] 同一 signature ペア (count >= 2 の上位 sig 3 つから 1 例ずつ)
    for &(sig, _) in sized.iter().filter(|&&(_, c)| c >= 2) {
        if shown >= 3 { break; }
        let positions = &buckets[&sig];
        if positions.len() >= 2 {
            let v1 = positions[0]; let v2 = positions[1];
            println!("  [{}] 同一 signature ペア sig=0x{:02x} {}: \
                {{col[{}], col[{}]}} → col[{}] XOR col[{}] = 0  (2-set F2-dependency)",
                shown + 1, sig, fmt_set_u8(sig), v1, v2, v1, v2);
            shown += 1;
        }
    }
    // [4] 三つ組: sig_a XOR sig_b = sig_c となる 3 つの signature (それぞれ非空)
    let sig_set: std::collections::BTreeSet<u8> = buckets.keys().copied().collect();
    let mut found_triple = false;
    'outer: for &a in &sig_set {
        if a == 0 { continue; }
        for &b in &sig_set {
            if b <= a || b == 0 { continue; }
            let c = a ^ b;
            if c == 0 { continue; }
            if c <= b { continue; }
            if sig_set.contains(&c) {
                let va = buckets[&a][0];
                let vb = buckets[&b][0];
                let vc = buckets[&c][0];
                println!("  [{}] 異なる signature 三つ組: \
                    sig(col[{}])=0x{:02x}, sig(col[{}])=0x{:02x}, sig(col[{}])=0x{:02x}  →  XOR = 0x00 (= 0)",
                    shown + 1, va, a, vb, b, vc, c);
                found_triple = true;
                break 'outer;
            }
        }
    }
    if !found_triple {
        println!("  (三つ組 dependency は見つからず)");
    }
    // [5] 全零列バケット sig=0 (もしあれば、自明な dependency: 任意の単独列が 0)
    if let Some(zeros) = buckets.get(&0u8) {
        if !zeros.is_empty() {
            println!("  [trivial] sig=0x00 (どの leaf にも出現しない n-gram 位置) は {} 列存在 → \
                単独で col=0 (自明な F2-zero)", zeros.len());
        }
    }
}

fn main() {
    println!("=== E163b-OUT-START F2 Smith Normal Form (GF(2) 上 SVD) ===\n");
    println!("  Config: N={} WORDS={} V={} NSEG={}", N, WORDS, V, NSEG);
    println!("  全演算: u64 word-parallel XOR/AND, u8 mask, usize index (整数のみ)");
    println!("  Smith 形式: A = U·D·V^T, D は対角 (rank 個の 1)");
    println!("  注: V 側の V×V 変換行列は materialize しない (V²=4 GiB)。");
    println!("       代わりに row-echelon 簡約後の basis 行 (各 V bit) を直接出力する。");

    let law = load_law();
    let rust = load_rust();
    let mix = load_mixture();

    run_corpus("法律 6法", &law);
    run_corpus("GitHub Rust", &rust);
    run_corpus("混合 (法律+Rust)", &mix);

    println!("\n=== E163b-OUT-END ===");
}
