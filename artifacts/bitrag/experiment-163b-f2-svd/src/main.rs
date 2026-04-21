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
    basis: Vec<Bitmap>,             // 行 RREF (rank 行, V bit) — 行操作後
    u_basis: Vec<u8>,               // U の rank 行に対応 (NSEG=8 → u8)
    pivot_cols: Vec<usize>,         // basis[k] の先頭 1 が立つ原列 index
    dep_masks: Vec<u8>,             // XOR(leaves in mask) = 0 な原 leaf 部分集合
    // ── V 側 (列操作) を明示的に追跡 ──────────────────────────────
    // V = Permutation P  ・ (col_xor_ops を順に適用した GF(2) 上の上三角行列)
    // P: pivot_cols[k] ↔ k のスワップ列 (k = 0 .. rank-1)
    // col_xor_ops[i] = (dst, src): 「列 dst ← 列 dst XOR 列 src」 (dst > src のみ)
    col_xor_ops: Vec<(usize, usize)>,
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

    let rank = basis.len();

    // ── 行側 back-substitution: 完全 RREF にする ──────────────
    // basis[prev] の pivot_cols[k] (k > prev) のビットを消す
    for k in (0..rank).rev() {
        let bk = basis[k];
        let uk = u_basis[k];
        let pc = pivot_cols[k];
        for prev in 0..k {
            if test_bit(&basis[prev], pc) {
                xor_into(&mut basis[prev], &bk);
                u_basis[prev] ^= uk;
            }
        }
    }
    // この時点で basis[k] は pivot_cols[k] にのみ 1 を持ち、他 pivot_cols[j]
    // (j ≠ k) では 0。pivot 集合外の列には自由に 1 が立っている。

    // ── 列側 V を構成: pivot_cols[k] を列 k に並べ替え (P) →
    //                  非 pivot 列の 1 を XOR で消す (上三角列演算) ──
    // P は pivot_cols 自体が記述。col_xor_ops は dst=非pivot, src=pivot k:
    //   "col_dst ← col_dst XOR col_pivot_cols[k]" を行うと dst の k 行目が消える
    let mut col_xor_ops: Vec<(usize, usize)> = Vec::new();
    let pivot_set: std::collections::BTreeSet<usize> =
        pivot_cols.iter().copied().collect();
    for k in 0..rank {
        let bk = &basis[k]; // 行 k は pivot_cols[k] 以外の pivot 列ではすでに 0
        let pc_k = pivot_cols[k];
        for w in 0..WORDS {
            let mut word = bk[w];
            while word != 0 {
                let bit = word.trailing_zeros() as usize;
                let col = w * 64 + bit;
                word &= word - 1;
                if col != pc_k && !pivot_set.contains(&col) {
                    col_xor_ops.push((col, pc_k));
                }
            }
        }
    }

    SmithF2 {
        rank,
        basis, u_basis, pivot_cols, dep_masks,
        col_xor_ops,
    }
}

// 列操作 V を basis 行列に適用して、結果が真の対角形 D = [I_rank | 0] と
// なることを直接確認する。
//   入力: basis (rank 行, V bit) — RREF 済み
//          pivot_cols, col_xor_ops
//   出力: 全ての行 k で、列 pivot_cols[k] に 1 のみが立っていれば true
fn verify_diagonal_form(smith: &SmithF2) -> bool {
    let mut m: Vec<Bitmap> = smith.basis.clone();
    // 列 XOR を適用 (basis 行に対して "列 dst ← 列 dst XOR 列 src" は
    // 各行で bit_dst ^= bit_src を意味する)
    for &(dst, src) in &smith.col_xor_ops {
        for row in &mut m {
            let s = (row[src >> 6] >> (src & 63)) & 1;
            if s == 1 {
                row[dst >> 6] ^= 1u64 << (dst & 63);
            }
        }
    }
    // 各行 k は pivot_cols[k] にのみ 1 (= 列順 swap 後 D の k 番目対角)
    for k in 0..smith.rank {
        let pc = smith.pivot_cols[k];
        for w in 0..WORDS {
            let mask_pc = if w == pc / 64 { 1u64 << (pc & 63) } else { 0u64 };
            if m[k][w] != mask_pc { return false; }
        }
    }
    true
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
    let ok_left = verify_smith(&leaves, &smith);
    let ok_diag = verify_diagonal_form(&smith);
    println!("\n─── F2 row reduction (word-parallel u64 XOR) + 列操作 V ───");
    println!("  rank(A) = {}   (NSEG = {})", smith.rank, NSEG);
    println!("  Smith D 対角: rank 個の 1 + {} 個の 0  →  pop(D) = {} = rank(A) ✓",
        NSEG - smith.rank, smith.rank);
    println!("  V = (列順 swap pivot_cols → 0..rank) ・ ({} 個の 列 XOR op)",
        smith.col_xor_ops.len());
    println!("  検証 1 (左側 U): U_basis · leaves == basis  かつ  零行 dep の XOR == 0  →  {}",
        if ok_left { "✓" } else { "✗" });
    println!("  検証 2 (右側 V): V を basis に適用 → 各行 k は pivot_cols[k] にのみ 1  →  {}",
        if ok_diag { "✓" } else { "✗" });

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

// ── 小さな手作り行列で Smith 標準形の不変量を確認 ─────────────────
// テスト行列 (NSEG=8 の枠を流用、列はビット 0..15 のみ使用):
//   leaf0 = 0b0000_0000_0000_1111   (cols 0..3)
//   leaf1 = 0b0000_0000_0011_0000   (cols 4..5)
//   leaf2 = leaf0 XOR leaf1 = 0b0000_0000_0011_1111   (rank-deficient!)
//   leaf3 = 0b0000_0001_0000_0000   (col 8)
//   leaf4..7 = 0   (空)
// 期待: rank=3, dep_masks に 0b0000_0111 (= leaves {0,1,2}) を含む
fn smith_self_test() {
    let mut leaves: Vec<Bitmap> = vec![[0u64; WORDS]; NSEG];
    leaves[0][0] = 0b0000_1111;
    leaves[1][0] = 0b0011_0000;
    leaves[2][0] = leaves[0][0] ^ leaves[1][0];
    leaves[3][0] = 1u64 << 8;

    let smith = smith_f2(&leaves);
    let ok_left = verify_smith(&leaves, &smith);
    let ok_diag = verify_diagonal_form(&smith);

    println!("\n─── Smith 標準形 self-test (手作り 8×V 行列, 既知 rank=3, dep=leaves{{0,1,2}}) ───");
    println!("  rank = {} (期待 3)  →  {}", smith.rank,
        if smith.rank == 3 { "✓" } else { "✗" });
    println!("  pivot_cols = {:?}", smith.pivot_cols);
    println!("  u_basis (各 basis を作る原 leaf XOR mask) = {:?}",
        smith.u_basis.iter().map(|m| format!("0x{:02x}", m)).collect::<Vec<_>>());
    let dep_ok = smith.dep_masks.iter().any(|&m| m == 0b0000_0111);
    println!("  dep_masks = {:?}  → leaves{{0,1,2}} 含む: {}",
        smith.dep_masks.iter().map(|m| format!("0x{:02x}", m)).collect::<Vec<_>>(),
        if dep_ok { "✓" } else { "✗" });
    println!("  検証 1 (U·leaves=basis, 零行 XOR=0): {}", if ok_left { "✓" } else { "✗" });
    println!("  検証 2 (col_xor_ops 適用後 → 各行 k は pivot_cols[k] にのみ 1): {}",
        if ok_diag { "✓" } else { "✗" });

    // 検証 3: V = (列 XOR ops) → (P: pivot_cols[k] を列 k に並べ替え) を
    // 順次適用すると、結果行列の [0..rank, 0..rank] 块が単位行列 I_rank に
    // 一致し、それ以外の列はすべて 0 となる (= 真の Smith 対角 D = [I_rank | 0])。
    let mut m: Vec<Bitmap> = smith.basis.clone();
    for &(dst, src) in &smith.col_xor_ops {
        for row in &mut m {
            let s = (row[src >> 6] >> (src & 63)) & 1;
            if s == 1 { row[dst >> 6] ^= 1u64 << (dst & 63); }
        }
    }
    // 列順 swap: pivot_cols[k] ↔ k を順に適用
    for k in 0..smith.rank {
        let pc = smith.pivot_cols[k];
        if pc != k {
            for row in &mut m {
                let bk = (row[k >> 6] >> (k & 63)) & 1;
                let bp = (row[pc >> 6] >> (pc & 63)) & 1;
                if bk != bp {
                    row[k  >> 6] ^= 1u64 << (k  & 63);
                    row[pc >> 6] ^= 1u64 << (pc & 63);
                }
            }
            // pivot_cols 内で同じ列を指す entry を更新 (k 以降のみ)
            // (検証用なので smith は変更せず、ローカル view のみ)
        }
    }
    // 期待: m[k] が 1 を持つ列は k のみ (= D の対角)
    let mut canonical_ok = true;
    for k in 0..smith.rank {
        for w in 0..WORDS {
            let mask_k = if w == k / 64 { 1u64 << (k & 64.min(63)) } else { 0 };
            // (上は w==k/64 のときに 1<<(k%64) と等価; 簡略のため再計算)
            let expected = if w == k / 64 { 1u64 << (k & 63) } else { 0u64 };
            let _ = mask_k;
            if m[k][w] != expected { canonical_ok = false; }
        }
    }
    println!("  検証 3 (col_xor_ops + 列順 swap 適用後 → D = [I_{} | 0]): {}",
        smith.rank, if canonical_ok { "✓" } else { "✗" });

    assert_eq!(smith.rank, 3, "self-test rank ≠ 3");
    assert!(dep_ok, "self-test dep_mask に leaves{{0,1,2}} が無い");
    assert!(ok_left && ok_diag && canonical_ok, "self-test 検証失敗");
}

fn main() {
    println!("=== E163b-OUT-START F2 Smith Normal Form (GF(2) 上 SVD) ===\n");
    smith_self_test();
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
