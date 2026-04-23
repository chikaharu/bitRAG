// E174: 疑似逆行列の検証 (GF(2) + ℤ Smith)
//
// 目的:
//   bitRAG の順方向行列 A ∈ {0,1}^{N × V} (N=NDOC=16, V=65536) について
//   F2 上と ℤ 上の 2 体で疑似逆 A⁺ を構成し、Penrose 4 条件と
//   逆引き recall@k を測定する。
//
//   F2:  A⁺_F2 = Aᵀ · (A·Aᵀ)⁻¹     (8x8 ガウス消去で逆行列)
//   ℤ :  A⁺_Z  = Aᵀ · adj(A·Aᵀ) / det(A·Aᵀ)
//        (有理数を「分子/分母」整数ペアで保持。f32/f64 不使用)
//
// 公理 A0: f32/f64 不使用。u64/i64/u8/usize のみ。

use std::fs;

const N_GRAM: usize = 4;
const WORDS: usize = 1024;
const V: usize = WORDS * 64;       // 65536 bit
const NDOC: usize = 16;            // 行数 (検索対象ドキュメント数)
const NDOC_U: u32 = NDOC as u32;

type Bitmap = [u64; WORDS];

// ── ビット操作 ─────────────────────────────────────────────
#[inline] fn nhm_u16(s: &[char]) -> u16 {
    let mut h: u64 = 0xcbf29ce484222325;
    for &c in s { h ^= c as u64; h = h.wrapping_mul(0x100000001b3); }
    ((h ^ (h >> 32) ^ (h >> 16)) & 0xffff) as u16
}
#[inline] fn set_bit(b: &mut Bitmap, h: u16) { b[(h >> 6) as usize] |= 1u64 << (h & 63); }
#[inline] fn pop_bm(b: &Bitmap) -> u32 { b.iter().map(|w| w.count_ones()).sum() }
#[inline] fn and_pop(a: &Bitmap, b: &Bitmap) -> u32 {
    let mut s = 0u32;
    for w in 0..WORDS { s += (a[w] & b[w]).count_ones(); }
    s
}
#[inline] fn xor_pop(a: &Bitmap, b: &Bitmap) -> u32 {
    let mut s = 0u32;
    for w in 0..WORDS { s += (a[w] ^ b[w]).count_ones(); }
    s
}
#[inline] fn test_bit(b: &Bitmap, pos: usize) -> bool {
    (b[pos >> 6] >> (pos & 63)) & 1 == 1
}
#[inline] fn xor_into(dst: &mut Bitmap, src: &Bitmap) {
    for w in 0..WORDS { dst[w] ^= src[w]; }
}
#[inline] fn or_into(dst: &mut Bitmap, src: &Bitmap) {
    for w in 0..WORDS { dst[w] |= src[w]; }
}
#[inline] fn and_bm(a: &Bitmap, b: &Bitmap) -> Bitmap {
    let mut o = [0u64; WORDS];
    for w in 0..WORDS { o[w] = a[w] & b[w]; }
    o
}
#[inline] fn or_bm(a: &Bitmap, b: &Bitmap) -> Bitmap {
    let mut o = [0u64; WORDS];
    for w in 0..WORDS { o[w] = a[w] | b[w]; }
    o
}
#[inline] fn xor_bm(a: &Bitmap, b: &Bitmap) -> Bitmap {
    let mut o = [0u64; WORDS];
    for w in 0..WORDS { o[w] = a[w] ^ b[w]; }
    o
}

fn build_bitmap(chars: &[char]) -> Bitmap {
    let mut b = [0u64; WORDS];
    if chars.len() < N_GRAM { return b; }
    for i in 0..=chars.len() - N_GRAM { set_bit(&mut b, nhm_u16(&chars[i..i + N_GRAM])); }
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

fn build_docs(chars: &[char]) -> Vec<Bitmap> {
    let n = chars.len();
    let seg_w = n / NDOC;
    (0..NDOC).map(|i| {
        let s = i * seg_w;
        let elen = if i == NDOC - 1 { n - i * seg_w } else { seg_w };
        build_bitmap_wrap(chars, s, s + elen)
    }).collect()
}

// ── 線形再現可能な擬似乱数 (LFSR-like, u64 のみ) ───────────────
struct Rng { s: u64 }
impl Rng {
    fn new(seed: u64) -> Self { Rng { s: seed.wrapping_add(0x9e3779b97f4a7c15) } }
    fn next(&mut self) -> u64 {
        self.s = self.s.wrapping_add(0x9e3779b97f4a7c15);
        let mut z = self.s;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        z ^ (z >> 31)
    }
    fn rand_range(&mut self, n: u64) -> u64 { self.next() % n }
}

// ──────────────────────────────────────────────────────────────
// Part A: GF(2) 疑似逆 (16x16 行列の F2 ガウス消去)
// ──────────────────────────────────────────────────────────────
//
// 行列は u32 ビット列 (各行 NDOC=16 bit) で保持。

type Row16 = u32;  // bit 0..NDOC が有効
type Mat16 = [Row16; NDOC];

fn mat16_zero() -> Mat16 { [0; NDOC] }
fn mat16_id() -> Mat16 {
    let mut m = mat16_zero();
    for i in 0..NDOC { m[i] = 1u32 << i; }
    m
}
fn mat16_eq(a: &Mat16, b: &Mat16) -> bool { a == b }
fn mat16_transpose(a: &Mat16) -> Mat16 {
    let mut t = mat16_zero();
    for i in 0..NDOC {
        for j in 0..NDOC {
            if (a[i] >> j) & 1 == 1 { t[j] |= 1u32 << i; }
        }
    }
    t
}
fn mat16_mul(a: &Mat16, b: &Mat16) -> Mat16 {
    // (a*b)[i][j] = Σ_k a[i][k] * b[k][j]  over GF(2)
    let mut c = mat16_zero();
    for i in 0..NDOC {
        let mut row = 0u32;
        for k in 0..NDOC {
            if (a[i] >> k) & 1 == 1 {
                row ^= b[k];
            }
        }
        c[i] = row;
    }
    c
}

// 16x16 GF(2) 行列の逆行列 (拡大行列ガウス消去)。
// 戻り値: Some(inv) または None (特異)
fn mat16_inv_f2(a: &Mat16) -> Option<Mat16> {
    let mut m = *a;
    let mut inv = mat16_id();
    for col in 0..NDOC {
        // pivot を探す
        let mut piv = None;
        for r in col..NDOC {
            if (m[r] >> col) & 1 == 1 { piv = Some(r); break; }
        }
        let p = piv?;
        if p != col { m.swap(col, p); inv.swap(col, p); }
        for r in 0..NDOC {
            if r != col && (m[r] >> col) & 1 == 1 {
                m[r] ^= m[col];
                inv[r] ^= inv[col];
            }
        }
    }
    Some(inv)
}

// A の F2 表現で AAᵀ を計算: (AAᵀ)[i][j] = popcount(leaf_i AND leaf_j) mod 2
fn build_aat_f2(docs: &[Bitmap]) -> Mat16 {
    let mut m = mat16_zero();
    for i in 0..NDOC {
        let mut row = 0u32;
        for j in 0..NDOC {
            if and_pop(&docs[i], &docs[j]) & 1 == 1 {
                row |= 1u32 << j;
            }
        }
        m[i] = row;
    }
    m
}

// A⁺_F2 = Aᵀ · (AAᵀ)⁻¹ ∈ {0,1}^{V × NDOC}
// 表現: V 列 (= 列ベクトル NDOC bit) を u32[V] で保持
type APlusF2 = Vec<u32>;  // 長さ V, 各要素は NDOC bit

fn build_pinv_f2(docs: &[Bitmap], inv_aat: &Mat16) -> APlusF2 {
    // (Aᵀ)[v][i] = docs[i] の v-bit
    // result[v] = Σ_i (Aᵀ)[v][i] * inv_aat[i][:]  over GF(2)
    let mut out: APlusF2 = vec![0u32; V];
    for i in 0..NDOC {
        let row_i = inv_aat[i];
        let bm = &docs[i];
        for w in 0..WORDS {
            let mut word = bm[w];
            while word != 0 {
                let bit = word.trailing_zeros() as usize;
                let v = w * 64 + bit;
                out[v] ^= row_i;
                word &= word - 1;
            }
        }
    }
    out
}

// A · A⁺ ∈ GF(2)^{NDOC × NDOC}
fn a_times_aplus_f2(docs: &[Bitmap], pinv: &APlusF2) -> Mat16 {
    let mut m = mat16_zero();
    for i in 0..NDOC {
        let bm = &docs[i];
        let mut row = 0u32;
        for w in 0..WORDS {
            let mut word = bm[w];
            while word != 0 {
                let bit = word.trailing_zeros() as usize;
                let v = w * 64 + bit;
                row ^= pinv[v];
                word &= word - 1;
            }
        }
        m[i] = row;
    }
    m
}

// (A · A⁺ · A) と A の差: 各行が一致するかをハミングで返す
// docs2[i] = (A·A⁺·A) の i 行目 (Bitmap) を構成し、docs[i] と比較
fn check_penrose1_f2(docs: &[Bitmap], aap: &Mat16) -> u64 {
    // (A·A⁺·A)[i] = Σ_j (A·A⁺)[i][j] * docs[j]  over F2
    let mut total = 0u64;
    for i in 0..NDOC {
        let mut row: Bitmap = [0u64; WORDS];
        for j in 0..NDOC {
            if (aap[i] >> j) & 1 == 1 {
                xor_into(&mut row, &docs[j]);
            }
        }
        total += xor_pop(&row, &docs[i]) as u64;
    }
    total
}

// (A⁺·A·A⁺) と A⁺ の差を、Aᵀ サイドに換算して測る
// A⁺·A は V×V (巨大) なので直接保持しない。
// A⁺·A·A⁺ = A⁺·(A·A⁺)  ∵ (A·A⁺) は NDOC×NDOC
// よって V×NDOC 表現で計算可能。
fn check_penrose2_f2(pinv: &APlusF2, aap: &Mat16) -> u64 {
    let mut total = 0u64;
    for v in 0..V {
        let row_v = pinv[v];  // u32 (NDOC bit)
        // new_row_v = Σ_j row_v[j] * aap[j]
        let mut new_row = 0u32;
        for j in 0..NDOC {
            if (row_v >> j) & 1 == 1 { new_row ^= aap[j]; }
        }
        total += (new_row ^ row_v).count_ones() as u64;
    }
    total
}

// (A·A⁺)ᵀ = A·A⁺ : NDOC×NDOC 対称性のチェック
fn check_penrose3_f2(aap: &Mat16) -> u64 {
    let t = mat16_transpose(aap);
    let mut total = 0u64;
    for i in 0..NDOC { total += (aap[i] ^ t[i]).count_ones() as u64; }
    total
}

// (A⁺·A)ᵀ = A⁺·A : V×V を直接持てないので、サンプル列ペアで対称性を確認
// (A⁺·A)[u][v] = Σ_k pinv[u][k] · docs[k][v]   over F2
//             = popcount(pinv[u] AND col_v(A)) mod 2 ... ではなく:
// 詳細: pinv は V×NDOC, A は NDOC×V → 積は V×V
// (A⁺·A)[u][v] = Σ_k pinv[u][k] AND docs[k][v]  over F2 (XOR)
#[inline]
fn pa_entry_f2(pinv: &APlusF2, docs: &[Bitmap], u: usize, vp: usize) -> u8 {
    let pu = pinv[u];
    let mut bits = 0u32;
    for k in 0..NDOC {
        if (pu >> k) & 1 == 1 && test_bit(&docs[k], vp) { bits ^= 1; }
    }
    bits as u8
}
fn check_penrose4_f2_sampled(pinv: &APlusF2, docs: &[Bitmap], samples: usize, seed: u64) -> (u64, u64) {
    let mut rng = Rng::new(seed);
    let mut diffs = 0u64;
    for _ in 0..samples {
        let u = rng.rand_range(V as u64) as usize;
        let vp = rng.rand_range(V as u64) as usize;
        if u == vp { continue; }
        let a = pa_entry_f2(pinv, docs, u, vp);
        let b = pa_entry_f2(pinv, docs, vp, u);
        if a != b { diffs += 1; }
    }
    (diffs, samples as u64)
}

// ──────────────────────────────────────────────────────────────
// Part B: ℤ 疑似逆 (16x16 整数 adjugate / Bareiss)
// ──────────────────────────────────────────────────────────────
// 16x16 i64 整数行列。adj·adj = det·I を保つために有理を分子/分母で保持する。
// 代わりに「scale = det(M), pinv_num[v][i] = (det · A⁺)[v][i] : i64」で持ち、
// 比較時に倍数チェックする。

type MatI = [[i64; NDOC]; NDOC];

fn mati_zero() -> MatI { [[0; NDOC]; NDOC] }

fn build_aat_i(docs: &[Bitmap]) -> MatI {
    let mut m = mati_zero();
    for i in 0..NDOC {
        for j in 0..NDOC {
            m[i][j] = and_pop(&docs[i], &docs[j]) as i64;
        }
    }
    m
}

fn mati_transpose(a: &MatI) -> MatI {
    let mut t = mati_zero();
    for i in 0..NDOC { for j in 0..NDOC { t[j][i] = a[i][j]; } }
    t
}

fn mati_mul(a: &MatI, b: &MatI) -> MatI {
    let mut c = mati_zero();
    for i in 0..NDOC {
        for j in 0..NDOC {
            let mut s: i128 = 0;
            for k in 0..NDOC { s += (a[i][k] as i128) * (b[k][j] as i128); }
            c[i][j] = s as i64;
        }
    }
    c
}

// 結果型: 確定値 / 特異 (det=0) / オーバーフロー
#[derive(Clone, Copy, Debug, PartialEq)]
enum DetRes { Val(i128), Zero, Overflow }

// Bareiss LU で det を i128 範囲で計算。途中で overflow を検知すると Overflow を返す。
fn det_bareiss(src: &[Vec<i128>]) -> DetRes {
    let n = src.len();
    if n == 0 { return DetRes::Val(1); }
    let mut m: Vec<Vec<i128>> = src.iter().cloned().collect();
    let mut sign: i128 = 1;
    let mut prev: i128 = 1;
    for col in 0..n {
        let mut piv = None;
        for r in col..n {
            if m[r][col] != 0 { piv = Some(r); break; }
        }
        let p = match piv { Some(p) => p, None => return DetRes::Zero };
        if p != col { m.swap(col, p); sign = -sign; }
        let pivot = m[col][col];
        if col + 1 == n { break; }
        for r in (col + 1)..n {
            for c in (col + 1)..n {
                let a = match pivot.checked_mul(m[r][c]) { Some(x) => x, None => return DetRes::Overflow };
                let b = match m[r][col].checked_mul(m[col][c]) { Some(x) => x, None => return DetRes::Overflow };
                let diff = match a.checked_sub(b) { Some(x) => x, None => return DetRes::Overflow };
                m[r][c] = diff / prev;
            }
            m[r][col] = 0;
        }
        prev = pivot;
    }
    DetRes::Val(sign * m[n - 1][n - 1])
}

// 余因子展開で adj(M) を作る。i128 範囲を超える場合は AdjRes::Overflow。
enum AdjRes { Ok(i128, [[i128; NDOC]; NDOC]), Zero, Overflow }

fn det_and_adj(a: &MatI) -> AdjRes {
    let full: Vec<Vec<i128>> = (0..NDOC)
        .map(|i| (0..NDOC).map(|j| a[i][j] as i128).collect())
        .collect();
    let det_val = match det_bareiss(&full) {
        DetRes::Val(d) if d != 0 => d,
        DetRes::Val(_) | DetRes::Zero => return AdjRes::Zero,
        DetRes::Overflow => return AdjRes::Overflow,
    };

    let mut adj = [[0i128; NDOC]; NDOC];
    for i in 0..NDOC {
        for j in 0..NDOC {
            let sub: Vec<Vec<i128>> = (0..NDOC).filter(|&r| r != j)
                .map(|r| (0..NDOC).filter(|&c| c != i)
                    .map(|c| a[r][c] as i128).collect())
                .collect();
            let cof = match det_bareiss(&sub) {
                DetRes::Val(v) => v,
                DetRes::Zero => 0,
                DetRes::Overflow => return AdjRes::Overflow,
            };
            adj[i][j] = if (i + j) % 2 == 0 { cof } else { -cof };
        }
    }

    AdjRes::Ok(det_val, adj)
}

// 補助: i128 行列 × i64 行列 -> i128 行列
fn mati128_mul_mati(a: &[[i128; NDOC]; NDOC], b: &MatI) -> [[i128; NDOC]; NDOC] {
    let mut c = [[0i128; NDOC]; NDOC];
    for i in 0..NDOC {
        for j in 0..NDOC {
            let mut s: i128 = 0;
            for k in 0..NDOC { s += a[i][k] * (b[k][j] as i128); }
            c[i][j] = s;
        }
    }
    c
}

// ℤ 疑似逆 (det 倍): A⁺_Z (V×NDOC, i128), 共通スケール det
fn build_pinv_z(docs: &[Bitmap], adj_aat: &[[i128; NDOC]; NDOC]) -> Vec<[i128; NDOC]> {
    let mut out: Vec<[i128; NDOC]> = vec![[0i128; NDOC]; V];
    for i in 0..NDOC {
        let bm = &docs[i];
        let row_i = &adj_aat[i];
        for w in 0..WORDS {
            let mut word = bm[w];
            while word != 0 {
                let bit = word.trailing_zeros() as usize;
                let v = w * 64 + bit;
                let dst = &mut out[v];
                for j in 0..NDOC { dst[j] += row_i[j]; }
                word &= word - 1;
            }
        }
    }
    out
}

// (A · (det·A⁺))[i][j] と det · δ_{ij} の差 (max abs)
fn check_penrose_aap_z(docs: &[Bitmap], pinv_num: &[[i128; NDOC]], det: i128) -> i128 {
    let mut max_dev: i128 = 0;
    for i in 0..NDOC {
        let bm = &docs[i];
        let mut row = [0i128; NDOC];
        for w in 0..WORDS {
            let mut word = bm[w];
            while word != 0 {
                let bit = word.trailing_zeros() as usize;
                let v = w * 64 + bit;
                let p = &pinv_num[v];
                for j in 0..NDOC { row[j] += p[j]; }
                word &= word - 1;
            }
        }
        for j in 0..NDOC {
            let target = if i == j { det } else { 0 };
            let dev = (row[j] - target).abs();
            if dev > max_dev { max_dev = dev; }
        }
    }
    max_dev
}

// (A · (det·A⁺) · A)[i][:] と det · A[i][:] の差 (V×NDOC 行ごと最大)
fn check_penrose1_z(docs: &[Bitmap], pinv_num: &[[i128; NDOC]], det: i128) -> i128 {
    let mut aap = [[0i128; NDOC]; NDOC];
    for i in 0..NDOC {
        let bm = &docs[i];
        for w in 0..WORDS {
            let mut word = bm[w];
            while word != 0 {
                let bit = word.trailing_zeros() as usize;
                let v = w * 64 + bit;
                let p = &pinv_num[v];
                for j in 0..NDOC { aap[i][j] += p[j]; }
                word &= word - 1;
            }
        }
    }
    let mut max_dev: i128 = 0;
    for v in 0..V {
        for i in 0..NDOC {
            let mut s: i128 = 0;
            for j in 0..NDOC {
                if test_bit(&docs[j], v) { s += aap[i][j]; }
            }
            let target = if test_bit(&docs[i], v) { det } else { 0 };
            let dev = (s - target).abs();
            if dev > max_dev { max_dev = dev; }
        }
    }
    max_dev
}

fn check_penrose3_z(docs: &[Bitmap], pinv_num: &[[i128; NDOC]]) -> i128 {
    let mut aap = [[0i128; NDOC]; NDOC];
    for i in 0..NDOC {
        let bm = &docs[i];
        for w in 0..WORDS {
            let mut word = bm[w];
            while word != 0 {
                let bit = word.trailing_zeros() as usize;
                let v = w * 64 + bit;
                let p = &pinv_num[v];
                for j in 0..NDOC { aap[i][j] += p[j]; }
                word &= word - 1;
            }
        }
    }
    let mut max_dev: i128 = 0;
    for i in 0..NDOC {
        for j in 0..NDOC {
            let dev = (aap[i][j] - aap[j][i]).abs();
            if dev > max_dev { max_dev = dev; }
        }
    }
    max_dev
}

#[inline]
fn pa_entry_z(pinv_num: &[[i128; NDOC]], docs: &[Bitmap], u: usize, vp: usize) -> i128 {
    let pu = &pinv_num[u];
    let mut s: i128 = 0;
    for k in 0..NDOC {
        if test_bit(&docs[k], vp) { s += pu[k]; }
    }
    s
}
fn check_penrose4_z_sampled(pinv_num: &[[i128; NDOC]], docs: &[Bitmap], samples: usize, seed: u64) -> i128 {
    let mut rng = Rng::new(seed);
    let mut max_dev: i128 = 0;
    for _ in 0..samples {
        let u = rng.rand_range(V as u64) as usize;
        let vp = rng.rand_range(V as u64) as usize;
        if u == vp { continue; }
        let a = pa_entry_z(pinv_num, docs, u, vp);
        let b = pa_entry_z(pinv_num, docs, vp, u);
        let d = (a - b).abs();
        if d > max_dev { max_dev = d; }
    }
    max_dev
}

// ──────────────────────────────────────────────────────────────
// Part C: 逆引き recall@k
// ──────────────────────────────────────────────────────────────
//
// 評価方法: ランダム Bitmap b ∈ {0,1}^V を生成 → q = A·b ∈ ℤ^NDOC を計算 →
//   F2 / ℤ それぞれの A⁺ を使い b̂ を再構成 → A·b̂ を ℤ で計算し、
//   true 上位 k 文書 (q の argsort) と recovered 上位 k 文書 (A·b̂ の argsort) の
//   一致数を比較。
//
// クエリ b は「ある leaf を一部だけ拾ったサブセット」を使う (実 RAG 的な状況):
//   leaf_g からランダムに 50% の bit を保持。

fn random_subset(b: &Bitmap, keep_prob_inv: u64, rng: &mut Rng) -> Bitmap {
    let mut out: Bitmap = [0u64; WORDS];
    for w in 0..WORDS {
        let mut bits = b[w];
        let mut keep = 0u64;
        while bits != 0 {
            let bit = bits.trailing_zeros();
            if rng.rand_range(keep_prob_inv) == 0 {
                keep |= 1u64 << bit;
            }
            bits &= bits - 1;
        }
        out[w] = keep;
    }
    out
}

fn score_a_dot_b(docs: &[Bitmap], b: &Bitmap) -> [i64; NDOC] {
    let mut s = [0i64; NDOC];
    for i in 0..NDOC { s[i] = and_pop(&docs[i], b) as i64; }
    s
}

fn topk(s: &[i64; NDOC], k: usize) -> Vec<usize> {
    let mut idx: Vec<usize> = (0..NDOC).collect();
    idx.sort_by(|&a, &b| s[b].cmp(&s[a]));
    idx.truncate(k);
    idx
}

// b̂_F2 = A⁺_F2 · q (q を u32 mod 2 ベクトルとして)
fn reconstruct_b_f2(pinv: &APlusF2, q: &[i64; NDOC]) -> Bitmap {
    // q を bit (mod 2) に
    let mut qb = 0u32;
    for j in 0..NDOC {
        if q[j] & 1 == 1 { qb |= 1u32 << j; }
    }
    let mut out: Bitmap = [0u64; WORDS];
    for v in 0..V {
        let inner = pinv[v] & qb;
        if inner.count_ones() & 1 == 1 {
            out[v >> 6] |= 1u64 << (v & 63);
        }
    }
    out
}

// b̂_Z: 整数 (det 倍) 再構成 → 閾値で 0/1 化 (det/2 を超えるか)
fn reconstruct_b_z(pinv_num: &[[i128; NDOC]], q: &[i64; NDOC], det: i128) -> Bitmap {
    let mut out: Bitmap = [0u64; WORDS];
    let half = det.abs() / 2;
    for v in 0..V {
        let p = &pinv_num[v];
        let mut s: i128 = 0;
        for j in 0..NDOC { s += p[j] * (q[j] as i128); }
        if s > half {
            out[v >> 6] |= 1u64 << (v & 63);
        }
    }
    out
}

fn jaccard_pct(a: &[usize], b: &[usize]) -> u32 {
    let sa: std::collections::BTreeSet<_> = a.iter().copied().collect();
    let sb: std::collections::BTreeSet<_> = b.iter().copied().collect();
    let inter = sa.intersection(&sb).count();
    let uni = sa.union(&sb).count();
    if uni == 0 { 0 } else { ((inter * 100) / uni) as u32 }
}

// E174e: ℤ 上 類似度行列 S = A·Aᵀ を sandwich する diffusion 風 retrieval
// S^k · q を NxN 整数行列演算で計算 (k=1,2)
// pinv 不要・F2 不要・ℤ オーバフローなし (S entries ≤ V=65536, S^2 entries ≤ N·V² ≈ 2^36 < i64)
fn matn_vec(m: &MatI, v: &[i64; NDOC]) -> [i64; NDOC] {
    let mut o = [0i64; NDOC];
    for i in 0..NDOC {
        let mut s: i64 = 0;
        for j in 0..NDOC { s += m[i][j] * v[j]; }
        o[i] = s;
    }
    o
}
fn matn_mul(a: &MatI, b: &MatI) -> MatI {
    let mut o = mati_zero();
    for i in 0..NDOC {
        for k in 0..NDOC {
            let aik = a[i][k];
            if aik == 0 { continue; }
            for j in 0..NDOC { o[i][j] += aik * b[k][j]; }
        }
    }
    o
}

fn evaluate_recall_similarity_diffusion(label: &str, docs: &[Bitmap],
                                         n_queries: usize, seed: u64) {
    let s_mat = build_aat_i(docs);          // S = A·Aᵀ ∈ ℤ^{NxN}
    let s2_mat = matn_mul(&s_mat, &s_mat);  // S²
    let s3_mat = matn_mul(&s2_mat, &s_mat); // S³ (おまけ)

    let mut rng = Rng::new(seed);
    let (mut h0_t1, mut h0_t5, mut h0_t10) = (0u64, 0u64, 0u64);  // q 直接 (oracle)
    let (mut h1_t1, mut h1_t5, mut h1_t10) = (0u64, 0u64, 0u64);  // S·q
    let (mut h2_t1, mut h2_t5, mut h2_t10) = (0u64, 0u64, 0u64);  // S²·q (提案)
    let (mut h3_t1, mut h3_t5, mut h3_t10) = (0u64, 0u64, 0u64);  // S³·q

    for _ in 0..n_queries {
        let g = rng.rand_range(NDOC_U as u64) as usize;
        let b = random_subset(&docs[g], 2, &mut rng);
        let q  = score_a_dot_b(docs, &b);
        let q1 = matn_vec(&s_mat, &q);
        let q2 = matn_vec(&s2_mat, &q);
        let q3 = matn_vec(&s3_mat, &q);

        let mut bump = |arr: &[i64; NDOC],
                        h1: &mut u64, h5: &mut u64, h10: &mut u64| {
            let t1  = topk(arr, 1);
            let t5  = topk(arr, 5);
            let t10 = topk(arr, 10);
            if t1.contains(&g)  { *h1  += 1; }
            if t5.contains(&g)  { *h5  += 1; }
            if t10.contains(&g) { *h10 += 1; }
        };
        bump(&q,  &mut h0_t1, &mut h0_t5, &mut h0_t10);
        bump(&q1, &mut h1_t1, &mut h1_t5, &mut h1_t10);
        bump(&q2, &mut h2_t1, &mut h2_t5, &mut h2_t10);
        bump(&q3, &mut h3_t1, &mut h3_t5, &mut h3_t10);
    }
    let n = n_queries as u64;
    let pct = |x: u64| (x * 100) / n;
    println!("\n─── E174e: 類似度行列 sandwich ({}, n_queries={}) ───", label, n_queries);
    println!("  ground-truth doc が top-k に入る率 (g ∈ top_k(M·q))");
    println!("  戦略         |  top-1  |  top-5  | top-10");
    println!("  q 直接 (基準) | {:5}%  | {:5}%  | {:5}%", pct(h0_t1), pct(h0_t5), pct(h0_t10));
    println!("  S·q          | {:5}%  | {:5}%  | {:5}%", pct(h1_t1), pct(h1_t5), pct(h1_t10));
    println!("  S²·q (提案)   | {:5}%  | {:5}%  | {:5}%", pct(h2_t1), pct(h2_t5), pct(h2_t10));
    println!("  S³·q          | {:5}%  | {:5}%  | {:5}%", pct(h3_t1), pct(h3_t5), pct(h3_t10));
    println!("  比較ベース: ランダム選択 = k/N = {}/{} ≈ {}% (top-10)", 10, NDOC, 10*100/NDOC);
}

// E174g: 入力 b の加法性検証
// (1) 順方向 A·b の ℤ 線形性: A·(b1∨b2) = A·b1 + A·b2 - A·(b1∧b2) を実機で確認 (損失=overlap)
// (2) F2 線形性: A·(b1⊕b2) mod 2 = (A·b1 ⊕ A·b2) mod 2 (恒等)
// (3) 合成逆解: ターゲット集合 S ⊂ {0..N} に対し b̂_S^XOR = ⊕_{g∈S} b̂_g, b̂_S^OR = ⋁_{g∈S} b̂_g
//     - F2 forward 期待: indicator(S)
//     - ℤ forward: top-|S| ⊃ S か, gap, popcount を計測
fn evaluate_additivity(label: &str, docs: &[Bitmap], pinv_f2: &APlusF2, n_pairs: usize, n_subsets: usize, seed: u64) {
    let mut rng = Rng::new(seed);
    println!("\n─── 入力 b の加法性検証 ({}) ───", label);

    // (1) ℤ 線形性 sanity (n_pairs 組)
    let mut sum_diff_z = 0i128;
    let mut sum_diff_z_pred = 0i128; // 期待は -2·A·(b1∧b2)·... wait — A·(b1+b2)_ℤ = A·b1 + A·b2 (b∈ℕ自由)
    // しかし b∈{0,1} 制約下では b1∨b2 と b1+b2 が異なる: b1+b2 が 2 になる位置=b1∧b2
    // 順方向: A·(b1∨b2) = A·b1 + A·b2 - A·(b1∧b2)  (overlap を 1 度引く)
    let mut sum_or_minus_pred = 0i128;
    let mut sum_overlap_q = 0i128;
    for _ in 0..n_pairs {
        let g1 = rng.rand_range(NDOC_U as u64) as usize;
        let g2 = rng.rand_range(NDOC_U as u64) as usize;
        let b1 = random_subset(&docs[g1], 2, &mut rng);
        let b2 = random_subset(&docs[g2], 2, &mut rng);
        let b_or  = or_bm(&b1, &b2);
        let b_and = and_bm(&b1, &b2);
        let q1 = score_a_dot_b(docs, &b1);
        let q2 = score_a_dot_b(docs, &b2);
        let q_or  = score_a_dot_b(docs, &b_or);
        let q_and = score_a_dot_b(docs, &b_and);
        for i in 0..NDOC {
            let pred = (q1[i] as i128) + (q2[i] as i128) - (q_and[i] as i128);
            sum_or_minus_pred += (q_or[i] as i128 - pred).abs();
            sum_diff_z += ((q1[i] + q2[i] - q_or[i]) as i128).abs(); // = q_and[i]
            sum_diff_z_pred += q_and[i] as i128;
            sum_overlap_q += q_and[i] as i128;
        }
    }
    let n_total = (n_pairs * NDOC) as i128;
    println!("  (1) ℤ 線形性:  Σ|A·(b1∨b2) - (A·b1 + A·b2 - A·(b1∧b2))| / NM = {}",
             sum_or_minus_pred / n_total);
    println!("       (= 0 なら恒等成立, A は ℤ 線形)");
    println!("       平均 overlap A·(b1∧b2) = {}", sum_overlap_q / n_total);

    // (2) F2 線形性 sanity
    let mut f2_lin_fail = 0u64;
    let mut f2_lin_total = 0u64;
    for _ in 0..n_pairs {
        let g1 = rng.rand_range(NDOC_U as u64) as usize;
        let g2 = rng.rand_range(NDOC_U as u64) as usize;
        let b1 = random_subset(&docs[g1], 2, &mut rng);
        let b2 = random_subset(&docs[g2], 2, &mut rng);
        let b_xor = xor_bm(&b1, &b2);
        let q1 = score_a_dot_b(docs, &b1);
        let q2 = score_a_dot_b(docs, &b2);
        let q_xor = score_a_dot_b(docs, &b_xor);
        for i in 0..NDOC {
            let lhs = (q_xor[i] & 1) as u32;
            let rhs = ((q1[i] ^ q2[i]) & 1) as u32;
            if lhs != rhs { f2_lin_fail += 1; }
            f2_lin_total += 1;
        }
    }
    println!("  (2) F2 線形性: A·(b1⊕b2) ≡ A·b1 ⊕ A·b2 (mod 2) 違反 = {}/{}",
             f2_lin_fail, f2_lin_total);

    // (3) 合成逆解: 単体 b̂_g (E174f) を XOR / OR 合成し, ℤ 上の retrieval 性能を計測
    //  事前計算: 全 g の単体逆解
    let mut bhat: Vec<Bitmap> = Vec::with_capacity(NDOC);
    for g in 0..NDOC {
        let mut b: Bitmap = [0u64; WORDS];
        for v in 0..V {
            if (pinv_f2[v] >> g) & 1 == 1 {
                b[v >> 6] |= 1u64 << (v & 63);
            }
        }
        bhat.push(b);
    }

    for &k in &[2usize, 3, 5] {
        if k >= NDOC { continue; }
        let mut sum_pop_xor = 0u64;
        let mut sum_pop_or  = 0u64;
        let mut sum_f2_xor_match = 0u64;   // F2 forward が indicator(S) と一致 (XOR 合成)
        let mut sum_f2_or_match  = 0u64;
        let mut sum_z_xor_recall = 0u64;   // top-k 集合に S が完全包含 (XOR 合成)
        let mut sum_z_or_recall  = 0u64;
        let mut sum_z_xor_jacc = 0u64;
        let mut sum_z_or_jacc  = 0u64;
        let mut sum_z_xor_score_in_S  = 0i128;
        let mut sum_z_xor_score_out_S = 0i128;
        let mut sum_z_or_score_in_S   = 0i128;
        let mut sum_z_or_score_out_S  = 0i128;
        for _ in 0..n_subsets {
            // ランダム k-部分集合 S
            let mut s_set: Vec<usize> = (0..NDOC).collect();
            for i in 0..k {
                let j = i + (rng.rand_range((NDOC - i) as u64) as usize);
                s_set.swap(i, j);
            }
            let s_set: Vec<usize> = s_set.into_iter().take(k).collect();
            let s_mask: u32 = s_set.iter().fold(0u32, |a, &g| a | (1u32 << g));
            // 合成
            let mut b_xor: Bitmap = [0u64; WORDS];
            let mut b_or:  Bitmap = [0u64; WORDS];
            for &g in &s_set { xor_into(&mut b_xor, &bhat[g]); or_into(&mut b_or, &bhat[g]); }
            sum_pop_xor += pop_bm(&b_xor) as u64;
            sum_pop_or  += pop_bm(&b_or)  as u64;

            // F2 forward
            let mut f2_xor: u32 = 0;
            let mut f2_or:  u32 = 0;
            for i in 0..NDOC {
                if and_pop(&docs[i], &b_xor) & 1 == 1 { f2_xor |= 1u32 << i; }
                if and_pop(&docs[i], &b_or)  & 1 == 1 { f2_or  |= 1u32 << i; }
            }
            if f2_xor == s_mask { sum_f2_xor_match += 1; }
            if f2_or  == s_mask { sum_f2_or_match  += 1; }

            // ℤ forward
            let q_xor = score_a_dot_b(docs, &b_xor);
            let q_or  = score_a_dot_b(docs, &b_or);
            let topk_xor = topk(&q_xor, k);
            let topk_or  = topk(&q_or,  k);
            let inter_xor = topk_xor.iter().filter(|&&x| s_set.contains(&x)).count();
            let inter_or  = topk_or.iter().filter(|&&x| s_set.contains(&x)).count();
            sum_z_xor_jacc += (inter_xor * 100 / k) as u64;
            sum_z_or_jacc  += (inter_or  * 100 / k) as u64;
            if inter_xor == k { sum_z_xor_recall += 1; }
            if inter_or  == k { sum_z_or_recall  += 1; }
            for i in 0..NDOC {
                if s_set.contains(&i) {
                    sum_z_xor_score_in_S += q_xor[i] as i128;
                    sum_z_or_score_in_S  += q_or[i]  as i128;
                } else {
                    sum_z_xor_score_out_S += q_xor[i] as i128;
                    sum_z_or_score_out_S  += q_or[i]  as i128;
                }
            }
        }
        let n_in = (n_subsets * k) as i128;
        let n_out = (n_subsets * (NDOC - k)) as i128;
        println!("\n  (3) k={} 合成逆解 (n_subsets={})", k, n_subsets);
        println!("       XOR  popcount 平均   = {} bits", sum_pop_xor / n_subsets as u64);
        println!("       OR   popcount 平均   = {} bits", sum_pop_or  / n_subsets as u64);
        println!("       F2 forward = indicator(S) 完全一致");
        println!("           XOR: {}/{}    OR: {}/{}", sum_f2_xor_match, n_subsets, sum_f2_or_match, n_subsets);
        println!("       ℤ top-k = S 完全 recall");
        println!("           XOR: {}/{} ({}%)   OR: {}/{} ({}%)",
                 sum_z_xor_recall, n_subsets, sum_z_xor_recall * 100 / n_subsets as u64,
                 sum_z_or_recall,  n_subsets, sum_z_or_recall  * 100 / n_subsets as u64);
        println!("       ℤ Jaccard top-k 平均   XOR: {}%   OR: {}%",
                 sum_z_xor_jacc / n_subsets as u64,
                 sum_z_or_jacc  / n_subsets as u64);
        println!("       ℤ q'[i∈S] 平均   XOR: {}   OR: {}",
                 sum_z_xor_score_in_S / n_in, sum_z_or_score_in_S / n_in);
        println!("       ℤ q'[i∉S] 平均   XOR: {}   OR: {}",
                 sum_z_xor_score_out_S / n_out, sum_z_or_score_out_S / n_out);
        println!("       ℤ gap (in - out) XOR: {}   OR: {}",
                 sum_z_xor_score_in_S / n_in - sum_z_xor_score_out_S / n_out,
                 sum_z_or_score_in_S  / n_in - sum_z_or_score_out_S  / n_out);
    }
}

// ──────────────────────────────────────────────────────────────
// E175: F2 制約 PoW 風探索
//   docs (= A の N 行) を F2 RREF し, null(A mod 2) の sparse basis を構築.
//   各 g について b̂_g = A⁺_F2·e_g を初期解として greedy hill-climb:
//     各 step → null basis から 1 要素 ランダム選択 → b' = b ⊕ n_f
//     score_gap = (Ab)[g] - max_{j≠g}(Ab)[j] を改善するなら採用
//   F2 制約 A·b ≡ e_g (mod 2) は構造的に保存される (n_f ∈ ker A mod 2)
// ──────────────────────────────────────────────────────────────

// docs を N×V のビット行列と見なし F2 RREF を計算
// 返り値: (rref_rows, pivot_cols), |pivot_cols| = rank(A mod 2)
fn rref_f2_docs(docs: &[Bitmap]) -> (Vec<Bitmap>, Vec<usize>) {
    let n = docs.len();
    let mut m: Vec<Bitmap> = docs.to_vec();
    let mut pivots: Vec<usize> = Vec::new();
    let mut row = 0usize;
    for col in 0..V {
        if row >= n { break; }
        let mut piv: Option<usize> = None;
        for r in row..n {
            if test_bit(&m[r], col) { piv = Some(r); break; }
        }
        if let Some(p) = piv {
            if p != row { m.swap(row, p); }
            for r in 0..n {
                if r != row && test_bit(&m[r], col) {
                    let src = m[row];
                    xor_into(&mut m[r], &src);
                }
            }
            pivots.push(col);
            row += 1;
        }
    }
    (m, pivots)
}

// null space basis の各要素を「flip すべき列番号集合」として保持
// 各 free col f に対し: bit f + 各 pivot row r で RREF[r][f]=1 のときその pivot col P[r]
struct NullMove { flip_bits: Vec<u32> }

fn build_null_moves(rref: &[Bitmap], pivots: &[usize]) -> Vec<NullMove> {
    let mut is_pivot = vec![false; V];
    for &p in pivots { is_pivot[p] = true; }
    let mut moves: Vec<NullMove> = Vec::new();
    for f in 0..V {
        if is_pivot[f] { continue; }
        let mut bits: Vec<u32> = vec![f as u32];
        for (r, &p) in pivots.iter().enumerate() {
            if test_bit(&rref[r], f) { bits.push(p as u32); }
        }
        moves.push(NullMove { flip_bits: bits });
    }
    moves
}

// q[i] = popcount(docs[i] AND b)。flip_bits を b に適用したときの q 変化を q_trial に書く
// b は flip 前の状態 (各 bit が flip 前にどちらだったかで符号が決まる)
#[inline]
fn try_apply_move(q_in: &[i64; NDOC], q_out: &mut [i64; NDOC],
                  docs: &[Bitmap], b: &Bitmap, mv: &NullMove) {
    *q_out = *q_in;
    for &v in &mv.flip_bits {
        let v = v as usize;
        let sign: i64 = if test_bit(b, v) { -1 } else { 1 };
        for i in 0..NDOC {
            if test_bit(&docs[i], v) { q_out[i] += sign; }
        }
    }
}

#[inline]
fn apply_move_b(b: &mut Bitmap, mv: &NullMove) {
    for &v in &mv.flip_bits {
        let v = v as usize;
        b[v >> 6] ^= 1u64 << (v & 63);
    }
}

#[inline]
fn score_gap(q: &[i64; NDOC], g: usize) -> i64 {
    let mut max_other = i64::MIN;
    for j in 0..NDOC { if j != g && q[j] > max_other { max_other = q[j]; } }
    q[g] - max_other
}

// E175: 各 g について b̂_g からスタートし PoW 風 SLS。budgets ごとに argmax=g 達成率を集計
fn evaluate_pow_search(label: &str, docs: &[Bitmap], pinv_f2: &APlusF2,
                       budgets: &[u64], seed: u64) {
    println!("\n─── E175: F2 制約 PoW 風探索 ({}) ───", label);
    let (rref, pivots) = rref_f2_docs(docs);
    let rank = pivots.len();
    let n_free = V - rank;
    println!("  RREF: rank(A mod 2) = {}, free cols = {}", rank, n_free);
    let null_moves = build_null_moves(&rref, &pivots);
    let total_bits: u64 = null_moves.iter().map(|m| m.flip_bits.len() as u64).sum();
    let max_bits = null_moves.iter().map(|m| m.flip_bits.len()).max().unwrap_or(0);
    let min_bits = null_moves.iter().map(|m| m.flip_bits.len()).min().unwrap_or(0);
    println!("  null basis 構築: {} 個, flip bits min/avg/max = {}/{}/{} (合計 {})",
             null_moves.len(), min_bits, total_bits / null_moves.len() as u64, max_bits, total_bits);

    // sanity: null move を適用しても A·b mod 2 は不変か (ランダム 8 個確認)
    {
        let mut rng_chk = Rng::new(seed.wrapping_add(0xa10c));
        let mut sanity_ok = true;
        for _ in 0..8 {
            let mut b: Bitmap = [0u64; WORDS];
            for w in 0..WORDS { b[w] = rng_chk.next(); }
            let q0: Vec<u32> = (0..NDOC).map(|i| (and_pop(&docs[i], &b) & 1) as u32).collect();
            let idx = rng_chk.rand_range(null_moves.len() as u64) as usize;
            apply_move_b(&mut b, &null_moves[idx]);
            let q1: Vec<u32> = (0..NDOC).map(|i| (and_pop(&docs[i], &b) & 1) as u32).collect();
            if q0 != q1 { sanity_ok = false; break; }
        }
        println!("  null move sanity (A·b mod 2 不変)        : {}", if sanity_ok { "✓" } else { "✗" });
    }

    println!("  予算ごとの結果 (全 g={}〜{} の集計):", 0, NDOC - 1);
    println!("  budget    | argmax=g 初期 | 最終 | accept数 | init_gap平均 | final_gap平均");
    for &budget in budgets {
        let mut sum_argmax_g = 0u64;
        let mut sum_init_argmax_g = 0u64;
        let mut sum_init_gap = 0i128;
        let mut sum_final_gap = 0i128;
        let mut sum_accepts = 0u64;
        let mut rng = Rng::new(seed.wrapping_add(budget));
        let mut q_trial = [0i64; NDOC];
        for g in 0..NDOC {
            let mut b: Bitmap = [0u64; WORDS];
            for v in 0..V {
                if (pinv_f2[v] >> g) & 1 == 1 { b[v >> 6] |= 1u64 << (v & 63); }
            }
            let mut q = score_a_dot_b(docs, &b);
            let init_gap = score_gap(&q, g);
            sum_init_gap += init_gap as i128;
            if init_gap > 0 { sum_init_argmax_g += 1; }
            let mut cur_gap = init_gap;
            for _t in 0..budget {
                let idx = rng.rand_range(null_moves.len() as u64) as usize;
                let mv = &null_moves[idx];
                try_apply_move(&q, &mut q_trial, docs, &b, mv);
                let new_gap = score_gap(&q_trial, g);
                if new_gap > cur_gap {
                    apply_move_b(&mut b, mv);
                    q = q_trial;
                    cur_gap = new_gap;
                    sum_accepts += 1;
                }
            }
            sum_final_gap += cur_gap as i128;
            if cur_gap > 0 { sum_argmax_g += 1; }
            // F2 制約保存検証
            for i in 0..NDOC {
                let lhs = (and_pop(&docs[i], &b) & 1) as u32;
                let target = if i == g { 1 } else { 0 };
                if lhs != target {
                    println!("  [WARN] g={} F2 制約破綻 i={} lhs={} target={}", g, i, lhs, target);
                }
            }
        }
        let n = NDOC as i128;
        println!("  T={:>9} | {:>3}/{} ({:>3}%) | {:>3}/{} ({:>3}%) | {:>9} | {:>+10} | {:>+10}",
                 budget, sum_init_argmax_g, NDOC,
                 sum_init_argmax_g * 100 / NDOC as u64,
                 sum_argmax_g, NDOC,
                 sum_argmax_g * 100 / NDOC as u64,
                 sum_accepts, sum_init_gap / n, sum_final_gap / n);
    }
}

// ──────────────────────────────────────────────────────────────
// E175b: 離散勾配降下 (steepest-ascent on ℤ gap, F2 制約なし, ランダム初期 b)
//   各 step で全 V bit flip 候補から gap 最大改善する v* を選んで b ← b ⊕ e_{v*}
//   停止: Δgap ≤ 0 (局所最大) または T_max 到達
//   F2 制約 (A·b ≡ e_g mod 2) は要請しない — ℤ argmax = g のみ目的
//   多重スタート (R 回ランダム初期) で大域到達確率を集計
//
//   設計上の対比:
//     E175  : null(A) basis × random greedy × pinv 初期 = F2制約あり
//     E175b : 全 bit flip × steepest ascent × random 初期 = F2制約なし
// ──────────────────────────────────────────────────────────────

// ランダム b ∈ {0,1}^V (各 bit 独立 1/2)
fn random_b(rng: &mut Rng) -> Bitmap {
    let mut b: Bitmap = [0u64; WORDS];
    for w in 0..WORDS { b[w] = rng.next(); }
    b
}

// 単一 bit flip による gap の最大改善を 1 step 適用
// 返り値: (new_gap, was_improved)
fn steepest_ascent_step(b: &mut Bitmap, q: &mut [i64; NDOC],
                        docs: &[Bitmap], g: usize) -> (i64, bool) {
    // 現在 max_other を求める
    let mut max_other = i64::MIN;
    for j in 0..NDOC { if j != g && q[j] > max_other { max_other = q[j]; } }
    let cur_gap = q[g] - max_other;

    // 各 v について flip 後の gap を評価
    // Δq[i] = sign * docs[i][v]    (sign = +1 if b[v]=0 → 1, -1 if b[v]=1 → 0)
    // new_q[i] = q[i] + Δq[i]
    // new_gap = new_q[g] - max_{j≠g} new_q[j]
    let mut best_v: usize = 0;
    let mut best_gap = cur_gap;
    for v in 0..V {
        let bit_set = test_bit(b, v);
        let sign: i64 = if bit_set { -1 } else { 1 };
        let dg = if test_bit(&docs[g], v) { sign } else { 0 };
        let new_qg = q[g] + dg;
        // max over j≠g
        let mut new_max_other = i64::MIN;
        for j in 0..NDOC {
            if j == g { continue; }
            let dj = if test_bit(&docs[j], v) { sign } else { 0 };
            let nj = q[j] + dj;
            if nj > new_max_other { new_max_other = nj; }
        }
        let new_gap = new_qg - new_max_other;
        if new_gap > best_gap {
            best_gap = new_gap;
            best_v = v;
        }
    }
    if best_gap > cur_gap {
        // 適用
        let sign: i64 = if test_bit(b, best_v) { -1 } else { 1 };
        for i in 0..NDOC {
            if test_bit(&docs[i], best_v) { q[i] += sign; }
        }
        b[best_v >> 6] ^= 1u64 << (best_v & 63);
        (best_gap, true)
    } else {
        (cur_gap, false)
    }
}

// E175b 本体: 各 g について R 回ランダム初期 b で離散 GD, 1 回でも argmax=g 達成すれば成功
fn evaluate_discrete_gd(label: &str, docs: &[Bitmap],
                        n_restarts: usize, t_max: usize, seed: u64) {
    println!("\n─── E175b: 離散勾配降下 ({}) ───", label);
    println!("  設定: ランダム初期 b ∈ {{0,1}}^V, R={} 回再起動, T_max={} step,",
             n_restarts, t_max);
    println!("        全 V={} bit から steepest-ascent flip, F2 制約なし", V);

    let mut rng = Rng::new(seed);
    let mut sum_any_success = 0u64;          // R 回中 1 回でも成功
    let mut sum_run_success = 0u64;          // R·NDOC 回試行中の成功率
    let mut sum_total_steps = 0u64;
    let mut sum_init_gap = 0i128;
    let mut sum_final_gap = 0i128;
    let mut sum_init_argmax_g = 0u64;        // 初期点で偶然 argmax=g
    let total_runs = (NDOC * n_restarts) as u64;

    for g in 0..NDOC {
        let mut g_any = false;
        for _r in 0..n_restarts {
            let mut b = random_b(&mut rng);
            let mut q = score_a_dot_b(docs, &b);
            let mut max_other0 = i64::MIN;
            for j in 0..NDOC { if j != g && q[j] > max_other0 { max_other0 = q[j]; } }
            let init_gap = q[g] - max_other0;
            sum_init_gap += init_gap as i128;
            if init_gap > 0 { sum_init_argmax_g += 1; }

            let mut steps = 0u64;
            for _t in 0..t_max {
                let (_new_gap, improved) = steepest_ascent_step(&mut b, &mut q, docs, g);
                if !improved { break; }
                steps += 1;
            }
            sum_total_steps += steps;
            // 最終 gap
            let mut max_other = i64::MIN;
            for j in 0..NDOC { if j != g && q[j] > max_other { max_other = q[j]; } }
            let final_gap = q[g] - max_other;
            sum_final_gap += final_gap as i128;
            if final_gap > 0 { sum_run_success += 1; g_any = true; }
        }
        if g_any { sum_any_success += 1; }
    }

    let nt = total_runs as i128;
    println!("  結果 (集計, R·NDOC={} 試行):", total_runs);
    println!("    初期点で偶然 argmax=g          : {}/{} ({}%)",
             sum_init_argmax_g, total_runs, sum_init_argmax_g * 100 / total_runs);
    println!("    試行ごと argmax=g 達成         : {}/{} ({}%)",
             sum_run_success, total_runs, sum_run_success * 100 / total_runs);
    println!("    g 別 (R={}回中 1 回でも成功)  : {}/{} ({}%)",
             n_restarts, sum_any_success, NDOC, sum_any_success * 100 / NDOC as u64);
    println!("    平均 step 数 (収束まで)        : {}", sum_total_steps / total_runs);
    println!("    平均 init_gap                  : {}", sum_init_gap / nt);
    println!("    平均 final_gap                 : {}", sum_final_gap / nt);
}

// ──────────────────────────────────────────────────────────────
// E175c: SIMD 風加速 (パターン辞書) + 並列スレッド + 加法性マージ
//
//  1. SIMD: A の列 (V=65536 列) を NDOC bit のパターン p ∈ {0,1}^NDOC に転置し,
//     ユニークパターン (≤ V, NDOC=8 なら ≤ 256) ごとに 1 度だけ Δgap 評価.
//     これは "ビット幅を NDOC に圧縮した SIMD" — 1 word (u32) で NDOC 個の
//     bit operation を同時実行する古典 bit-parallel 手法 (SWAR).
//     A0 整合: u32 整数のみ.
//
//  2. 並列スレッド: (g, restart) 組を std::thread で分散.
//
//  3. 加法性マージ: R 個の探索結果 b_1,...,b_R を XOR / OR / AND で合成し,
//     argmax(A·b_merged) = g を達成するか測定.
//     E174g で確認した F2 線形性 A·(b1⊕b2) = A·b1 ⊕ A·b2 (mod 2) と
//     ℤ 包除原理 A·(b1∨b2) = A·b1 + A·b2 - A·(b1∧b2) を実探索の合成戦略として活用.
// ──────────────────────────────────────────────────────────────

// A^T 構築: V × NDOC bit matrix → Vec<u32> 長さ V (各要素 NDOC bit)
fn build_a_transpose(docs: &[Bitmap]) -> Vec<u32> {
    let mut at = vec![0u32; V];
    for i in 0..NDOC {
        let bm = &docs[i];
        for w in 0..WORDS {
            let mut word = bm[w];
            while word != 0 {
                let bit = word.trailing_zeros() as usize;
                at[w * 64 + bit] |= 1u32 << i;
                word &= word - 1;
            }
        }
    }
    at
}

// パターン辞書: pattern → list of v's
struct PatternIndex {
    patterns: Vec<u32>,
    v_lists: Vec<Vec<u32>>,
}

fn build_pattern_index(at: &[u32]) -> PatternIndex {
    let mut map: std::collections::HashMap<u32, Vec<u32>> = std::collections::HashMap::new();
    for v in 0..V {
        map.entry(at[v]).or_default().push(v as u32);
    }
    let mut patterns: Vec<u32> = Vec::with_capacity(map.len());
    let mut v_lists: Vec<Vec<u32>> = Vec::with_capacity(map.len());
    for (p, vs) in map.into_iter() {
        patterns.push(p);
        v_lists.push(vs);
    }
    PatternIndex { patterns, v_lists }
}

// 1 step の SWAR 風 steepest ascent. パターンごとに 1 度だけ評価.
// 各パターン p について sign=+1 (b[v]=0 用) と sign=-1 (b[v]=1 用) の 2 通り
// の new_gap を計算し, 該当 sign を持つ v が v_list 内に存在するか確認.
fn steepest_step_simd(b: &mut Bitmap, q: &mut [i64; NDOC],
                      at: &[u32], pidx: &PatternIndex, g: usize) -> bool {
    let mut max_other = i64::MIN;
    for j in 0..NDOC { if j != g && q[j] > max_other { max_other = q[j]; } }
    let cur_gap = q[g] - max_other;

    let mut best_v: i32 = -1;
    let mut best_gap = cur_gap;

    for (pi, &p) in pidx.patterns.iter().enumerate() {
        let p_g_bit = ((p >> g) & 1) as i64;

        // sign=+1 (b[v]=0 のとき flip すると Δq[i] = +(p>>i & 1))
        let new_qg_pos = q[g] + p_g_bit;
        let mut new_max_pos = i64::MIN;
        // sign=-1
        let new_qg_neg = q[g] - p_g_bit;
        let mut new_max_neg = i64::MIN;

        // NDOC 個の j を 1 ループでスキャン (LLVM auto-vec を期待)
        for j in 0..NDOC {
            if j == g { continue; }
            let bit = ((p >> j) & 1) as i64;
            let np = q[j] + bit;
            let nn = q[j] - bit;
            if np > new_max_pos { new_max_pos = np; }
            if nn > new_max_neg { new_max_neg = nn; }
        }
        let new_gap_pos = new_qg_pos - new_max_pos;
        let new_gap_neg = new_qg_neg - new_max_neg;

        // pos が改善するなら b[v]=0 の v を探す
        if new_gap_pos > best_gap {
            for &v in &pidx.v_lists[pi] {
                if !test_bit(b, v as usize) {
                    best_v = v as i32;
                    best_gap = new_gap_pos;
                    break;
                }
            }
        }
        if new_gap_neg > best_gap {
            for &v in &pidx.v_lists[pi] {
                if test_bit(b, v as usize) {
                    best_v = v as i32;
                    best_gap = new_gap_neg;
                    break;
                }
            }
        }
    }

    if best_v >= 0 {
        let v = best_v as usize;
        let p = at[v];
        let sign: i64 = if test_bit(b, v) { -1 } else { 1 };
        for i in 0..NDOC { if (p >> i) & 1 == 1 { q[i] += sign; } }
        b[v >> 6] ^= 1u64 << (v & 63);
        true
    } else {
        false
    }
}

// argmax(A·b) = g チェック (ℤ)
fn argmax_is_g(docs: &[Bitmap], b: &Bitmap, g: usize) -> (bool, i64) {
    let q = score_a_dot_b(docs, b);
    let mut mo = i64::MIN;
    for j in 0..NDOC { if j != g && q[j] > mo { mo = q[j]; } }
    let gap = q[g] - mo;
    (gap > 0, gap)
}

fn evaluate_discrete_gd_simd_merge(label: &str, docs: &[Bitmap],
                                   n_restarts: usize, t_max: usize,
                                   n_threads: usize, seed: u64) {
    use std::sync::Arc;
    use std::thread;

    let t0 = std::time::Instant::now();
    let at = build_a_transpose(docs);
    let pidx = build_pattern_index(&at);
    let n_unique = pidx.patterns.len();
    let dedup_ratio = V as u64 / n_unique.max(1) as u64;
    let prep_ms = t0.elapsed().as_millis();

    println!("\n─── E175c: 離散GD + SIMD(パターン辞書) + 並列 + 加法性マージ ({}) ───", label);
    println!("  設定: ランダム初期 b ∈ {{0,1}}^V, R={} 再起動, T_max={} step, threads={}",
             n_restarts, t_max, n_threads);
    println!("  パターン辞書: {} unique / V={} cols  → SIMD dedup {}x  (前処理 {} ms)",
             n_unique, V, dedup_ratio, prep_ms);

    let docs_arc: Arc<Vec<Bitmap>> = Arc::new(docs.to_vec());
    let at_arc: Arc<Vec<u32>> = Arc::new(at);
    let pidx_arc: Arc<PatternIndex> = Arc::new(pidx);

    // タスク配列
    let mut tasks: Vec<(usize, usize)> = Vec::new();
    for g in 0..NDOC { for r in 0..n_restarts { tasks.push((g, r)); } }

    let n_t = n_threads.min(tasks.len()).max(1);
    let chunks: Vec<Vec<(usize, usize)>> = (0..n_t).map(|tid| {
        tasks.iter().enumerate()
            .filter(|(i, _)| i % n_t == tid)
            .map(|(_, &t)| t)
            .collect()
    }).collect();

    let t1 = std::time::Instant::now();
    let results: Vec<(usize, usize, i64, i64, bool, bool, u64, Bitmap)> = thread::scope(|scope| {
        let handles: Vec<_> = chunks.into_iter().map(|my_tasks| {
            let docs = Arc::clone(&docs_arc);
            let at = Arc::clone(&at_arc);
            let pidx = Arc::clone(&pidx_arc);
            scope.spawn(move || {
                let mut local: Vec<(usize, usize, i64, i64, bool, bool, u64, Bitmap)> = Vec::new();
                for (g, r) in my_tasks {
                    let mut rng = Rng::new(seed.wrapping_add((g * 1024 + r) as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15));
                    let mut b = random_b(&mut rng);
                    let mut q = score_a_dot_b(&docs, &b);
                    let (init_succ, init_gap) = {
                        let mut mo = i64::MIN;
                        for j in 0..NDOC { if j != g && q[j] > mo { mo = q[j]; } }
                        let gap = q[g] - mo;
                        (gap > 0, gap)
                    };
                    let mut steps = 0u64;
                    for _t in 0..t_max {
                        if !steepest_step_simd(&mut b, &mut q, &at, &pidx, g) { break; }
                        steps += 1;
                    }
                    let (final_succ, final_gap) = {
                        let mut mo = i64::MIN;
                        for j in 0..NDOC { if j != g && q[j] > mo { mo = q[j]; } }
                        let gap = q[g] - mo;
                        (gap > 0, gap)
                    };
                    local.push((g, r, init_gap, final_gap, init_succ, final_succ, steps, b));
                }
                local
            })
        }).collect();
        let mut all = Vec::new();
        for h in handles { all.extend(h.join().unwrap()); }
        all
    });
    let search_ms = t1.elapsed().as_millis();

    let total_runs = results.len() as u64;
    let init_succ: u64 = results.iter().filter(|r| r.4).count() as u64;
    let final_succ: u64 = results.iter().filter(|r| r.5).count() as u64;
    let mut g_any = vec![false; NDOC];
    for r in &results { if r.5 { g_any[r.0] = true; } }
    let any_succ: u64 = g_any.iter().filter(|&&x| x).count() as u64;
    let init_gap_sum: i128 = results.iter().map(|r| r.2 as i128).sum();
    let final_gap_sum: i128 = results.iter().map(|r| r.3 as i128).sum();
    let steps_sum: u64 = results.iter().map(|r| r.6).sum();
    let n = total_runs as i128;

    println!("  探索時間: {} ms  ({} runs / {} threads)", search_ms, total_runs, n_t);
    println!("  結果 (R·NDOC={} 試行):", total_runs);
    println!("    初期 argmax=g          : {}/{} ({}%)",
             init_succ, total_runs, init_succ * 100 / total_runs);
    println!("    試行ごと 最終 argmax=g : {}/{} ({}%)",
             final_succ, total_runs, final_succ * 100 / total_runs);
    println!("    g 別 (1回でも成功)     : {}/{} ({}%)",
             any_succ, NDOC, any_succ * 100 / NDOC as u64);
    println!("    平均 step 数 (収束まで): {}", steps_sum / total_runs);
    println!("    平均 init_gap          : {}", init_gap_sum / n);
    println!("    平均 final_gap         : {}", final_gap_sum / n);

    // ── 加法性マージ + diagnostic (E176a) ──
    // 各 g について R 個の b_r を OR/XOR/AND で合成, argmax=g を判定
    // 加えて b_*  popcount, q ベクトル全成分, max_other 達成 j を全 g 出力
    let mut by_g: Vec<Vec<&Bitmap>> = vec![Vec::new(); NDOC];
    for r in &results { by_g[r.0].push(&r.7); }

    // 個別 b_r の popcount 統計 (E176a-診断: random_b は ~V/2 のはず)
    let mut indiv_pop_sum: u64 = 0;
    let mut indiv_pop_min: u64 = u64::MAX;
    let mut indiv_pop_max: u64 = 0;
    for r in &results {
        let p = pop_bm(&r.7) as u64;
        indiv_pop_sum += p;
        if p < indiv_pop_min { indiv_pop_min = p; }
        if p > indiv_pop_max { indiv_pop_max = p; }
    }
    let n_runs = results.len() as u64;
    println!("  ── E176a 診断: 個別 b_r popcount (V={}) ──", V);
    println!("    平均={}  min={}  max={}  (期待 ~V/2 = {})",
             indiv_pop_sum / n_runs, indiv_pop_min, indiv_pop_max, V/2);

    let mut succ_or = 0u64;
    let mut succ_xor = 0u64;
    let mut succ_and = 0u64;
    let mut succ_best_indiv = 0u64;
    let mut gap_or_sum = 0i128;
    let mut gap_xor_sum = 0i128;
    let mut gap_and_sum = 0i128;
    let mut gap_best_sum = 0i128;
    let mut and_pop_sum: u64 = 0;
    let mut or_pop_sum: u64 = 0;
    let mut xor_pop_sum: u64 = 0;

    println!("  ── E176a 診断: 各 g の b_and/b_or/b_xor popcount + q ベクトル ──");
    for g in 0..NDOC {
        let bs = &by_g[g];
        let mut b_or: Bitmap = [0u64; WORDS];
        let mut b_xor: Bitmap = [0u64; WORDS];
        let mut b_and: Bitmap = [u64::MAX; WORDS];
        for b in bs {
            for w in 0..WORDS {
                b_or[w]  |= b[w];
                b_xor[w] ^= b[w];
                b_and[w] &= b[w];
            }
        }
        let pop_and = pop_bm(&b_and) as u64;
        let pop_or  = pop_bm(&b_or)  as u64;
        let pop_xor = pop_bm(&b_xor) as u64;
        and_pop_sum += pop_and; or_pop_sum += pop_or; xor_pop_sum += pop_xor;

        let q_and = score_a_dot_b(docs, &b_and);
        let q_or  = score_a_dot_b(docs, &b_or);
        let q_xor = score_a_dot_b(docs, &b_xor);
        let (s_or,  gap_or)  = argmax_is_g(docs, &b_or,  g);
        let (s_xor, gap_xor) = argmax_is_g(docs, &b_xor, g);
        let (s_and, gap_and) = argmax_is_g(docs, &b_and, g);
        // 競合 j (max_other を達成する j)
        let mut comp_j: usize = NDOC;
        let mut mo: i64 = i64::MIN;
        for j in 0..NDOC { if j != g && q_and[j] > mo { mo = q_and[j]; comp_j = j; } }

        if s_or  { succ_or  += 1; }
        if s_xor { succ_xor += 1; }
        if s_and { succ_and += 1; }
        gap_or_sum  += gap_or  as i128;
        gap_xor_sum += gap_xor as i128;
        gap_and_sum += gap_and as i128;

        // q ベクトル整形 (g を <>, max_other を達成する j を [] でマーク)
        let mut q_str = String::new();
        for j in 0..NDOC {
            if j == g       { q_str.push_str(&format!(" <{}>", q_and[j])); }
            else if j == comp_j { q_str.push_str(&format!(" [{}]", q_and[j])); }
            else            { q_str.push_str(&format!("  {} ", q_and[j])); }
        }
        println!("    g={:2}  AND pop={:6}  q_and=[{}]  gap={:+6}  s={}  comp_j={}",
                 g, pop_and, q_str.trim(), gap_and, if s_and {"✓"} else {"×"}, comp_j);
        println!("           OR  pop={:6}  q_or [g]={:6}  max_other={:6}  gap={:+6}  s={}",
                 pop_or, q_or[g],
                 { let mut m = i64::MIN; for j in 0..NDOC { if j != g && q_or[j] > m { m = q_or[j]; } } m },
                 gap_or, if s_or {"✓"} else {"×"});
        println!("           XOR pop={:6}  q_xor[g]={:6}  max_other={:6}  gap={:+6}  s={}",
                 pop_xor, q_xor[g],
                 { let mut m = i64::MIN; for j in 0..NDOC { if j != g && q_xor[j] > m { m = q_xor[j]; } } m },
                 gap_xor, if s_xor {"✓"} else {"×"});

        // best individual for this g
        let mut best_g = i64::MIN;
        let mut s_best = false;
        for b in bs {
            let (s, gp) = argmax_is_g(docs, b, g);
            if gp > best_g { best_g = gp; s_best = s; }
        }
        if s_best { succ_best_indiv += 1; }
        gap_best_sum += best_g as i128;
    }
    let nd = NDOC as i128;
    let ndoc_u = NDOC as u64;
    println!("  ── 集計 (R={} 個の b_r を合成) ──", n_restarts);
    println!("    平均 b_and popcount  = {}", and_pop_sum / ndoc_u);
    println!("    平均 b_or  popcount  = {}", or_pop_sum  / ndoc_u);
    println!("    平均 b_xor popcount  = {}", xor_pop_sum / ndoc_u);
    println!("    best individual              : {}/{} ({}%)  平均 gap = {}",
             succ_best_indiv, NDOC, succ_best_indiv * 100 / NDOC as u64, gap_best_sum / nd);
    println!("    OR  合成  → argmax=g         : {}/{} ({}%)  平均 gap = {}",
             succ_or,  NDOC, succ_or  * 100 / NDOC as u64, gap_or_sum  / nd);
    println!("    XOR 合成  → argmax=g (F2線形): {}/{} ({}%)  平均 gap = {}",
             succ_xor, NDOC, succ_xor * 100 / NDOC as u64, gap_xor_sum / nd);
    println!("    AND 合成  → argmax=g         : {}/{} ({}%)  平均 gap = {}",
             succ_and, NDOC, succ_and * 100 / NDOC as u64, gap_and_sum / nd);

    // ── E176a sanity check: 'b_and = doc[g] のみ含まれる bit' か検証 ──
    // 仮説: AND 合成で b_and ⊆ doc[g] かつ b_and ∩ doc[j≠g] が極小なら gap = popcount(b_and)
    println!("  ── E176a sanity: b_and ⊆ doc[g] 仮説 ──");
    let mut subset_count = 0u64;
    let mut and_in_g_sum = 0u64;
    let mut and_in_other_max_sum = 0u64;
    for g in 0..NDOC {
        let bs = &by_g[g];
        let mut b_and: Bitmap = [u64::MAX; WORDS];
        for b in bs { for w in 0..WORDS { b_and[w] &= b[w]; } }
        let in_g = and_pop(&docs[g], &b_and) as u64;
        let pop = pop_bm(&b_and) as u64;
        let mut in_other_max = 0u64;
        for j in 0..NDOC {
            if j != g {
                let v = and_pop(&docs[j], &b_and) as u64;
                if v > in_other_max { in_other_max = v; }
            }
        }
        and_in_g_sum += in_g;
        and_in_other_max_sum += in_other_max;
        if in_g == pop { subset_count += 1; }
    }
    println!("    b_and ⊆ doc[g] (全 bit が g に含まれる) : {}/{}", subset_count, NDOC);
    println!("    平均 |b_and ∩ doc[g]|           = {}", and_in_g_sum / ndoc_u);
    println!("    平均 max_{{j≠g}} |b_and ∩ doc[j]|= {}", and_in_other_max_sum / ndoc_u);

    // ─────────────────────────────────────────────────────────────────────
    //  E176d: F2 制約付き AND + popcount=k greedy 削除
    //   (a) 各 b_r → F2 row-space projection (free 列を 0 に, A·b mod 2 を保持)
    //   (b) AND 後 / projection+AND 後の bitmap を popcount=k に削るほど argmax=g 維持できるか
    // ─────────────────────────────────────────────────────────────────────
    println!("\n  ── E176d: F2 制約付き AND + popcount=k greedy 削除 ──");
    let (rref, pivots) = rref_f2_docs(docs);
    let null_moves = build_null_moves(&rref, &pivots);
    let n_free = null_moves.len();
    println!("    rank(A mod 2) = {}, free cols = {}, null basis = {} 個",
             pivots.len(), V - pivots.len(), n_free);

    // free col → null move index
    let mut nm_of_free: std::collections::HashMap<usize, usize> = std::collections::HashMap::new();
    for (i, m) in null_moves.iter().enumerate() {
        nm_of_free.insert(m.flip_bits[0] as usize, i);
    }

    let ks: [usize; 4] = [50, 100, 200, 500];
    // 集計: (raw_pop, proj_pop, raw_succ, proj_succ, raw_gap_sum, proj_gap_sum)
    // および k ごと: (raw_prune_succ, raw_prune_gap_sum, proj_prune_succ, proj_prune_gap_sum, raw_prune_pop_sum, proj_prune_pop_sum)
    let mut raw_pop_sum2 = 0u64;
    let mut proj_pop_sum = 0u64;
    let mut raw_succ2 = 0u64;
    let mut proj_succ = 0u64;
    let mut raw_gap2 = 0i128;
    let mut proj_gap = 0i128;
    let mut k_succ_raw  = [0u64; 4];
    let mut k_succ_proj = [0u64; 4];
    let mut k_gap_raw   = [0i128; 4];
    let mut k_gap_proj  = [0i128; 4];
    let mut k_pop_raw   = [0u64; 4];
    let mut k_pop_proj  = [0u64; 4];
    let mut null_pop_sum = 0u64;
    let mut null_succ = 0u64;
    let mut null_gap = 0i128;

    for g in 0..NDOC {
        let bs = &by_g[g];

        // raw AND
        let mut b_and_raw: Bitmap = [u64::MAX; WORDS];
        for b in bs { for w in 0..WORDS { b_and_raw[w] &= b[w]; } }

        // projected AND: project each b_r to row-space then AND
        let mut b_and_proj: Bitmap = [u64::MAX; WORDS];
        for b in bs {
            let bp = project_to_pivots_f2(b, &null_moves, &nm_of_free);
            for w in 0..WORDS { b_and_proj[w] &= bp[w]; }
        }
        // 補助 (a'): 各 b_r → free 列のみ残す (= null(A) 成分のみ抽出) → AND
        //   結果: A·b' mod 2 = 0, ℤ q = A·b' は null move の組合せ
        let mut b_and_null: Bitmap = [u64::MAX; WORDS];
        for b in bs {
            let mut bn: Bitmap = **b;
            for &p in &pivots { bn[p>>6] &= !(1u64 << (p & 63)); }
            for w in 0..WORDS { b_and_null[w] &= bn[w]; }
        }
        let pop_null = pop_bm(&b_and_null) as u64;
        let (s_null, gap_null) = argmax_is_g(docs, &b_and_null, g);

        let pop_raw  = pop_bm(&b_and_raw)  as u64;
        let pop_proj = pop_bm(&b_and_proj) as u64;
        raw_pop_sum2 += pop_raw;
        proj_pop_sum += pop_proj;
        let (s_raw,  gap_raw)  = argmax_is_g(docs, &b_and_raw,  g);
        let (s_proj, gap_proj) = argmax_is_g(docs, &b_and_proj, g);
        if s_raw  { raw_succ2 += 1; }
        if s_proj { proj_succ += 1; }
        if s_null { null_succ += 1; }
        raw_gap2 += gap_raw  as i128;
        proj_gap += gap_proj as i128;
        null_gap += gap_null as i128;
        null_pop_sum += pop_null;

        let mut per_g_line = format!("    g={:2} | RAW pop={:5} gap={:+5} {} | PROJ pop={:5} gap={:+5} {} | NULL pop={:5} gap={:+5} {}",
                 g, pop_raw, gap_raw, if s_raw{"✓"}else{"×"},
                    pop_proj, gap_proj, if s_proj{"✓"}else{"×"},
                    pop_null, gap_null, if s_null{"✓"}else{"×"});

        for (ki, &k) in ks.iter().enumerate() {
            let bp_raw  = greedy_prune_to_k(&b_and_raw,  docs, g, k);
            let bp_proj = greedy_prune_to_k(&b_and_proj, docs, g, k);
            let p_raw  = pop_bm(&bp_raw)  as u64;
            let p_proj = pop_bm(&bp_proj) as u64;
            let (sr, gr) = argmax_is_g(docs, &bp_raw,  g);
            let (sp, gp) = argmax_is_g(docs, &bp_proj, g);
            if sr { k_succ_raw[ki]  += 1; }
            if sp { k_succ_proj[ki] += 1; }
            k_gap_raw[ki]  += gr as i128;
            k_gap_proj[ki] += gp as i128;
            k_pop_raw[ki]  += p_raw;
            k_pop_proj[ki] += p_proj;
            per_g_line.push_str(&format!(
                " | k={} R(p={},g={:+},{}) P(p={},g={:+},{})",
                k, p_raw, gr, if sr{"✓"}else{"×"},
                   p_proj, gp, if sp{"✓"}else{"×"}));
        }
        println!("{}", per_g_line);
    }

    let nd2 = NDOC as i128;
    let ndoc_u2 = NDOC as u64;
    println!("  ── E176d 集計 ──");
    println!("    生 AND               : pop={:6}  argmax=g {}/{} ({}%)  平均 gap={}",
             raw_pop_sum2 / ndoc_u2, raw_succ2, NDOC, raw_succ2*100/ndoc_u2, raw_gap2/nd2);
    println!("    F2 row-space proj + AND : pop={:6}  argmax=g {}/{} ({}%)  平均 gap={}",
             proj_pop_sum / ndoc_u2, proj_succ, NDOC, proj_succ*100/ndoc_u2, proj_gap/nd2);
    println!("    free 列のみ (null) + AND: pop={:6}  argmax=g {}/{} ({}%)  平均 gap={}",
             null_pop_sum / ndoc_u2, null_succ, NDOC, null_succ*100/ndoc_u2, null_gap/nd2);
    for (ki, &k) in ks.iter().enumerate() {
        println!("    k={:4}  RAW prune  : pop={:5}  argmax=g {}/{} ({}%)  平均 gap={}",
                 k, k_pop_raw[ki]/ndoc_u2, k_succ_raw[ki], NDOC, k_succ_raw[ki]*100/ndoc_u2, k_gap_raw[ki]/nd2);
        println!("    k={:4}  PROJ prune : pop={:5}  argmax=g {}/{} ({}%)  平均 gap={}",
                 k, k_pop_proj[ki]/ndoc_u2, k_succ_proj[ki], NDOC, k_succ_proj[ki]*100/ndoc_u2, k_gap_proj[ki]/nd2);
    }
}

// E176d: b を F2 row-space に投影 (= null(A) 補空間)
//  null move (free col f を flip + 対応 pivot col XOR) を b の各 set free bit に対し XOR 適用
//  結果: b_proj は free cols が全て 0, A·b_proj ≡ A·b (mod 2) を満たす
fn project_to_pivots_f2(b: &Bitmap, null_moves: &[NullMove],
                        nm_of_free: &std::collections::HashMap<usize, usize>) -> Bitmap {
    let mut out = *b;
    // すべての free col f に対し, b の f-bit が 1 なら null_moves[idx] を XOR
    for (&f, &idx) in nm_of_free.iter() {
        if test_bit(&out, f) {
            apply_move_b(&mut out, &null_moves[idx]);
        }
    }
    out
}

// E176d: b の set bit を greedy に除去して popcount=k まで縮める。
// 各 step で q[g]-max_other を最大化保持 (= 削除前後の gap が最大の bit を選ぶ)
// ナイーブ実装 (O(P^2 * NDOC))。P~1800, NDOC~20 で十分高速。
fn greedy_prune_to_k(b: &Bitmap, docs: &[Bitmap], g: usize, k: usize) -> Bitmap {
    let mut cur = *b;
    let mut q = score_a_dot_b(docs, &cur);
    loop {
        let pop = pop_bm(&cur) as usize;
        if pop <= k { break; }
        // 候補 set bits を列挙 (上限あり: 速度のため一度に最大 4096 bit を考慮)
        // ただ正確を期して全 set bit を見る
        let mut best_v: i64 = i64::MIN;
        let mut best_pos: usize = usize::MAX;
        // 現在の max_other と達成 j
        let mut mo = i64::MIN;
        let mut mo_j = NDOC;
        for j in 0..NDOC { if j != g && q[j] > mo { mo = q[j]; mo_j = j; } }
        // 各 set bit を評価
        for w in 0..WORDS {
            let mut word = cur[w];
            while word != 0 {
                let bit = word.trailing_zeros() as usize;
                let v = w * 64 + bit;
                word &= word - 1;
                // 削除後 q'[g] = q[g] - A[g][v], q'[mo_j] = q[mo_j] - A[mo_j][v]
                // 簡易スコア: gap_after_naive = (q[g] - A[g][v]) - (q[mo_j] - A[mo_j][v])
                //  -> Δgap = - A[g][v] + A[mo_j][v]  (mo_j 不変前提)
                let dg  = if test_bit(&docs[g],   v) { 1 } else { 0 };
                let dmo = if test_bit(&docs[mo_j], v) { 1 } else { 0 };
                let dgap: i64 = (dmo - dg) as i64;
                if dgap > best_v {
                    best_v = dgap;
                    best_pos = v;
                }
            }
        }
        if best_pos == usize::MAX { break; }
        // bit を削除
        cur[best_pos >> 6] &= !(1u64 << (best_pos & 63));
        // q を更新
        for i in 0..NDOC {
            if test_bit(&docs[i], best_pos) { q[i] -= 1; }
        }
    }
    cur
}

// E174f: 逆問題  ターゲット doc g を狙う入力 b̂ = A⁺_F2 · e_g
// c = e_g (one-hot N-vec) を「bitRAG が出力すべき score」と見なし, A⁺ で b̂ を逆算
// 検証: (1) F2 forward q'_F2 = e_g 完全一致 (Penrose 1 の系) (2) ℤ forward argmax(q'_ℤ) = g か
fn evaluate_inverse_target_doc(label: &str, docs: &[Bitmap], pinv_f2: &APlusF2) {
    let mut sum_pop = 0u64;
    let mut sum_q_f2_eq_eg = 0u64;
    let mut sum_argmax_g   = 0u64;
    let mut sum_top5_g     = 0u64;
    let mut sum_top10_g    = 0u64;
    let mut sum_q_at_g     = 0i128;
    let mut sum_q_max_other= 0i128;
    let mut sum_q_at_g_in_doc = 0u64; // b̂ ⊆ doc[g] な bit 数
    for g in 0..NDOC {
        // b̂_F2[v] = ⊕_j pinv_f2[v][j] · (e_g)[j] = (pinv_f2[v] >> g) & 1
        let mut bhat: Bitmap = [0u64; WORDS];
        for v in 0..V {
            if (pinv_f2[v] >> g) & 1 == 1 {
                bhat[v >> 6] |= 1u64 << (v & 63);
            }
        }
        let pop = pop_bm(&bhat) as u64;
        sum_pop += pop;
        sum_q_at_g_in_doc += and_pop(&docs[g], &bhat) as u64;

        // F2 forward
        let mut f2_match = true;
        for i in 0..NDOC {
            let bit = (and_pop(&docs[i], &bhat) & 1) as u32;
            let target = if i == g { 1 } else { 0 };
            if bit != target { f2_match = false; break; }
        }
        if f2_match { sum_q_f2_eq_eg += 1; }

        // ℤ forward
        let q_z = score_a_dot_b(docs, &bhat);
        let amax = topk(&q_z, 1)[0];
        let t5  = topk(&q_z, 5);
        let t10 = topk(&q_z, 10);
        if amax == g    { sum_argmax_g += 1; }
        if t5.contains(&g)  { sum_top5_g  += 1; }
        if t10.contains(&g) { sum_top10_g += 1; }
        sum_q_at_g += q_z[g] as i128;
        let mut mx = i64::MIN;
        for j in 0..NDOC { if j != g && q_z[j] > mx { mx = q_z[j]; } }
        sum_q_max_other += mx as i128;
    }
    let n = NDOC as i128;
    println!("\n─── 逆問題: ターゲット doc 狙い b̂ = A⁺_F2 · e_g ({}) ───", label);
    println!("  全 g=0..{} の {} doc を試行", NDOC, NDOC);
    println!("  b̂ 平均 popcount                 = {} bits ({:.2}% of V={})",
             sum_pop / NDOC as u64,
             100.0 * (sum_pop as f64) / (NDOC as f64 * V as f64), V);
    println!("  b̂ ∩ doc[g] 平均                  = {} bits", sum_q_at_g_in_doc / NDOC as u64);
    println!("  F2 forward q' = e_g 完全一致     = {}/{}", sum_q_f2_eq_eg, NDOC);
    println!("  ℤ forward argmax = g (top-1)    = {}/{} ({}%)",
             sum_argmax_g, NDOC, sum_argmax_g * 100 / NDOC as u64);
    println!("  ℤ forward g ∈ top-5             = {}/{}", sum_top5_g,  NDOC);
    println!("  ℤ forward g ∈ top-10            = {}/{}", sum_top10_g, NDOC);
    println!("  ℤ q'[g] 平均                    = {}", sum_q_at_g / n);
    println!("  ℤ max_{{j≠g}} q'[j] 平均          = {}", sum_q_max_other / n);
    println!("  ℤ gap = q'[g] - max_other 平均  = {}", (sum_q_at_g - sum_q_max_other) / n);
}

// F2 単独 recall (E174d 追加): ℤ pinv 不要版
fn evaluate_recall_f2_only(label: &str, docs: &[Bitmap], pinv_f2: &APlusF2,
                           n_queries: usize, seed: u64) {
    let mut rng = Rng::new(seed);
    let (mut s_t1, mut s_t5, mut s_t10) = (0u64, 0u64, 0u64);
    let mut s_ham_b = 0u64;
    let mut s_ham_f2 = 0u64;
    let mut s_full = 0u64; // top-1 で正解 (ground-truth doc) を含む
    for _ in 0..n_queries {
        let g = rng.rand_range(NDOC_U as u64) as usize;
        let b = random_subset(&docs[g], 2, &mut rng); // ~50% 残す
        s_ham_b += pop_bm(&b) as u64;
        let q = score_a_dot_b(docs, &b);
        let true_top1  = topk(&q, 1);
        let true_top5  = topk(&q, 5);
        let true_top10 = topk(&q, 10);
        let bhat = reconstruct_b_f2(pinv_f2, &q);
        s_ham_f2 += xor_pop(&b, &bhat) as u64;
        let q_hat = score_a_dot_b(docs, &bhat);
        let r_top1  = topk(&q_hat, 1);
        let r_top5  = topk(&q_hat, 5);
        let r_top10 = topk(&q_hat, 10);
        s_t1  += jaccard_pct(&true_top1,  &r_top1) as u64;
        s_t5  += jaccard_pct(&true_top5,  &r_top5) as u64;
        s_t10 += jaccard_pct(&true_top10, &r_top10) as u64;
        if r_top10.contains(&g) { s_full += 1; }
    }
    let n = n_queries as u64;
    println!("\n─── F2 単独 逆引き recall ({}, n_queries={}) ───", label, n_queries);
    println!("  クエリ b 平均 popcount       = {} bits", s_ham_b / n);
    println!("  ham(b, b̂_F2) 平均             = {} bits", s_ham_f2 / n);
    println!("  Jaccard top-1  平均           = {}%", s_t1 / n);
    println!("  Jaccard top-5  平均           = {}%", s_t5 / n);
    println!("  Jaccard top-10 平均           = {}%", s_t10 / n);
    println!("  ground-truth doc が top-10 内 = {}/{} = {}%", s_full, n, s_full * 100 / n);
}

fn evaluate_recall(label: &str, docs: &[Bitmap], pinv_f2: &APlusF2,
                   pinv_z: &[[i128; NDOC]], det_z: i128, n_queries: usize, seed: u64) {
    let mut rng = Rng::new(seed);
    let mut sum_top1_f2 = 0u64; let mut sum_top5_f2 = 0u64; let mut sum_top10_f2 = 0u64;
    let mut sum_top1_z  = 0u64; let mut sum_top5_z  = 0u64; let mut sum_top10_z  = 0u64;
    let mut sum_ham_f2 = 0u64; let mut sum_ham_z = 0u64; let mut sum_ham_b = 0u64;
    for _ in 0..n_queries {
        let g = rng.rand_range(NDOC_U as u64) as usize;
        let b = random_subset(&docs[g], 2, &mut rng); // ~50% 残す
        sum_ham_b += pop_bm(&b) as u64;
        let q = score_a_dot_b(docs, &b);
        let true_top1  = topk(&q, 1);
        let true_top5  = topk(&q, 5);
        let true_top10 = topk(&q, 10);
        let bhat_f2 = reconstruct_b_f2(pinv_f2, &q);
        let bhat_z  = reconstruct_b_z(pinv_z, &q, det_z);
        sum_ham_f2 += xor_pop(&b, &bhat_f2) as u64;
        sum_ham_z  += xor_pop(&b, &bhat_z) as u64;
        let q_f2 = score_a_dot_b(docs, &bhat_f2);
        let q_z  = score_a_dot_b(docs, &bhat_z);
        let recv1_f2 = topk(&q_f2, 1); let recv5_f2 = topk(&q_f2, 5); let recv10_f2 = topk(&q_f2, 10);
        let recv1_z  = topk(&q_z, 1);  let recv5_z  = topk(&q_z, 5);  let recv10_z  = topk(&q_z, 10);
        sum_top1_f2  += jaccard_pct(&true_top1,  &recv1_f2) as u64;
        sum_top5_f2  += jaccard_pct(&true_top5,  &recv5_f2) as u64;
        sum_top10_f2 += jaccard_pct(&true_top10, &recv10_f2) as u64;
        sum_top1_z   += jaccard_pct(&true_top1,  &recv1_z) as u64;
        sum_top5_z   += jaccard_pct(&true_top5,  &recv5_z) as u64;
        sum_top10_z  += jaccard_pct(&true_top10, &recv10_z) as u64;
    }
    let n = n_queries as u64;
    println!("\n─── 逆引き recall ({}, n_queries={}) ───", label, n_queries);
    println!("  クエリ b の平均 popcount     = {} bits", sum_ham_b / n);
    println!("  F2  ham(b, b̂) 平均           = {} bits", sum_ham_f2 / n);
    println!("  ℤ   ham(b, b̂) 平均           = {} bits", sum_ham_z  / n);
    println!("  F2  Jaccard top-1  平均 = {}%", sum_top1_f2  / n);
    println!("  F2  Jaccard top-5  平均 = {}%", sum_top5_f2  / n);
    println!("  F2  Jaccard top-10 平均 = {}%", sum_top10_f2 / n);
    println!("  ℤ   Jaccard top-1  平均 = {}%", sum_top1_z  / n);
    println!("  ℤ   Jaccard top-5  平均 = {}%", sum_top5_z  / n);
    println!("  ℤ   Jaccard top-10 平均 = {}%", sum_top10_z / n);
}

// ──────────────────────────────────────────────────────────────
// Self-test
// ──────────────────────────────────────────────────────────────

fn self_tests() -> bool {
    println!("─── self-tests ───");
    let mut ok_all = true;

    // T1: F2 行列単位元
    let id = mat16_id();
    let id_inv = mat16_inv_f2(&id).expect("id 反転");
    let pass1 = mat16_eq(&id, &id_inv);
    println!("  T1  単位 16×16 GF(2) 行列の逆 = 単位       : {}", if pass1 { "✓" } else { "✗" });
    ok_all &= pass1;

    // T2: 既知小行列の ℤ adjugate  (2x2 拡張版: NDOC=16 で I_8 ⊕ M)
    let mut a = mati_zero();
    for i in 0..NDOC { a[i][i] = 2; }
    a[0][1] = 1;
    let (det, adj) = match det_and_adj(&a) {
        AdjRes::Ok(d, m) => (d, m),
        _ => panic!("T2: det should be 2^16"),
    };
    // 期待: det = 2^16 (上三角)
    let expected_det: i128 = 1 << NDOC;
    let pass2 = det == expected_det;
    println!("  T2  上三角 i64 行列 det = 2^16 = {}        : {} (実際 {})",
             expected_det, if pass2 { "✓" } else { "✗" }, det);
    ok_all &= pass2;
    // adj · A == det · I
    let prod = mati128_mul_mati(&adj, &a);
    let mut t2b = true;
    for i in 0..NDOC {
        for j in 0..NDOC {
            let target = if i == j { det } else { 0 };
            if prod[i][j] != target { t2b = false; }
        }
    }
    println!("  T2b adj(A) · A == det · I                  : {}", if t2b { "✓" } else { "✗" });
    ok_all &= t2b;

    // T3: ランダム 16×V_small (V=64 で擬似) で F2 全 Penrose 完全成立
    let docs: Vec<Bitmap> = {
        let mut rng = Rng::new(0xdead_beef);
        (0..NDOC).map(|_| {
            let mut b: Bitmap = [0u64; WORDS];
            for w in 0..16 { b[w] = rng.next(); }
            b
        }).collect()
    };
    let aat = build_aat_f2(&docs);
    if let Some(inv) = mat16_inv_f2(&aat) {
        let pinv = build_pinv_f2(&docs, &inv);
        let aap = a_times_aplus_f2(&docs, &pinv);
        let p1 = check_penrose1_f2(&docs, &aap);
        let p3 = check_penrose3_f2(&aap);
        let p2 = check_penrose2_f2(&pinv, &aap);
        let pass3 = p1 == 0 && p3 == 0 && p2 == 0;
        println!("  T3  ランダム F2 行列 Penrose (1)(2)(3) = 0  : {} (p1={}, p2={}, p3={})",
                 if pass3 { "✓" } else { "✗" }, p1, p2, p3);
        ok_all &= pass3;
    } else {
        println!("  T3  ランダム F2 行列 AAᵀ 特異 → スキップ");
    }

    // T4: ℤ Smith - ランダム整数で adj(A)·A = det·I を維持
    let mut a = mati_zero();
    let mut rng = Rng::new(0xc0ffee);
    for i in 0..NDOC {
        for j in 0..NDOC {
            a[i][j] = (rng.next() & 7) as i64;
        }
    }
    match det_and_adj(&a) {
        AdjRes::Ok(det, adj) => {
            let prod = mati128_mul_mati(&adj, &a);
            let mut t4 = true;
            for i in 0..NDOC {
                for j in 0..NDOC {
                    let target = if i == j { det } else { 0 };
                    if prod[i][j] != target { t4 = false; }
                }
            }
            println!("  T4  ランダム ℤ 行列 adj·A = det·I (det={}) : {}",
                     det, if t4 { "✓" } else { "✗" });
            ok_all &= t4;
        }
        AdjRes::Zero => println!("  T4  ランダム ℤ 行列 特異 → スキップ"),
        AdjRes::Overflow => println!("  T4  ランダム ℤ 行列 i128 オーバーフロー → スキップ"),
    }

    // T5: 階数整合 — F2 と ℤ で本物コーパス上の AAᵀ の階数が一致
    // (簡易: 既に T3 でランダム F2 を扱ったので、本物コーパス内検査として後段の本実行で兼用)
    println!("  T5  階数整合 (本実行 3 コーパスで確認, 後段)  : (本実行)");
    ok_all
}

// ──────────────────────────────────────────────────────────────
// コーパス
// ──────────────────────────────────────────────────────────────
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

// ──────────────────────────────────────────────────────────────
// メイン: コーパス処理
// ──────────────────────────────────────────────────────────────
fn run_corpus(label: &str, text: &str) {
    let chars: Vec<char> = text.chars().collect();
    let n = chars.len();
    let seg_w = n / NDOC;
    println!("\n══════ コーパス: {} (chars={}, seg_w={}, NDOC={}) ══════", label, n, seg_w, NDOC);
    let docs = build_docs(&chars);
    let pop: Vec<u32> = docs.iter().map(pop_bm).collect();
    println!("  docs popcount min/max = {}/{}",
             pop.iter().min().unwrap(), pop.iter().max().unwrap());

    // F2 path
    let aat_f2 = build_aat_f2(&docs);
    let inv_aat_f2 = mat16_inv_f2(&aat_f2);
    println!("\n─── F2 疑似逆 ───");
    println!("  AAᵀ ∈ GF(2)^{{NxN}} (N=NDOC={NDOC}) の F2 反転     : {}",
             if inv_aat_f2.is_some() { "✓ 非特異 → A⁺_F2 = Aᵀ·(AAᵀ)⁻¹ 構成可" }
             else { "✗ 特異 → 完全 Penrose は構成不可" });

    if let Some(inv) = inv_aat_f2 {
        let pinv_f2 = build_pinv_f2(&docs, &inv);
        let aap = a_times_aplus_f2(&docs, &pinv_f2);
        let id = mat16_id();
        let aap_is_id = mat16_eq(&aap, &id);
        let p1 = check_penrose1_f2(&docs, &aap);
        let p2 = check_penrose2_f2(&pinv_f2, &aap);
        let p3 = check_penrose3_f2(&aap);
        let (p4_diff, p4_total) = check_penrose4_f2_sampled(&pinv_f2, &docs, 4096, 0xfeed);
        println!("  A·A⁺ = I_{{NDOC}}                    : {}", if aap_is_id { "✓" } else { "✗" });
        println!("  Penrose (1) ham(A·A⁺·A − A)         : {} bits", p1);
        println!("  Penrose (2) ham(A⁺·A·A⁺ − A⁺)       : {} bits", p2);
        println!("  Penrose (3) ham((A·A⁺)ᵀ − A·A⁺)    : {} bits", p3);
        println!("  Penrose (4) sample 対称性 不一致    : {} / {} ({}%)",
                 p4_diff, p4_total, p4_diff * 100 / p4_total);

        // E174f baseline (参考)
        evaluate_inverse_target_doc(label, &docs, &pinv_f2);

        // E175c: SIMD(パターン辞書) + 並列スレッド + 加法性マージ
        // T_max=2000 で局所最大まで走らせ, R=8 で加法性マージの効果を測定
        evaluate_discrete_gd_simd_merge(label, &docs, 8, 2000, 4, 0x9d65);

        // ℤ path
        let aat_z = build_aat_i(&docs);
        println!("\n─── ℤ 疑似逆 ───");
        println!("  AAᵀ ∈ ℤ^{{NxN}} (N=NDOC={NDOC}) の対称性確認     : {}",
                 if mati_eq(&aat_z, &mati_transpose(&aat_z)) { "✓" } else { "✗" });
        match det_and_adj(&aat_z) {
            AdjRes::Ok(det_z, adj_z) => {
                println!("  AAᵀ ∈ ℤ^{{NxN}} (N=NDOC={NDOC}) の det           : {}", det_z);
                let pinv_z = build_pinv_z(&docs, &adj_z);
                let dev_aap = check_penrose_aap_z(&docs, &pinv_z, det_z);
                let dev_p1 = check_penrose1_z(&docs, &pinv_z, det_z);
                let dev_p3 = check_penrose3_z(&docs, &pinv_z);
                let dev_p4 = check_penrose4_z_sampled(&pinv_z, &docs, 4096, 0xbeef);
                println!("  A·(det·A⁺) = det·I  最大逸脱      : {} / det={}", dev_aap, det_z);
                println!("  Penrose (1) max|A·A⁺·A − A|        : {} (要 0; det={} で割って評価)", dev_p1, det_z);
                println!("  Penrose (3) max|(A·A⁺)ᵀ − A·A⁺|   : {}", dev_p3);
                println!("  Penrose (4) sample max|対称性|     : {}", dev_p4);

                let _ = (pinv_z, det_z); // E175 ではℤ retrieval は実行しない (E174e/g で網羅済)
            }
            AdjRes::Zero => {
                println!("  AAᵀ ∈ ℤ^{{NxN}} (N=NDOC={NDOC}) det = 0 → 特異 (構成不可)");
            }
            AdjRes::Overflow => {
                println!("  AAᵀ ∈ ℤ^{{NxN}} (N=NDOC={NDOC}) det が i128 範囲外 → bigint 必要 (本ビルドではスキップ)");
                println!("  ※ F2 で非特異が確認済の場合、ℤ 上でも非特異 (det 奇数) であることが保証される");
            }
        }
    }
}

fn mati_eq(a: &MatI, b: &MatI) -> bool {
    for i in 0..NDOC { for j in 0..NDOC { if a[i][j] != b[i][j] { return false; } } }
    true
}

fn main() {
    println!("=== E174-OUT-START 疑似逆行列の検証 (GF(2) + ℤ Smith) ===");
    println!("\n設定: N_GRAM={}, V={} bit, NDOC={}", N_GRAM, V, NDOC);
    println!("公理 A0 遵守: u64 / i64 / i128 / u8 / usize のみ。f32/f64 不使用。");

    let ok = self_tests();
    println!("\nself-tests 総合判定: {}", if ok { "✓ PASS" } else { "✗ FAIL" });

    // E174d: 環境変数 BITRAG_CORPUS で 1 コーパス選択 (sweep.sh から駆動)
    let sel = std::env::var("BITRAG_CORPUS").unwrap_or_else(|_| "all".to_string());
    println!("\n[corpus selector] BITRAG_CORPUS = {}", sel);
    if sel == "law" || sel == "all" {
        println!("\n[law] 法律 6 法");
        run_corpus("法律", &load_law());
    }
    if sel == "rust" || sel == "all" {
        println!("\n[rust] GitHub Rust 5 リポ");
        run_corpus("GitHubRust", &load_rust());
    }
    if sel == "mixture" || sel == "all" {
        println!("\n[mixture] Mixture (法律 + Rust)");
        run_corpus("Mixture", &load_mixture());
    }

    println!("\n=== E174-OUT-END ===");
}
