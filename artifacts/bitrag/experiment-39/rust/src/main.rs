/// 実験No.39: bit列でマルチgram — パーティション分割 vs 混在ハッシュ
///
/// E38: 2g+3g を同一 n-bit 空間に混在 → 型をまたいだ衝突が起きる
/// E39: bit列を gram 種ごとに分割 → 型内衝突のみ、型間衝突ゼロ
///
/// 例: total=4096bit、2g|3g 等分割
///   [0    .. 2047]  ← 2-gram 専用
///   [2048 .. 4095]  ← 3-gram 専用
///
/// 比較スキーム:
///   merged-2+3g   : E38と同じ (混在)
///   part-2g|3g    : 等分割 (2048|2048)
///   part-prop-2|3 : vocab比率で分割 (88:122 ≒ 42%:58%)
///   part-2g|3g|4g : 等分割 3種 (1365|1366|1365)
///   part-prop-2|3|4: vocab比率 (88:122:136 ≒ 25%:36%:39%)

use std::collections::BTreeSet;
use std::hint::black_box;
use std::time::Instant;
use bitrag_core::{load_corpus, ngrams};

const CORPUS:       &str   = "corpus_en.txt";
const TOTAL_BITS:   usize  = 4096;          // n=12 固定
const SAMPLE_PAIRS: usize  = 1_000;
const QUERY_REPS:   usize  = 100;
const QUERY_TEXT:   &str   = "In the beginning God created heaven earth wisdom";
const SWEEP_BITS:   &[usize] = &[64, 256, 1024, 4096, 16384, 65536];

fn main() {
    println!("=== 実験No.39: bit列でマルチgram (パーティション分割) ===\n");

    let t0 = Instant::now();
    let sentences = load_corpus(CORPUS);
    let n = sentences.len();
    println!("コーパス: {}文書  読込: {}ms\n", n, t0.elapsed().as_millis());

    // 各gram種のgset
    let gs2: Vec<BTreeSet<String>> = sentences.iter().map(|s| gset_n(s,2)).collect();
    let gs3: Vec<BTreeSet<String>> = sentences.iter().map(|s| gset_n(s,3)).collect();
    let gs4: Vec<BTreeSet<String>> = sentences.iter().map(|s| gset_n(s,4)).collect();

    let avg2 = gs2.iter().map(|g|g.len()).sum::<usize>() / n;
    let avg3 = gs3.iter().map(|g|g.len()).sum::<usize>() / n;
    let avg4 = gs4.iter().map(|g|g.len()).sum::<usize>() / n;
    println!("平均vocab: 2g={} 3g={} 4g={}", avg2, avg3, avg4);

    // vocab比率
    let tot234 = avg2 + avg3 + avg4;
    let tot23  = avg2 + avg3;
    let prop23  = [TOTAL_BITS * avg2 / tot23,  TOTAL_BITS - TOTAL_BITS * avg2 / tot23];
    let prop234 = [TOTAL_BITS * avg2 / tot234, TOTAL_BITS * avg3 / tot234,
                   TOTAL_BITS - TOTAL_BITS * avg2 / tot234 - TOTAL_BITS * avg3 / tot234];
    let eq23    = [TOTAL_BITS/2, TOTAL_BITS/2];
    let eq234   = [TOTAL_BITS/3, TOTAL_BITS/3, TOTAL_BITS - 2*(TOTAL_BITS/3)];
    println!("比率分割(2|3):   {}|{}", prop23[0], prop23[1]);
    println!("比率分割(2|3|4): {}|{}|{}", prop234[0], prop234[1], prop234[2]);
    println!("等分割  (2|3):   {}|{}", eq23[0], eq23[1]);
    println!("等分割  (2|3|4): {}|{}|{}\n", eq234[0], eq234[1], eq234[2]);

    // サンプルペア
    let pairs: Vec<(usize,usize)> = lcg_pairs(n, SAMPLE_PAIRS);

    // 基準 exact Jaccard (2+3+4g merged, exact vocab)
    let gs234: Vec<BTreeSet<String>> = (0..n).map(|i| {
        let mut g = gs2[i].clone(); g.extend(gs3[i].iter().cloned()); g.extend(gs4[i].iter().cloned()); g
    }).collect();
    use bitrag_core::Vocab;
    let vocab = Vocab::build(&gs234, n, 0);
    let exact_docs: Vec<Vec<u64>> = gs234.iter().map(|gs| vocab.to_docbits(gs).words.clone()).collect();
    let exact_j: Vec<f64> = pairs.iter().map(|&(i,j)| jacc(&exact_docs[i], &exact_docs[j])).collect();

    // ── Part 1: TOTAL_BITS=4096 固定、スキーム比較 ────────────────────────
    println!("── Part 1: {}bit 固定、スキーム比較 ────────────────────────────────", TOTAL_BITS);
    println!("  スキーム            衝突率(avg)  speed(µs)  MAE      r(Pearson)");
    println!("  ─────────────────────────────────────────────────────────────────");

    // merged-2+3g (E38と同じ)
    let merged23: Vec<Vec<u64>> = build_merged(&[&gs2, &gs3], TOTAL_BITS);
    let q_m23 = query_merged(&[gset_n(QUERY_TEXT,2), gset_n(QUERY_TEXT,3)], TOTAL_BITS);
    eval("merged-2+3g", &merged23, &q_m23, &pairs, &exact_j, TOTAL_BITS, QUERY_REPS);

    // merged-2+3+4g
    let merged234: Vec<Vec<u64>> = build_merged(&[&gs2, &gs3, &gs4], TOTAL_BITS);
    let q_m234 = query_merged(&[gset_n(QUERY_TEXT,2), gset_n(QUERY_TEXT,3), gset_n(QUERY_TEXT,4)], TOTAL_BITS);
    eval("merged-2+3+4g", &merged234, &q_m234, &pairs, &exact_j, TOTAL_BITS, QUERY_REPS);

    // part-eq-2g|3g
    let part_eq23: Vec<Vec<u64>> = build_part(&[&gs2, &gs3], &eq23);
    let q_peq23 = query_part(&[gset_n(QUERY_TEXT,2), gset_n(QUERY_TEXT,3)], &eq23);
    eval("part-eq 2g|3g", &part_eq23, &q_peq23, &pairs, &exact_j, TOTAL_BITS, QUERY_REPS);

    // part-prop-2g|3g
    let part_pp23: Vec<Vec<u64>> = build_part(&[&gs2, &gs3], &prop23);
    let q_pp23 = query_part(&[gset_n(QUERY_TEXT,2), gset_n(QUERY_TEXT,3)], &prop23);
    eval("part-prop 2g|3g", &part_pp23, &q_pp23, &pairs, &exact_j, TOTAL_BITS, QUERY_REPS);

    // part-eq-2g|3g|4g
    let part_eq234: Vec<Vec<u64>> = build_part(&[&gs2, &gs3, &gs4], &eq234);
    let q_peq234 = query_part(&[gset_n(QUERY_TEXT,2), gset_n(QUERY_TEXT,3), gset_n(QUERY_TEXT,4)], &eq234);
    eval("part-eq 2g|3g|4g", &part_eq234, &q_peq234, &pairs, &exact_j, TOTAL_BITS, QUERY_REPS);

    // part-prop-2g|3g|4g
    let part_pp234: Vec<Vec<u64>> = build_part(&[&gs2, &gs3, &gs4], &prop234);
    let q_pp234 = query_part(&[gset_n(QUERY_TEXT,2), gset_n(QUERY_TEXT,3), gset_n(QUERY_TEXT,4)], &prop234);
    eval("part-prop 2g|3g|4g", &part_pp234, &q_pp234, &pairs, &exact_j, TOTAL_BITS, QUERY_REPS);

    println!();

    // ── Part 2: best scheme で total_bits を sweep ─────────────────────────
    // 最良スキームを先に確認: prop-2|3 を使う(vocab比が最も理論的)
    println!("── Part 2: part-prop 2g|3g で bit数 sweep ──────────────────────────────");
    println!("  bits    nw  KB/doc  speed(µs)  MAE      r(Pearson)  col(2g) col(3g)");
    println!("  ──────────────────────────────────────────────────────────────────────");

    let q2 = gset_n(QUERY_TEXT, 2);
    let q3 = gset_n(QUERY_TEXT, 3);

    for &tb in SWEEP_BITS {
        let s0 = tb * avg2 / tot23;
        let s1 = tb - s0;
        let slots = [s0.max(1), s1.max(1)];
        let hd = build_part(&[&gs2, &gs3], &slots);
        let qv = query_part(&[q2.clone(), q3.clone()], &slots);
        let nw = (tb + 63) / 64;
        let spd = measure_speed(&qv, &hd, QUERY_REPS);
        let col0 = col_rate(&hd, 0, slots[0]);
        let col1 = col_rate(&hd, slots[0], slots[1]);
        let hj: Vec<f64> = pairs.iter().map(|&(i,j)| jacc(&hd[i], &hd[j])).collect();
        let mae = mae_vec(&hj, &exact_j);
        let r   = pearson(&hj, &exact_j);
        println!("  {:6}  {:4}  {:6.2}   {:8.2}  {:7.5}  {:10.4}  {:5.1}%  {:5.1}%",
            tb, nw, nw as f64*8.0/1024.0, spd, mae, r,
            col0*100.0, col1*100.0);
    }

    println!();
    println!("── Part 3: merged-2+3g で bit数 sweep (E38比較用) ──────────────────────");
    println!("  bits    nw  speed(µs)  MAE      r(Pearson)  衝突率");
    println!("  ──────────────────────────────────────────────────");
    for &tb in SWEEP_BITS {
        let hd = build_merged(&[&gs2, &gs3], tb);
        let qv = query_merged(&[q2.clone(), q3.clone()], tb);
        let nw = (tb + 63) / 64;
        let spd = measure_speed(&qv, &hd, QUERY_REPS);
        let col = avg_col(&hd, tb);
        let hj: Vec<f64> = pairs.iter().map(|&(i,j)| jacc(&hd[i], &hd[j])).collect();
        let mae = mae_vec(&hj, &exact_j);
        let r   = pearson(&hj, &exact_j);
        println!("  {:6}  {:4}  {:8.2}  {:7.5}  {:10.4}  {:.1}%",
            tb, nw, spd, mae, r, col*100.0);
    }
}

// ── ユーティリティ ─────────────────────────────────────────────────────────

fn gset_n(s: &str, n: usize) -> BTreeSet<String> { ngrams(s, n).into_iter().collect() }

fn fnv64(s: &str) -> u64 {
    let mut h = 0xcbf29ce484222325u64;
    for b in s.bytes() { h ^= b as u64; h = h.wrapping_mul(0x100000001b3); }
    h
}

/// 混在: 全gram種を同一 total_bits 空間にハッシュ
fn build_merged(gss: &[&Vec<BTreeSet<String>>], total: usize) -> Vec<Vec<u64>> {
    let nw = (total + 63) / 64;
    let n  = gss[0].len();
    (0..n).map(|i| {
        let mut b = vec![0u64; nw];
        for gs in gss { for g in &gs[i] { set_bit(&mut b, fnv64(g) as usize % total); } }
        b
    }).collect()
}
fn query_merged(gsets: &[BTreeSet<String>], total: usize) -> Vec<u64> {
    let nw = (total + 63) / 64;
    let mut b = vec![0u64; nw];
    for gs in gsets { for g in gs { set_bit(&mut b, fnv64(g) as usize % total); } }
    b
}

/// 分割: gram種ごとに専用スロット (slots[i] bit)、連続して配置
fn build_part(gss: &[&Vec<BTreeSet<String>>], slots: &[usize]) -> Vec<Vec<u64>> {
    let total = slots.iter().sum::<usize>();
    let nw = (total + 63) / 64;
    let offsets = prefix_sums(slots);
    let n = gss[0].len();
    (0..n).map(|i| {
        let mut b = vec![0u64; nw];
        for (ti, gs) in gss.iter().enumerate() {
            for g in &gs[i] { set_bit(&mut b, offsets[ti] + fnv64(g) as usize % slots[ti]); }
        }
        b
    }).collect()
}
fn query_part(gsets: &[BTreeSet<String>], slots: &[usize]) -> Vec<u64> {
    let total = slots.iter().sum::<usize>();
    let nw = (total + 63) / 64;
    let offsets = prefix_sums(slots);
    let mut b = vec![0u64; nw];
    for (ti, gs) in gsets.iter().enumerate() {
        for g in gs { set_bit(&mut b, offsets[ti] + fnv64(g) as usize % slots[ti]); }
    }
    b
}

fn prefix_sums(s: &[usize]) -> Vec<usize> {
    let mut acc = 0; s.iter().map(|&x| { let o=acc; acc+=x; o }).collect()
}
fn set_bit(b: &mut [u64], pos: usize) { b[pos/64] |= 1u64 << (pos%64); }

fn jacc(a: &[u64], b: &[u64]) -> f64 {
    let (mut i, mut u) = (0u32,0u32);
    for (x,y) in a.iter().zip(b) { i+=(x&y).count_ones(); u+=(x|y).count_ones(); }
    if u==0 {0.0} else {i as f64/u as f64}
}
fn measure_speed(q: &[u64], docs: &[Vec<u64>], reps: usize) -> f64 {
    let t = Instant::now();
    let mut sink = 0.0f64;
    for _ in 0..reps { for d in docs { sink += jacc(q, d); } }
    black_box(sink);
    t.elapsed().as_nanos() as f64 / (reps as f64 * 1000.0)
}
fn avg_col(docs: &[Vec<u64>], total: usize) -> f64 {
    docs.iter().map(|d| d.iter().map(|w|w.count_ones() as f64).sum::<f64>()).sum::<f64>()
        / (docs.len() as f64 * total as f64)
}
/// スロット [offset, offset+slot) の衝突率
fn col_rate(docs: &[Vec<u64>], offset: usize, slot: usize) -> f64 {
    let mut total_set = 0u64;
    for d in docs {
        for pos in offset..offset+slot {
            if d[pos/64] & (1u64 << (pos%64)) != 0 { total_set += 1; }
        }
    }
    total_set as f64 / (docs.len() as f64 * slot as f64)
}
fn mae_vec(a: &[f64], b: &[f64]) -> f64 {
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

fn eval(label: &str, docs: &[Vec<u64>], q: &[u64],
        pairs: &[(usize,usize)], exact_j: &[f64],
        total: usize, reps: usize) {
    let spd = measure_speed(q, docs, reps);
    let col = avg_col(docs, total);
    let hj: Vec<f64> = pairs.iter().map(|&(i,j)| jacc(&docs[i], &docs[j])).collect();
    let mae = mae_vec(&hj, exact_j);
    let r   = pearson(&hj, exact_j);
    println!("  {:20}  {:5.1}%   {:8.2}  {:7.5}  {:10.4}", label, col*100.0, spd, mae, r);
}
