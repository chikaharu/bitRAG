/// E115-REPAIR-MATRIX: 完全展開行列 M_keep, M_del で repair 二値分類
///
/// E115-REPAIR-BINARY (column-sum 集約) では情報が線形圧縮されていた。
/// ここでは M_keep ∈ {0,1}^(n_keep × NBITS) と M_del ∈ {0,1}^(n_del × NBITS) を
/// 行ごと保持し、4 つの per-row 集約関数で比較。
///
/// 各 test gram x ∈ {0,1}^NBITS について:
///   sim_keep[i] = popcount(x AND M_keep[i])   for i in 0..n_keep
///   sim_del[j]  = popcount(x AND M_del[j])    for j in 0..n_del
///
/// 集約方式 (4 variants):
///   A. SUM       : Σ sim_keep[i] / n_keep  vs  Σ sim_del[j] / n_del
///                  (= column-sum baseline と等価、検証用)
///   B. MAX       : max sim_keep[i]         vs  max sim_del[j]
///                  (NN: 最も似た 1 行で判定)
///   C. TOPK_MEAN : mean of top-K sim_keep  vs  same on del   (K=5)
///   D. COUNT_GE  : count of rows with sim ≥ τ  (τ = floor(popcount(x)/2))
///                  → "似た行" の数で判定
///
/// 比較は整数ぴったりの分母-分子クロス乗で実施 (除算なし)

use std::collections::BTreeSet;
use std::fs;

const NW: usize = 4;
const NBITS: usize = NW * 64;
const OUT_DIR: &str = "artifacts/bitrag/experiment-115/results";

const PAIRS: &[&str] = &[
    "type-ascription", "typeid-consistency", "type-check-defaults",
    "type-unsatisfiable", "verbose",
];
const BUGGY_DIR: &str = "artifacts/bitrag/experiment-38/rust_ui_dataset";
const GOLD_DIR:  &str = "artifacts/bitrag/experiment-59/gold";

fn fnv64(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for &b in bytes { h ^= b as u64; h = h.wrapping_mul(0x100000001b3); }
    h
}
fn gram_set(text: &str) -> BTreeSet<String> {
    let ch: Vec<char> = text.chars().collect();
    let mut g = BTreeSet::new();
    for n in [2usize, 3, 4] {
        if ch.len() >= n {
            for i in 0..=ch.len() - n { g.insert(ch[i..i + n].iter().collect::<String>()); }
        }
    }
    g
}
fn gram_bitset(gram: &str) -> [u64; NW] {
    let mut bs = [0u64; NW];
    let chars: Vec<char> = gram.chars().collect();
    if chars.len() < 2 {
        let bit = (fnv64(gram.as_bytes()) as usize) % NBITS;
        bs[bit/64] |= 1u64 << (bit%64);
        return bs;
    }
    for i in 0..chars.len()-1 {
        let s: String = chars[i..i+2].iter().collect();
        let bit = (fnv64(s.as_bytes()) as usize) % NBITS;
        bs[bit/64] |= 1u64 << (bit%64);
    }
    bs
}
#[inline]
fn and_pop(a: &[u64; NW], b: &[u64; NW]) -> u32 {
    let mut s = 0u32;
    for i in 0..NW { s += (a[i] & b[i]).count_ones(); }
    s
}
#[inline]
fn pop(a: &[u64; NW]) -> u32 {
    let mut s = 0u32; for i in 0..NW { s += a[i].count_ones(); } s
}

#[derive(Default, Clone)]
struct Counts { tp: u32, fp: u32, tn: u32, fn_: u32 }
impl Counts {
    fn add(&mut self, truth: bool, pred: bool) {
        match (truth, pred) {
            (true,true) => self.tp += 1, (false,true) => self.fp += 1,
            (false,false) => self.tn += 1, (true,false) => self.fn_ += 1,
        }
    }
    fn metrics(&self) -> (f64, f64, f64, f64) {
        let p = if self.tp + self.fp > 0 { self.tp as f64 / (self.tp + self.fp) as f64 } else { 0.0 };
        let r = if self.tp + self.fn_ > 0 { self.tp as f64 / (self.tp + self.fn_) as f64 } else { 0.0 };
        let f1 = if p + r > 0.0 { 2.0 * p * r / (p + r) } else { 0.0 };
        let acc = (self.tp + self.tn) as f64 / (self.tp + self.fp + self.tn + self.fn_).max(1) as f64;
        (p, r, f1, acc)
    }
}

fn main() {
    fs::create_dir_all(OUT_DIR).unwrap();
    println!("=== E115-REPAIR-MATRIX-OUT-START ===");
    println!("# E115-REPAIR-MATRIX: 完全展開行列 M_keep/M_del × 4 集約方式\n");

    // ── 1. 全ペアの (gram_bs, is_keep) を構築
    let mut pairs: Vec<(String, Vec<([u64; NW], bool)>)> = Vec::new();
    for &name in PAIRS {
        let buggy = fs::read_to_string(format!("{BUGGY_DIR}/{name}.rs")).unwrap();
        let gold  = fs::read_to_string(format!("{GOLD_DIR}/{name}.rs")).unwrap();
        let gi = gram_set(&buggy);
        let gj = gram_set(&gold);
        let grams: Vec<_> = gi.iter().map(|g| (gram_bitset(g), gj.contains(g))).collect();
        pairs.push((name.to_string(), grams));
    }

    let variants = ["A.SUM", "B.MAX", "C.TOP5", "D.COUNT_GE"];
    let mut totals: Vec<Counts> = vec![Counts::default(); variants.len()];

    println!("## leave-one-pair-out × 4 variants\n");
    println!("| held-out | variant | TP | FP | TN | FN | P | R | **F1** | acc |");
    println!("|----------|---------|----|----|----|----|---|---|--------|-----|");

    let mut all_results = Vec::new();

    for hold in 0..PAIRS.len() {
        // train: 4 pairs に分けた KEEP / DELETE 行列
        let mut m_keep: Vec<[u64; NW]> = Vec::new();
        let mut m_del: Vec<[u64; NW]> = Vec::new();
        for (i, (_, grams)) in pairs.iter().enumerate() {
            if i == hold { continue; }
            for (bs, is_keep) in grams {
                if *is_keep { m_keep.push(*bs); } else { m_del.push(*bs); }
            }
        }
        let nk = m_keep.len() as u128;
        let nd = m_del.len() as u128;
        let (name, te) = &pairs[hold];

        // 各 variant 用カウンタ
        let mut cnt: Vec<Counts> = vec![Counts::default(); variants.len()];

        for (x, is_keep) in te {
            // sim ベクトル計算 (1 回だけ)
            let mut sk: Vec<u32> = m_keep.iter().map(|r| and_pop(x, r)).collect();
            let mut sd: Vec<u32> = m_del .iter().map(|r| and_pop(x, r)).collect();

            // ── A. SUM: Σsk·nd vs Σsd·nk  (整数比較、除算なし)
            let sum_k: u128 = sk.iter().map(|&v| v as u128).sum();
            let sum_d: u128 = sd.iter().map(|&v| v as u128).sum();
            cnt[0].add(*is_keep, sum_k * nd > sum_d * nk);

            // ── B. MAX
            let mx_k = *sk.iter().max().unwrap_or(&0);
            let mx_d = *sd.iter().max().unwrap_or(&0);
            cnt[1].add(*is_keep, mx_k > mx_d);

            // ── C. TOP-5 平均 (整数比較: 合計を比較すれば平均比較と等価 (両方 K=5))
            let k = 5usize.min(sk.len()).min(sd.len());
            sk.sort_unstable_by(|a,b| b.cmp(a));
            sd.sort_unstable_by(|a,b| b.cmp(a));
            let top_k_k: u32 = sk.iter().take(k).sum();
            let top_k_d: u32 = sd.iter().take(k).sum();
            cnt[2].add(*is_keep, top_k_k > top_k_d);

            // ── D. COUNT_GE: τ = popcount(x) / 2
            let tau = pop(x) / 2;
            let c_k = sk.iter().filter(|&&v| v >= tau).count() as u128;
            let c_d = sd.iter().filter(|&&v| v >= tau).count() as u128;
            // c_k / nk vs c_d / nd  → c_k*nd vs c_d*nk
            cnt[3].add(*is_keep, c_k * nd > c_d * nk);
        }

        for (i, v) in variants.iter().enumerate() {
            let (p, r, f1, acc) = cnt[i].metrics();
            println!("| {} | {} | {} | {} | {} | {} | {:.3} | {:.3} | **{:.3}** | {:.3} |",
                name, v, cnt[i].tp, cnt[i].fp, cnt[i].tn, cnt[i].fn_, p, r, f1, acc);
            totals[i].tp += cnt[i].tp; totals[i].fp += cnt[i].fp;
            totals[i].tn += cnt[i].tn; totals[i].fn_ += cnt[i].fn_;
            all_results.push((name.clone(), v.to_string(), cnt[i].clone(), p, r, f1, acc));
        }
        println!("|  |  |  |  |  |  |  |  |  |  |"); // 視覚区切り
    }

    println!("\n## マイクロ集計 (5 ペア合算)\n");
    println!("| variant | TP | FP | TN | FN | P | R | **F1** | acc |");
    println!("|---------|----|----|----|----|---|---|--------|-----|");
    let mut macro_md = String::new();
    for (i, v) in variants.iter().enumerate() {
        let (p, r, f1, acc) = totals[i].metrics();
        println!("| {} | {} | {} | {} | {} | {:.3} | {:.3} | **{:.3}** | {:.3} |",
            v, totals[i].tp, totals[i].fp, totals[i].tn, totals[i].fn_, p, r, f1, acc);
        macro_md.push_str(&format!("| {} | {:.3} | {:.3} | **{:.3}** | {:.3} |\n", v, p, r, f1, acc));
    }

    // ── マクロ平均 (per-pair 平均)
    println!("\n## マクロ平均 (per-pair 平均)\n");
    println!("| variant | macro-P | macro-R | **macro-F1** | macro-acc |");
    println!("|---------|---------|---------|--------------|-----------|");
    for (i, v) in variants.iter().enumerate() {
        let mut sp = 0f64; let mut sr = 0f64; let mut sf = 0f64; let mut sa = 0f64;
        let mut n = 0;
        for r in &all_results {
            if r.1 == *v { sp += r.3; sr += r.4; sf += r.5; sa += r.6; n += 1; }
        }
        let n = n as f64;
        println!("| {} | {:.3} | {:.3} | **{:.3}** | {:.3} |", v, sp/n, sr/n, sf/n, sa/n);
    }

    // Markdown 保存
    let mut md = String::new();
    md.push_str("# E115-REPAIR-MATRIX — 完全展開行列 × 4 集約\n\n");
    md.push_str("## マイクロ集計 (5 ペア合算)\n\n");
    md.push_str("| variant | P | R | F1 | acc |\n|---------|---|---|----|-----|\n");
    md.push_str(&macro_md);
    fs::write(format!("{OUT_DIR}/repair_matrix.md"), md).unwrap();

    println!("\n保存: {OUT_DIR}/repair_matrix.md");
    println!("=== E115-REPAIR-MATRIX-OUT-END ===");
}
