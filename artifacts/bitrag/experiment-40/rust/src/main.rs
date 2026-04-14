/// 実験No.40: バイト列gram × ブルームフィルタ
///
/// 文字列ではなくバイト列で読み込み、
/// バイトn-gram (n=1,2,...,32) を bloom-filter ビット列に格納する
///
/// 比較スキーム:
///   merged-1..k  : n=1〜k を全て同一ビット空間にハッシュ
///   part-1..k    : n=1〜k を等分割パーティションにハッシュ (E39流)
///
/// 基準: 2^20 bit (=128KB/doc) 大きなmergedフィルタを near-exact と見なす
///
/// 測定: bit数 sweep × gram-size-range sweep × MAE・Pearson・衝突率・速度

use std::hint::black_box;
use std::time::Instant;

const CORPUS:       &str   = "corpus_en.txt";
const MAX_NGRAM:    usize  = 32;
const SAMPLE_PAIRS: usize  = 1_000;
const QUERY_REPS:   usize  = 100;
const QUERY_TEXT:   &str   = "In the beginning God created heaven and earth";
const REF_BITS:     usize  = 1 << 16;   // 近似exact基準 (64K bit = 8KB)
const SWEEP_BITS:   &[usize] = &[64, 256, 1024, 4096, 16384, 65536];

fn main() {
    println!("=== 実験No.40: バイト列gram × ブルームフィルタ ===\n");

    // ── 読み込み (バイト列のまま行分割) ───────────────────────────────────
    let t0 = Instant::now();
    let raw  = std::fs::read(CORPUS).expect("corpus not found");
    let docs: Vec<&[u8]> = raw.split(|&b| b == b'\n')
        .filter(|l| !l.is_empty())
        .collect();
    let n = docs.len();
    println!("コーパス: {}文書  読込: {}ms", n, t0.elapsed().as_millis());

    // 平均文書バイト長
    let avg_len = docs.iter().map(|d| d.len()).sum::<usize>() / n;
    println!("平均バイト長: {}B", avg_len);

    // バイトn-gram数 (理論値: max(0, len-n+1))
    for k in [1usize, 2, 4, 8, 16, 32] {
        let avg_grams = docs.iter().map(|d| d.len().saturating_sub(k-1)).sum::<usize>() / n;
        println!("  avg gram数 (n={:2}): {:6}", k, avg_grams);
    }
    println!();

    // LCG サンプルペア
    let pairs = lcg_pairs(n, SAMPLE_PAIRS);

    // ── 近似exact基準 (merged, n=1..MAX_NGRAM, REF_BITS) ─────────────────
    let t1 = Instant::now();
    let ref_docs: Vec<Vec<u64>> = docs.iter()
        .map(|d| merged_filter(d, 1, MAX_NGRAM, REF_BITS))
        .collect();
    let ref_q = merged_filter(QUERY_TEXT.as_bytes(), 1, MAX_NGRAM, REF_BITS);
    println!("基準フィルタ構築 (1..{}, {}bit): {}ms\n",
        MAX_NGRAM, REF_BITS, t1.elapsed().as_millis());
    let exact_j: Vec<f64> = pairs.iter()
        .map(|&(i,j)| jacc(&ref_docs[i], &ref_docs[j]))
        .collect();

    // ── Part 1: gram-size-range 別、4096bit 固定 ─────────────────────────
    println!("── Part 1: 4096bit 固定、gram-size-range 別 ──────────────────────────────");
    println!("  range         merged-r    part-r    merged-col  part-col  speed-m  speed-p");
    println!("  ─────────────────────────────────────────────────────────────────────────");

    for &kmax in &[1usize, 2, 4, 8, 16, 32] {
        let tb = 4096usize;
        // merged
        let mh: Vec<Vec<u64>> = docs.iter().map(|d| merged_filter(d, 1, kmax, tb)).collect();
        let mq = merged_filter(QUERY_TEXT.as_bytes(), 1, kmax, tb);
        let mr = pearson(&pairs.iter().map(|&(i,j)| jacc(&mh[i],&mh[j])).collect::<Vec<_>>(), &exact_j);
        let mc = avg_col(&mh, tb);
        let ms = measure_speed(&mq, &mh, QUERY_REPS);
        // partitioned
        let nslots = kmax;
        let slot_sz = (tb / nslots).max(1);
        let ph: Vec<Vec<u64>> = docs.iter().map(|d| part_filter(d, 1, kmax, slot_sz)).collect();
        let pq = part_filter(QUERY_TEXT.as_bytes(), 1, kmax, slot_sz);
        let actual_tb = slot_sz * nslots;
        let pr = pearson(&pairs.iter().map(|&(i,j)| jacc(&ph[i],&ph[j])).collect::<Vec<_>>(), &exact_j);
        let pc = avg_col(&ph, actual_tb);
        let ps = measure_speed(&pq, &ph, QUERY_REPS);
        println!("  1..{:2}  ({:5}bit)  {:8.4}  {:8.4}    {:5.1}%    {:5.1}%   {:6.1}µs {:6.1}µs",
            kmax, tb, mr, pr, mc*100.0, pc*100.0, ms, ps);
    }

    println!();

    // ── Part 2: bit数 sweep × gram-range (merged) ─────────────────────────
    println!("── Part 2: merged gram-range 別 × bit数 sweep ────────────────────────────");
    for &kmax in &[1usize, 4, 16, 32] {
        println!("  [merged 1..{}]", kmax);
        println!("    bits    nw  speed(µs)   MAE      r        衝突率");
        println!("    ──────────────────────────────────────────────────");
        for &tb in SWEEP_BITS {
            let hd: Vec<Vec<u64>> = docs.iter().map(|d| merged_filter(d, 1, kmax, tb)).collect();
            let qv = merged_filter(QUERY_TEXT.as_bytes(), 1, kmax, tb);
            let nw = (tb+63)/64;
            let spd = measure_speed(&qv, &hd, QUERY_REPS);
            let col = avg_col(&hd, tb);
            let hj: Vec<f64> = pairs.iter().map(|&(i,j)| jacc(&hd[i],&hd[j])).collect();
            println!("    {:6}  {:4}   {:7.2}   {:7.5}  {:7.4}  {:5.1}%",
                tb, nw, spd, mae_v(&hj,&exact_j), pearson(&hj,&exact_j), col*100.0);
        }
        println!();
    }

    // ── Part 3: partitioned gram-range 別 × bit数 sweep ──────────────────
    println!("── Part 3: partitioned 1..32 × bit数 sweep ──────────────────────────────");
    println!("  bits    nw  speed(µs)   MAE      r        avg衝突率");
    println!("  ──────────────────────────────────────────────────────");
    for &tb in SWEEP_BITS {
        let slot_sz = (tb / MAX_NGRAM).max(1);
        let actual_tb = slot_sz * MAX_NGRAM;
        let nw = (actual_tb+63)/64;
        let hd: Vec<Vec<u64>> = docs.iter().map(|d| part_filter(d, 1, MAX_NGRAM, slot_sz)).collect();
        let qv = part_filter(QUERY_TEXT.as_bytes(), 1, MAX_NGRAM, slot_sz);
        let spd = measure_speed(&qv, &hd, QUERY_REPS);
        let col = avg_col(&hd, actual_tb);
        let hj: Vec<f64> = pairs.iter().map(|&(i,j)| jacc(&hd[i],&hd[j])).collect();
        println!("  {:6}  {:4}   {:7.2}   {:7.5}  {:7.4}  {:5.1}%",
            tb, nw, spd, mae_v(&hj,&exact_j), pearson(&hj,&exact_j), col*100.0);
    }

    println!();

    // ── Part 4: n=1単独 → popcount上限の確認 ─────────────────────────────
    println!("── Part 4: n=1 単独 (バイト値は256種固定) ──────────────────────────────");
    {
        let hd: Vec<Vec<u64>> = docs.iter().map(|d| {
            let mut b = vec![0u64; 4]; // 256bit
            for &byte in *d { b[byte as usize/64] |= 1u64 << (byte as usize%64); }
            b
        }).collect();
        let mut qb = vec![0u64; 4];
        for &byte in QUERY_TEXT.as_bytes() { qb[byte as usize/64] |= 1u64 << (byte as usize%64); }
        let col = avg_col(&hd, 256);
        let hj: Vec<f64> = pairs.iter().map(|&(i,j)| jacc(&hd[i],&hd[j])).collect();
        let spd = measure_speed(&qb, &hd, QUERY_REPS);
        println!("  256bit exact (n=1)  衝突率:{:.1}%  r:{:.4}  MAE:{:.5}  speed:{:.1}µs",
            col*100.0, pearson(&hj,&exact_j), mae_v(&hj,&exact_j), spd);
    }

    println!();

    // ── Part 5: クエリ上位5件確認 (merged 1..32, 4096bit) ─────────────────
    println!("── Part 5: 上位5節 (merged 1..32, 4096bit) ──────────────────────────────");
    {
        let hd: Vec<Vec<u64>> = docs.iter().map(|d| merged_filter(d, 1, 32, 4096)).collect();
        let qv = merged_filter(QUERY_TEXT.as_bytes(), 1, 32, 4096);
        let mut scored: Vec<(f64,usize)> = hd.iter().enumerate()
            .map(|(i,d)|(jacc(&qv,d),i)).filter(|(s,_)|*s>0.0).collect();
        scored.sort_by(|a,b| b.0.partial_cmp(&a.0).unwrap());
        println!("  Q: 「{}」", QUERY_TEXT);
        for &(s,i) in scored.iter().take(5) {
            let t = std::str::from_utf8(&docs[i][..docs[i].len().min(65)]).unwrap_or("?");
            println!("    [{:5}] {:.4}  {}", i, s, t);
        }
    }
}

// ── bloom filter 構築 ──────────────────────────────────────────────────────

/// 混在: n=n_min..=n_max の全バイトgram を total_bits 空間にハッシュ
fn merged_filter(data: &[u8], n_min: usize, n_max: usize, total: usize) -> Vec<u64> {
    let nw = (total+63)/64;
    let mut b = vec![0u64; nw];
    for n in n_min..=n_max {
        if data.len() < n { break; }
        for i in 0..=data.len()-n {
            set_bit(&mut b, fnv64_bytes(&data[i..i+n]) as usize % total);
        }
    }
    b
}

/// 分割: n=n_min..=n_max それぞれに slot_bits ビットを割り当て、連続配置
fn part_filter(data: &[u8], n_min: usize, n_max: usize, slot_bits: usize) -> Vec<u64> {
    let n_types = n_max - n_min + 1;
    let total = slot_bits * n_types;
    let nw = (total+63)/64;
    let mut b = vec![0u64; nw];
    for (ti, n) in (n_min..=n_max).enumerate() {
        if data.len() < n { break; }
        let offset = ti * slot_bits;
        for i in 0..=data.len()-n {
            let pos = offset + fnv64_bytes(&data[i..i+n]) as usize % slot_bits;
            set_bit(&mut b, pos);
        }
    }
    b
}

// ── ユーティリティ ─────────────────────────────────────────────────────────

fn fnv64_bytes(data: &[u8]) -> u64 {
    let mut h = 0xcbf29ce484222325u64;
    for &b in data { h ^= b as u64; h = h.wrapping_mul(0x100000001b3); }
    h
}
fn set_bit(b: &mut [u64], pos: usize) { b[pos/64] |= 1u64 << (pos%64); }
fn jacc(a: &[u64], b: &[u64]) -> f64 {
    let (mut i, mut u) = (0u32, 0u32);
    for (x,y) in a.iter().zip(b) { i+=(x&y).count_ones(); u+=(x|y).count_ones(); }
    if u==0 {0.0} else {i as f64/u as f64}
}
fn avg_col(docs: &[Vec<u64>], bits: usize) -> f64 {
    docs.iter().map(|d| d.iter().map(|w|w.count_ones() as f64).sum::<f64>()).sum::<f64>()
        / (docs.len() as f64 * bits as f64)
}
fn measure_speed(q: &[u64], docs: &[Vec<u64>], reps: usize) -> f64 {
    let t = Instant::now();
    let mut sink = 0.0f64;
    for _ in 0..reps { for d in docs { sink += jacc(q,d); } }
    black_box(sink);
    t.elapsed().as_nanos() as f64 / (reps as f64 * 1000.0)
}
fn mae_v(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(x,y)|(x-y).abs()).sum::<f64>() / a.len() as f64
}
fn pearson(a: &[f64], b: &[f64]) -> f64 {
    let n=a.len() as f64;
    let ma=a.iter().sum::<f64>()/n; let mb=b.iter().sum::<f64>()/n;
    let num:f64=a.iter().zip(b).map(|(x,y)|(x-ma)*(y-mb)).sum();
    let da=a.iter().map(|x|(x-ma).powi(2)).sum::<f64>().sqrt();
    let db=b.iter().map(|y|(y-mb).powi(2)).sum::<f64>().sqrt();
    if da<1e-12||db<1e-12{0.0} else {num/(da*db)}
}
fn lcg_pairs(n: usize, k: usize) -> Vec<(usize,usize)> {
    let mut s=42u64;
    (0..k).map(|_|{
        s=s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        let i=(s>>33) as usize%n;
        s=s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        let j=(s>>33) as usize%n;
        (i,j)
    }).collect()
}
