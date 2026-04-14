/// bloom.rs — 実験共通ユーティリティ
///
/// E37〜E40 で毎回コピーしていた関数をここに集約。
/// 新実験は `use bitrag_core::bloom::*;` して main() の差分だけ書けばよい。

use std::hint::black_box;
use std::time::Instant;

// ── ハッシュ ───────────────────────────────────────────────────────────────

pub fn fnv64_bytes(data: &[u8]) -> u64 {
    let mut h = 0xcbf29ce484222325u64;
    for &b in data { h ^= b as u64; h = h.wrapping_mul(0x100000001b3); }
    h
}

pub fn fnv64_str(s: &str) -> u64 { fnv64_bytes(s.as_bytes()) }

// ── bit操作 ───────────────────────────────────────────────────────────────

#[inline]
pub fn set_bit(b: &mut [u64], pos: usize) { b[pos / 64] |= 1u64 << (pos % 64); }

pub fn nw(total_bits: usize) -> usize { (total_bits + 63) / 64 }

// ── Jaccard (popcount) ────────────────────────────────────────────────────

pub fn jacc(a: &[u64], b: &[u64]) -> f64 {
    let (mut i, mut u) = (0u32, 0u32);
    for (x, y) in a.iter().zip(b) {
        i += (x & y).count_ones();
        u += (x | y).count_ones();
    }
    if u == 0 { 0.0 } else { i as f64 / u as f64 }
}

// ── バイト bloom filter ───────────────────────────────────────────────────

/// 混在: n=n_min..=n_max の全バイトgramを total_bits 空間にハッシュ
pub fn merged_filter(data: &[u8], n_min: usize, n_max: usize, total_bits: usize) -> Vec<u64> {
    let mut b = vec![0u64; nw(total_bits)];
    for n in n_min..=n_max {
        if data.len() < n { break; }
        for i in 0..=data.len() - n {
            set_bit(&mut b, fnv64_bytes(&data[i..i + n]) as usize % total_bits);
        }
    }
    b
}

/// 分割: n=n_min..=n_max 各サイズに slot_bits ビットを割り当て連続配置
pub fn part_filter(data: &[u8], n_min: usize, n_max: usize, slot_bits: usize) -> Vec<u64> {
    let n_types = n_max - n_min + 1;
    let mut b = vec![0u64; nw(slot_bits * n_types)];
    for (ti, n) in (n_min..=n_max).enumerate() {
        if data.len() < n { break; }
        let offset = ti * slot_bits;
        for i in 0..=data.len() - n {
            set_bit(&mut b, offset + fnv64_bytes(&data[i..i + n]) as usize % slot_bits);
        }
    }
    b
}

// ── char gram bloom filter ─────────────────────────────────────────────────

/// 混在: char n-gram (n=n_min..=n_max) を total_bits 空間にハッシュ
pub fn merged_char_filter(text: &str, n_min: usize, n_max: usize, total_bits: usize) -> Vec<u64> {
    let ch: Vec<char> = text.chars().collect();
    let mut b = vec![0u64; nw(total_bits)];
    for n in n_min..=n_max {
        if ch.len() < n { break; }
        for i in 0..=ch.len() - n {
            let g: String = ch[i..i + n].iter().collect();
            set_bit(&mut b, fnv64_str(&g) as usize % total_bits);
        }
    }
    b
}

/// 分割: char n-gram 各サイズに slot_bits ビットを割り当て
pub fn part_char_filter(text: &str, n_min: usize, n_max: usize, slot_bits: usize) -> Vec<u64> {
    let ch: Vec<char> = text.chars().collect();
    let n_types = n_max - n_min + 1;
    let mut b = vec![0u64; nw(slot_bits * n_types)];
    for (ti, n) in (n_min..=n_max).enumerate() {
        if ch.len() < n { break; }
        let offset = ti * slot_bits;
        for i in 0..=ch.len() - n {
            let g: String = ch[i..i + n].iter().collect();
            set_bit(&mut b, offset + fnv64_str(&g) as usize % slot_bits);
        }
    }
    b
}

// ── 統計 ──────────────────────────────────────────────────────────────────

pub fn avg_col(docs: &[Vec<u64>], bits: usize) -> f64 {
    docs.iter()
        .map(|d| d.iter().map(|w| w.count_ones() as f64).sum::<f64>())
        .sum::<f64>() / (docs.len() as f64 * bits as f64)
}

pub fn mae_v(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(x, y)| (x - y).abs()).sum::<f64>() / a.len() as f64
}

pub fn pearson(a: &[f64], b: &[f64]) -> f64 {
    let n = a.len() as f64;
    let ma = a.iter().sum::<f64>() / n;
    let mb = b.iter().sum::<f64>() / n;
    let num: f64 = a.iter().zip(b).map(|(x, y)| (x - ma) * (y - mb)).sum();
    let da = a.iter().map(|x| (x - ma).powi(2)).sum::<f64>().sqrt();
    let db = b.iter().map(|y| (y - mb).powi(2)).sum::<f64>().sqrt();
    if da < 1e-12 || db < 1e-12 { 0.0 } else { num / (da * db) }
}

// ── 速度計測 ──────────────────────────────────────────────────────────────

pub fn measure_speed(q: &[u64], docs: &[Vec<u64>], reps: usize) -> f64 {
    let t = Instant::now();
    let mut sink = 0.0f64;
    for _ in 0..reps { for d in docs { sink += jacc(q, d); } }
    black_box(sink);
    t.elapsed().as_nanos() as f64 / (reps as f64 * 1000.0)
}

// ── サンプルペア (LCG) ────────────────────────────────────────────────────

pub fn lcg_pairs(n: usize, k: usize) -> Vec<(usize, usize)> {
    let mut s = 42u64;
    (0..k).map(|_| {
        s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        let i = (s >> 33) as usize % n;
        s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        let j = (s >> 33) as usize % n;
        (i, j)
    }).collect()
}

// ── コーパス (バイト列) ───────────────────────────────────────────────────

/// ファイルをバイト列のまま行分割して返す (改行除去)
pub fn load_bytes(path: &str) -> (Vec<u8>, Vec<std::ops::Range<usize>>) {
    let raw = std::fs::read(path).unwrap_or_else(|_| panic!("{} not found", path));
    let mut ranges = Vec::new();
    let mut start = 0usize;
    for (i, &b) in raw.iter().enumerate() {
        if b == b'\n' {
            if i > start { ranges.push(start..i); }
            start = i + 1;
        }
    }
    if start < raw.len() { ranges.push(start..raw.len()); }
    (raw, ranges)
}

// ── 行列ユーティリティ (E43+ で共通) ──────────────────────────────────────

/// bloom Jaccard で n×n 類似度行列を構築
pub fn build_bloom_matrix(docs: &[Vec<u64>], n: usize) -> Vec<f32> {
    let mut m = vec![0.0f32; n * n];
    for i in 0..n {
        for j in 0..n { m[i * n + j] = jacc(&docs[i], &docs[j]) as f32; }
    }
    m
}

/// k ステップの hop をベクトルに適用
pub fn apply_hops(v0: &[f32], m: &[f32], n: usize, k: usize) -> Vec<f32> {
    use crate::matrix::hop;
    let mut v = v0.to_vec();
    for _ in 0..k { v = hop(&v, m, n); }
    v
}

/// one-hot ベクトル
pub fn one_hot(idx: usize, n: usize) -> Vec<f32> {
    let mut v = vec![0.0f32; n]; v[idx] = 1.0; v
}

/// 上位 k インデックスを返す (降順)
pub fn top_k_idx(v: &[f32], k: usize) -> Vec<usize> {
    let mut idx: Vec<usize> = (0..v.len()).collect();
    idx.sort_by(|&a, &b| v[b].partial_cmp(&v[a]).unwrap());
    idx.into_iter().take(k).collect()
}

/// f32 スライスの Pearson 相関
pub fn pearson_f32(a: &[f32], b: &[f32]) -> f64 {
    let n = a.len() as f64;
    let ma = a.iter().map(|&x| x as f64).sum::<f64>() / n;
    let mb = b.iter().map(|&x| x as f64).sum::<f64>() / n;
    let num: f64 = a.iter().zip(b).map(|(x,y)| ((*x as f64)-ma)*((*y as f64)-mb)).sum();
    let da = a.iter().map(|x| ((*x as f64)-ma).powi(2)).sum::<f64>().sqrt();
    let db = b.iter().map(|y| ((*y as f64)-mb).powi(2)).sum::<f64>().sqrt();
    if da<1e-12||db<1e-12 { 0.0 } else { num/(da*db) }
}

/// Precision@k (HashSet 版)
pub fn precision_at_k(gold: &[usize], pred: &[usize], k: usize) -> f64 {
    let g: std::collections::HashSet<usize> = gold.iter().take(k).copied().collect();
    let p: std::collections::HashSet<usize> = pred.iter().take(k).copied().collect();
    g.intersection(&p).count() as f64 / k as f64
}

// ── OOV 仮想トークン補完 ──────────────────────────────────────────────────

/// クエリgramセット中の OOV gram をサブgram分解して vocab 内の仮想トークンを補完する
/// 戦略: OOV gram の全連続部分列(長さ n-1 から 1)を試し、vocab にあるものを追加
/// (仮想トークン: 存在しないgramを vocab 内の最近傍文字列に橋渡し)
pub fn oov_virtual_shift(
    query_grams: &std::collections::BTreeSet<String>,
    vocab_terms: &[String],
) -> std::collections::BTreeSet<String> {
    let vocab_set: std::collections::HashSet<&str> =
        vocab_terms.iter().map(|s| s.as_str()).collect();
    let mut result = query_grams.clone();
    for g in query_grams {
        if vocab_set.contains(g.as_str()) { continue; }
        let ch: Vec<char> = g.chars().collect();
        // サブgram: 長さ n-1 → 1 の全連続部分列を vocab で探す
        let mut found = false;
        'outer: for sub_len in (1..ch.len()).rev() {
            for start in 0..=(ch.len() - sub_len) {
                let sub: String = ch[start..start+sub_len].iter().collect();
                if vocab_set.contains(sub.as_str()) {
                    result.insert(sub);
                    found = true;
                    if sub_len < ch.len() - 1 { break 'outer; } // 1段階小さいサブで発見
                }
            }
            if found { break; }
        }
    }
    result
}

/// OOV 率 (vocab に存在しない gram の割合)
pub fn oov_rate(
    query_grams: &std::collections::BTreeSet<String>,
    vocab_terms: &[String],
) -> f64 {
    if query_grams.is_empty() { return 1.0; }
    let vocab_set: std::collections::HashSet<&str> =
        vocab_terms.iter().map(|s| s.as_str()).collect();
    let oov = query_grams.iter().filter(|g| !vocab_set.contains(g.as_str())).count();
    oov as f64 / query_grams.len() as f64
}
