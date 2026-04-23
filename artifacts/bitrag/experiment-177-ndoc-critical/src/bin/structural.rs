// E177 追加実験: rust コーパスで非特異 NDOC が極端に少ない理由を構造解析
//
// 目的:
//   1) 4-gram 出現分布の上位 (top-1% カバー率) を rust / law / mixture で比較
//   2) NDOC ∈ {8..32} 全点で rank(AAᵀ mod 2) と
//      "複数 doc で同時 ON な bit (= 4-gram ハッシュ) の数" を測り、
//      特異性 (= rank<NDOC) との相関を 1 つ提示
//
// NDOC は ranTime 引数 (sed 不要) ─ ループ内で seg を再切り出しする。
// 公理 A0 準拠: f32/f64 不使用 (整数 + q16 固定小数で計算)。

use std::collections::HashMap;
use std::fs;

const N_GRAM: usize = 4;
const WORDS: usize = 1024;
const V: usize = WORDS * 64;
const NDOC_MIN: usize = 8;
const NDOC_MAX: usize = 32;

type Bitmap = [u64; WORDS];

#[inline]
fn nhm_u16(s: &[char]) -> u16 {
    let mut h: u64 = 0xcbf29ce484222325;
    for &c in s {
        h ^= c as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    ((h ^ (h >> 32) ^ (h >> 16)) & 0xffff) as u16
}
#[inline] fn set_bit(b: &mut Bitmap, h: u16) { b[(h >> 6) as usize] |= 1u64 << (h & 63); }
#[inline] fn and_pop(a: &Bitmap, b: &Bitmap) -> u32 {
    let mut s = 0u32;
    for w in 0..WORDS { s += (a[w] & b[w]).count_ones(); }
    s
}

fn build_bitmap(chars: &[char]) -> Bitmap {
    let mut b = [0u64; WORDS];
    if chars.len() < N_GRAM { return b; }
    for i in 0..=chars.len() - N_GRAM {
        set_bit(&mut b, nhm_u16(&chars[i..i + N_GRAM]));
    }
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

fn build_docs(chars: &[char], ndoc: usize) -> Vec<Bitmap> {
    let n = chars.len();
    let seg_w = n / ndoc;
    (0..ndoc).map(|i| {
        let s = i * seg_w;
        let elen = if i == ndoc - 1 { n - i * seg_w } else { seg_w };
        build_bitmap_wrap(chars, s, s + elen)
    }).collect()
}

// F2 ガウス消去 (NDOC <= 64 想定)
fn rank_f2(rows_in: &[u128], ndoc: usize) -> usize {
    let n = rows_in.len();
    let mut rows: Vec<u128> = rows_in.to_vec();
    let mut rank = 0usize;
    let mut col = 0usize;
    while rank < n && col < ndoc {
        let mut piv = None;
        for r in rank..n {
            if (rows[r] >> col) & 1 == 1 { piv = Some(r); break; }
        }
        if let Some(p) = piv {
            rows.swap(rank, p);
            for r in 0..n {
                if r != rank && (rows[r] >> col) & 1 == 1 {
                    rows[r] ^= rows[rank];
                }
            }
            rank += 1;
        }
        col += 1;
    }
    rank
}

fn build_aat_f2(docs: &[Bitmap]) -> Vec<u128> {
    let ndoc = docs.len();
    let mut m = vec![0u128; ndoc];
    for i in 0..ndoc {
        let mut row = 0u128;
        for j in 0..ndoc {
            if and_pop(&docs[i], &docs[j]) & 1 == 1 {
                row |= 1u128 << j;
            }
        }
        m[i] = row;
    }
    m
}

// ── コーパス (E177 main.rs と同じ) ─────────────────────────────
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

// ── 4-gram 出現分布: 全 4-gram (ハッシュ無し) を u128 キーで集計 ──
struct GramStat {
    total_grams: u64,
    distinct: u64,
    top1pct_cover_q16: u64, // (top 1% の distinct 4-gram が全 token を占める割合) × 65536
    top10_cover_q16: u64,   // top-10 4-gram の総 token 占有率 × 65536
}

fn gram_stat(chars: &[char]) -> GramStat {
    let mut counts: HashMap<u128, u64> = HashMap::new();
    if chars.len() < N_GRAM {
        return GramStat { total_grams: 0, distinct: 0, top1pct_cover_q16: 0, top10_cover_q16: 0 };
    }
    for i in 0..=chars.len() - N_GRAM {
        let key = (chars[i] as u128)
            | ((chars[i + 1] as u128) << 32)
            | ((chars[i + 2] as u128) << 64)
            | ((chars[i + 3] as u128) << 96);
        *counts.entry(key).or_insert(0) += 1;
    }
    let total: u64 = counts.values().sum();
    let mut freqs: Vec<u64> = counts.values().copied().collect();
    freqs.sort_unstable_by(|a, b| b.cmp(a));
    let distinct = freqs.len() as u64;
    let top1pct_n = ((distinct + 99) / 100).max(1) as usize;
    let top1pct_sum: u64 = freqs.iter().take(top1pct_n).sum();
    let top10_sum: u64 = freqs.iter().take(10).sum();
    let top1pct_cover_q16 = ((top1pct_sum as u128) << 16) / (total.max(1) as u128);
    let top10_cover_q16 = ((top10_sum as u128) << 16) / (total.max(1) as u128);
    GramStat {
        total_grams: total,
        distinct,
        top1pct_cover_q16: top1pct_cover_q16 as u64,
        top10_cover_q16: top10_cover_q16 as u64,
    }
}

#[inline]
fn q16_pct_milli(q16: u64) -> u64 {
    // q16 ∈ [0, 65536] → permille (0..=1000)。 percent×10。
    (q16 * 1000) / 65536
}

// ── 「複数 doc で同時 ON な 4-gram (=bit) の数」 ─────────────
// 各 bit b (∈ V) で「何個の doc で ON か」をカウントし、≥2 doc で ON な bit の数を返す。
// 同時に「OR 全体に占める multi_bit の割合 q16」も返す。
fn multi_doc_bits(docs: &[Bitmap]) -> (u32, u32, u64) {
    // counts[b] = number of docs that have bit b set
    let v = V;
    let mut counts = vec![0u8; v];
    let mut or_pop: u32 = 0;
    for d in docs {
        for w in 0..WORDS {
            let mut x = d[w];
            while x != 0 {
                let tz = x.trailing_zeros() as usize;
                let bit = w * 64 + tz;
                if counts[bit] == 0 { or_pop += 1; }
                if counts[bit] < 255 { counts[bit] += 1; }
                x &= x - 1;
            }
        }
    }
    let mut multi: u32 = 0;
    let mut single: u32 = 0;
    for b in 0..v {
        match counts[b] {
            0 => {}
            1 => single += 1,
            _ => multi += 1,
        }
    }
    let multi_ratio_q16 = if or_pop > 0 {
        (((multi as u128) << 16) / or_pop as u128) as u64
    } else { 0 };
    (multi, single, multi_ratio_q16)
}

fn pearson_r_q16(xs: &[i64], ys: &[i64]) -> i64 {
    // 整数 Pearson 相関 × 65536。範囲 [-65536, 65536]。
    let n = xs.len() as i64;
    if n < 2 { return 0; }
    let sx: i64 = xs.iter().sum();
    let sy: i64 = ys.iter().sum();
    let mx = sx as i128 * 1; // sum, used as numerator
    let my = sy as i128 * 1;
    // num = n*Σxy - Σx*Σy
    let mut sxy: i128 = 0;
    let mut sxx: i128 = 0;
    let mut syy: i128 = 0;
    for i in 0..xs.len() {
        sxy += xs[i] as i128 * ys[i] as i128;
        sxx += xs[i] as i128 * xs[i] as i128;
        syy += ys[i] as i128 * ys[i] as i128;
    }
    let num = (n as i128) * sxy - mx * my;
    let dxx = (n as i128) * sxx - mx * mx;
    let dyy = (n as i128) * syy - my * my;
    if dxx <= 0 || dyy <= 0 { return 0; }
    // r = num / sqrt(dxx * dyy)
    // 整数 sqrt
    fn isqrt(n: u128) -> u128 {
        if n < 2 { return n; }
        let mut x = n;
        let mut y = (x + 1) / 2;
        while y < x { x = y; y = (x + n / x) / 2; }
        x
    }
    let denom = isqrt((dxx as u128) * (dyy as u128)) as i128;
    if denom == 0 { return 0; }
    ((num << 16) / denom) as i64
}

fn main() {
    println!("=== E177-STRUCT-START ===");

    // ── (1) 4-gram 出現分布の上位カバー率 ──
    let corpora = [("law", load_law()), ("rust", load_rust()), ("mixture", load_mixture())];
    let mut chars_map: Vec<(String, Vec<char>)> = Vec::new();
    for (name, text) in corpora.iter() {
        let chars: Vec<char> = text.chars().collect();
        chars_map.push((name.to_string(), chars));
    }

    println!("\n--- 4-gram 出現分布 (raw, no hash) ---");
    println!("{:<10} {:>10} {:>10} {:>14} {:>14}",
        "corpus", "tokens", "distinct", "top1%_cov%o", "top10_cov%o");
    for (name, chars) in chars_map.iter() {
        let g = gram_stat(chars);
        println!("{:<10} {:>10} {:>10} {:>14} {:>14}",
            name, g.total_grams, g.distinct,
            q16_pct_milli(g.top1pct_cover_q16),
            q16_pct_milli(g.top10_cover_q16));
    }
    println!("(*_cov%o は permille = ‰ : 1000 = 100%, 100 = 10%)");

    // ── (2) NDOC ∈ {8..32} 全点で rank と multi_doc_bits を測る ──
    println!("\n--- NDOC ∈ [{}..{}] 全点 sweep ---", NDOC_MIN, NDOC_MAX);
    println!("{:<10} {:>4} {:>5} {:>10} {:>10} {:>10} {:>14}",
        "corpus", "NDOC", "rank", "or_pop", "multi", "single", "multi_ratio%o");

    // 相関用バッファ: (rank_deficit, multi_ratio_q16) per corpus
    let mut rows_per_corpus: HashMap<String, Vec<(usize, usize, i64, i64)>> = HashMap::new();
    // value: (NDOC, rank, deficit, multi_ratio_q16)

    for (name, chars) in chars_map.iter() {
        let mut rows = Vec::new();
        for ndoc in NDOC_MIN..=NDOC_MAX {
            let docs = build_docs(chars, ndoc);
            let aat = build_aat_f2(&docs);
            let r = rank_f2(&aat, ndoc);
            let (multi, single, ratio_q16) = multi_doc_bits(&docs);
            let or_pop = multi + single;
            let deficit = (ndoc - r) as i64;
            println!("{:<10} {:>4} {:>5} {:>10} {:>10} {:>10} {:>14}  [hash16-bit space]",
                name, ndoc, r, or_pop, multi, single, q16_pct_milli(ratio_q16));
            rows.push((ndoc, r, deficit, ratio_q16 as i64));
        }
        rows_per_corpus.insert(name.to_string(), rows);
    }

    // ── (3) 相関: rank_deficit vs multi_doc_ratio (per corpus & pooled) ──
    println!("\n--- Pearson 相関 r (×10000): rank_deficit vs multi_doc_ratio_q16 ---");
    let mut all_x = Vec::new();
    let mut all_y = Vec::new();
    for (name, _) in chars_map.iter() {
        let rows = &rows_per_corpus[name];
        let xs: Vec<i64> = rows.iter().map(|t| t.2).collect();
        let ys: Vec<i64> = rows.iter().map(|t| t.3).collect();
        let r_q16 = pearson_r_q16(&xs, &ys);
        // r×10000 = r_q16 * 10000 / 65536
        let r_e4 = (r_q16 * 10000) / 65536;
        let sign = if r_e4 < 0 { '-' } else { '+' };
        let mag = r_e4.unsigned_abs();
        println!("  {:<10}  r = {}{}.{:04} (n={})  [×10000 整数]",
            name, sign, mag / 10000, mag % 10000, xs.len());
        all_x.extend(xs);
        all_y.extend(ys);
    }
    let r_q16 = pearson_r_q16(&all_x, &all_y);
    let r_e4 = (r_q16 * 10000) / 65536;
    let sign = if r_e4 < 0 { '-' } else { '+' };
    let mag = r_e4.unsigned_abs();
    println!("  {:<10}  r = {}{}.{:04} (n={})  [×10000 整数]",
        "POOLED", sign, mag / 10000, mag % 10000, all_x.len());

    // ── 補助: 「multi 比が高いほど rank が落ちやすい」を直接的に確認 ──
    // 非特異 / 特異の 2 群で multi_ratio_q16 平均を比較
    println!("\n--- 非特異 vs 特異 群別 multi_doc_ratio 平均 (permille) ---");
    for (name, _) in chars_map.iter() {
        let rows = &rows_per_corpus[name];
        let mut nons_sum = 0i64; let mut nons_n = 0i64;
        let mut sing_sum = 0i64; let mut sing_n = 0i64;
        for &(ndoc, r, _def, mq) in rows {
            if r == ndoc { nons_sum += mq; nons_n += 1; }
            else         { sing_sum += mq; sing_n += 1; }
        }
        let nons_mean = if nons_n > 0 { q16_pct_milli((nons_sum / nons_n) as u64) as i64 } else { -1 };
        let sing_mean = if sing_n > 0 { q16_pct_milli((sing_sum / sing_n) as u64) as i64 } else { -1 };
        println!("  {:<10}  非特異 n={} mean={}‰  /  特異 n={} mean={}‰",
            name, nons_n, nons_mean, sing_n, sing_mean);
    }

    println!("\n=== E177-STRUCT-END ===");
}
