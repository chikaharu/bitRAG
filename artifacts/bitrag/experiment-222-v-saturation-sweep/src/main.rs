// E222: V-saturation sweep
//
// 目的: E221 で観測された「コーパス拡大 → V=65536 飽和 (98.6%) → decode 品質劣化」
//       の根本原因が V (4-gram bit 空間) のサイズにあることを直接測る。
//
// やること: 同じコーパス・同じ N-gram=4・同じハッシュ関数 (E185 と同じ FNV-1a XOR-fold)
//          で V を 2^14 ... 2^22 まで掃き、bit ごとの 4-gram 衝突分布を出す。
//
//          単一文書 (NDOC=1, コーパス全体) について:
//            bits_set       = bit が 1 つ以上 4-gram で hit された数
//            saturation     = bits_set / V (per-million 整数表記)
//            bits_collide   = bit が 2 つ以上の異なる 4-gram で hit された数 (曖昧化発生 bit)
//            avg_collisions = 平均 (bit に紐付く unique 4-gram 数 | bit が 1 つ以上)
//            unique_4gram   = 入力中の unique 4-gram 数 (V とは無関係の上限)
//
//          さらに 8 セグメント (E185 NDOC=8 と同じ分割) で micro 計測:
//            per-doc bits_set 平均、popcount 比率
//
// 公理 A0: 整数のみ (浮動小数禁止)。

use std::env;
use std::fs;
use std::path::PathBuf;

const N_GRAM: usize = 4;
const NDOC: usize = 8;

#[inline]
fn fnv1a_64(s: &[char]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for &c in s {
        h ^= c as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

// E185 と同じ XOR-fold だが、V=2^bits に対応してマスクを変える。
// E185 互換性: bits=16 のとき結果は完全に同じ。
#[inline]
fn nhm(s: &[char], bits: u32) -> u32 {
    let h = fnv1a_64(s);
    let mut folded = h;
    if bits <= 32 { folded ^= h >> 32; }
    if bits <= 16 { folded ^= h >> 16; }
    let mask: u64 = if bits >= 64 { u64::MAX } else { (1u64 << bits) - 1 };
    (folded & mask) as u32
}

fn load_corpus(dir: &str, max_bytes: usize) -> String {
    fn walk(d: &PathBuf, out: &mut Vec<PathBuf>) {
        if let Ok(it) = fs::read_dir(d) {
            for e in it.flatten() {
                let p = e.path();
                if p.is_dir() { walk(&p, out); }
                else if p.extension().map(|e| e == "rs").unwrap_or(false) { out.push(p); }
            }
        }
    }
    let mut entries: Vec<PathBuf> = Vec::new();
    walk(&PathBuf::from(dir), &mut entries);
    entries.sort();
    let mut s = String::new();
    for p in entries {
        if max_bytes > 0 && s.len() >= max_bytes { break; }
        if let Ok(t) = fs::read_to_string(&p) { s.push_str(&t); s.push('\n'); }
    }
    s
}

fn measure_v(chars: &[char], bits: u32) -> (u64, u64, u64, u64) {
    // returns (n_4grams, bits_set, bits_collide, sum_collisions)
    let v: usize = 1usize << bits;
    let mut by_bit: Vec<u32> = vec![0u32; v];
    let mut total: u64 = 0;
    if chars.len() >= N_GRAM {
        for i in 0..=chars.len() - N_GRAM {
            let h = nhm(&chars[i..i + N_GRAM], bits) as usize;
            by_bit[h] += 1;
            total += 1;
        }
    }
    let mut bits_set: u64 = 0;
    let mut bits_collide: u64 = 0;
    let mut sum_coll: u64 = 0;
    for &c in &by_bit {
        if c > 0 {
            bits_set += 1;
            sum_coll += c as u64;
            if c > 1 { bits_collide += 1; }
        }
    }
    (total, bits_set, bits_collide, sum_coll)
}

// 同じだが per-doc segments (NDOC=8) を返す
fn measure_v_segmented(chars: &[char], bits: u32) -> (Vec<u64>, Vec<u64>) {
    let v: usize = 1usize << bits;
    let n = chars.len();
    let seg_w = n / NDOC;
    let mut bits_set_per: Vec<u64> = Vec::with_capacity(NDOC);
    let mut popcount_per: Vec<u64> = Vec::with_capacity(NDOC);
    for i in 0..NDOC {
        let s = i * seg_w;
        let e = if i == NDOC - 1 { n } else { (i + 1) * seg_w };
        let seg = &chars[s..e];
        let mut by_bit: Vec<u8> = vec![0u8; v]; // u8 で十分 (0/1 マスク + 上限カウント)
        let mut total: u64 = 0;
        if seg.len() >= N_GRAM {
            for j in 0..=seg.len() - N_GRAM {
                let h = nhm(&seg[j..j + N_GRAM], bits) as usize;
                if by_bit[h] < 255 { by_bit[h] = by_bit[h].saturating_add(1); }
                total += 1;
            }
        }
        let bs: u64 = by_bit.iter().filter(|&&c| c > 0).count() as u64;
        bits_set_per.push(bs);
        popcount_per.push(total);
    }
    (bits_set_per, popcount_per)
}

fn main() {
    let dir = env::var("BITRAG_CORPUS_DIR").unwrap_or_else(|_|
        "/home/runner/workspace/artifacts/bitrag/corpus-rust-10k/dataset".into());
    let max_bytes: usize = env::var("BITRAG_CORPUS_MAX_BYTES")
        .ok().and_then(|s| s.parse().ok()).unwrap_or(20_000_000);

    eprintln!("[load] dir={} max_bytes={}", dir, max_bytes);
    let text = load_corpus(&dir, max_bytes);
    let chars: Vec<char> = text.chars().collect();
    eprintln!("[load] chars={} text_bytes={} ({} MB int)",
        chars.len(), text.len(), text.len() / 1_048_576);

    // 簡易: NDOC=1 (全コーパス) で V スイープ
    println!("\n========== full corpus (NDOC=1) ==========");
    println!("  bits | V         | n_4gram     | bits_set     | sat_ppm  | bits_collide | coll_ppm | avg_coll_x100");
    println!("  -----+-----------+-------------+--------------+----------+--------------+----------+--------------");
    let bits_list: Vec<u32> = (14..=22).collect();
    let mut last_unique: u64 = 0;
    for &bits in &bits_list {
        let v: u64 = 1u64 << bits;
        let (total, bits_set, bits_collide, sum_coll) = measure_v(&chars, bits);
        // saturation = bits_set / V (× 1_000_000 = ppm, A0 整数のみ)
        let sat_ppm: u64 = (bits_set * 1_000_000) / v;
        let coll_ppm: u64 = (bits_collide * 1_000_000) / v;
        // avg_collisions = sum_coll / bits_set (× 100, 整数小数点 2 桁相当)
        let avg_coll_x100: u64 = if bits_set > 0 { (sum_coll * 100) / bits_set } else { 0 };
        last_unique = bits_set; // 最大 V では bits_set ≈ unique_4gram
        println!("  2^{:<3}| {:>9} | {:>11} | {:>12} | {:>8} | {:>12} | {:>8} | {:>13}",
            bits, v, total, bits_set, sat_ppm, bits_collide, coll_ppm, avg_coll_x100);
    }
    println!("  (last bits_set ≈ corpus 内 unique 4-gram 数下限 = {})", last_unique);

    // セグメント (NDOC=8) 平均
    println!("\n========== per-segment (NDOC={}) avg bits_set ==========", NDOC);
    println!("  bits | V         | popcount_avg | bits_set_avg | seg_sat_ppm");
    println!("  -----+-----------+--------------+--------------+------------");
    for &bits in &bits_list {
        let v: u64 = 1u64 << bits;
        let (bs_per, pc_per) = measure_v_segmented(&chars, bits);
        let bs_avg: u64 = bs_per.iter().sum::<u64>() / NDOC as u64;
        let pc_avg: u64 = pc_per.iter().sum::<u64>() / NDOC as u64;
        let sat_ppm: u64 = (bs_avg * 1_000_000) / v;
        println!("  2^{:<3}| {:>9} | {:>12} | {:>12} | {:>11}",
            bits, v, pc_avg, bs_avg, sat_ppm);
    }
    println!("\nA0 公理: 全集計は整数のみ。ppm = parts-per-million (× 10^6).");
}
