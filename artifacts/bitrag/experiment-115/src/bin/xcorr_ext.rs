/// E115-XCORR-EXT: 完全展開行列 M_c を使った IDF² / XCORR 拡張
///
/// 旧: counter (= col-sum) と global IDF² だけで判定 → c に偏る (28%)
/// 新: 行列 M_c から得られる構造を直接活用
///
/// 4 変種:
///   A. baseline      : global IDF² × col-sum_c                (旧 XCORR-BLOCK)
///   B. per-class IDF²: 各クラスでの希少度 IDF²_c × col-sum_c
///   C. discriminative: w_c[b] = max(0, p_c[b] - max_{c'≠c} p_{c'}[b]) × col-sum_c
///                      ("c 特有の bit" に集中する重み)
///   D. NN-XCORR (top-k): Σ_(top-k 行) popcount(x AND r) を score とする
///                       行列 M_c の各行と直接マッチ (nearest-neighbor)

use std::fs;
use std::path::PathBuf;
use std::time::Instant;

const NW: usize = 16;
const NBITS: usize = NW * 64;
const N_GRAM: usize = 4;
const TOP_K: usize = 5; // NN-XCORR の top-k
const DATASET: &str = "artifacts/bitrag/experiment-115/dataset";
const OUT_DIR: &str = "artifacts/bitrag/experiment-115/results";
const LANGS: &[(&str,&str)] = &[
    ("rust","rs"), ("c","c"), ("go","go"), ("javascript","js"), ("python","py"),
];

#[derive(PartialEq)]
enum TokState { Start, Ident, Num, NewlineSeen }
struct IncTokenizer { buf: String, state: TokState }
impl IncTokenizer {
    fn new() -> Self { Self { buf: String::new(), state: TokState::Start } }
    fn feed(&mut self, c: char) -> Vec<String> {
        let mut emit = Vec::new();
        match self.state {
            TokState::Start => self.handle(c, &mut emit),
            TokState::Ident => if c.is_alphanumeric() || c == '_' { self.buf.push(c); } else { emit.push(std::mem::take(&mut self.buf)); self.state = TokState::Start; self.handle(c, &mut emit); }
            TokState::Num => if c.is_ascii_digit() || c == '.' { self.buf.push(c); } else { emit.push(std::mem::take(&mut self.buf)); self.state = TokState::Start; self.handle(c, &mut emit); }
            TokState::NewlineSeen => if c.is_whitespace() { } else { emit.push("\n".into()); self.state = TokState::Start; self.handle(c, &mut emit); }
        }
        emit
    }
    fn handle(&mut self, c: char, emit: &mut Vec<String>) {
        if c == '\n' { self.state = TokState::NewlineSeen; }
        else if c.is_whitespace() { }
        else if c.is_alphabetic() || c == '_' { self.buf.push(c); self.state = TokState::Ident; }
        else if c.is_ascii_digit() { self.buf.push(c); self.state = TokState::Num; }
        else { emit.push(c.to_string()); }
    }
    fn flush(&mut self) -> Vec<String> {
        let mut emit = Vec::new();
        if !self.buf.is_empty() { emit.push(std::mem::take(&mut self.buf)); }
        if matches!(self.state, TokState::NewlineSeen) { emit.push("\n".into()); }
        self.state = TokState::Start; emit
    }
}
fn fnv64(bytes: &[u8]) -> u64 { let mut h: u64 = 0xcbf29ce484222325; for &b in bytes { h ^= b as u64; h = h.wrapping_mul(0x100000001b3); } h }
fn build_bitset(src: &str) -> [u64; NW] {
    let mut bs = [0u64; NW];
    let mut tok = IncTokenizer::new();
    let mut window: [Option<String>; N_GRAM] = Default::default();
    let mut wlen = 0usize; let mut widx = 0usize;
    let mut consume = |t: String, bs: &mut [u64; NW], w: &mut [Option<String>; N_GRAM], wl: &mut usize, wi: &mut usize| {
        w[*wi] = Some(t); *wi = (*wi + 1) % N_GRAM; if *wl < N_GRAM { *wl += 1; }
        if *wl == N_GRAM {
            let mut buf = Vec::new();
            for i in 0..N_GRAM { let idx = (*wi + i) % N_GRAM; if let Some(s) = &w[idx] { buf.extend_from_slice(s.as_bytes()); buf.push(0); } }
            let bit = (fnv64(&buf) as usize) % NBITS;
            bs[bit/64] |= 1u64 << (bit%64);
        }
    };
    for c in src.chars() { for t in tok.feed(c) { consume(t, &mut bs, &mut window, &mut wlen, &mut widx); } }
    for t in tok.flush() { consume(t, &mut bs, &mut window, &mut wlen, &mut widx); }
    bs
}

fn load() -> (Vec<[u64; NW]>, Vec<usize>) {
    let mut x = Vec::new(); let mut y = Vec::new();
    for (li, (lang, ext)) in LANGS.iter().enumerate() {
        let dir = format!("{DATASET}/{lang}");
        let mut entries: Vec<PathBuf> = match fs::read_dir(&dir) {
            Ok(it) => it.filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.extension().map(|s| s == *ext).unwrap_or(false)).collect(),
            Err(_) => continue,
        };
        entries.sort();
        for p in entries {
            if let Ok(s) = fs::read_to_string(&p) {
                if s.len() < 100 { continue; }
                x.push(build_bitset(&s)); y.push(li);
            }
        }
    }
    (x, y)
}
fn split(n: usize, num: usize, den: usize, seed: u64) -> (Vec<usize>, Vec<usize>) {
    let mut idx: Vec<usize> = (0..n).collect();
    let mut s = seed.max(1);
    for i in (1..n).rev() {
        s ^= s >> 12; s ^= s << 25; s ^= s >> 27;
        let j = (s.wrapping_mul(0x2545_F491_4F6C_DD1D) as usize) % (i + 1);
        idx.swap(i, j);
    }
    let cut = n * num / den;
    (idx[..cut].to_vec(), idx[cut..].to_vec())
}

// ─── 各クラスの DF, col-sum
fn df_table(rows: &[[u64; NW]]) -> Vec<u32> {
    let mut df = vec![0u32; NBITS];
    for r in rows {
        for b in 0..NBITS { if (r[b/64] >> (b%64)) & 1 == 1 { df[b] += 1; } }
    }
    df
}
// floor(log2(n/df))^2
fn idf2_from_df(df: &[u32], n: u32) -> Vec<u32> {
    let mut idf2 = vec![0u32; NBITS];
    for b in 0..NBITS {
        if df[b] == 0 { continue; }
        let r = n.max(1) / df[b].max(1);
        if r <= 1 { continue; }
        let l = 31 - r.leading_zeros();
        idf2[b] = l * l;
    }
    idf2
}
// XCORR score = Σ_b w[b] · x[b] · agg[b]
fn xcorr(x: &[u64; NW], w: &[u32], agg: &[u32]) -> u128 {
    let mut s: u128 = 0;
    for word in 0..NW {
        let mut wv = x[word];
        while wv != 0 {
            let j = wv.trailing_zeros() as usize;
            let b = word*64 + j;
            s += (w[b] as u128) * (agg[b] as u128);
            wv &= wv - 1;
        }
    }
    s
}
// AND popcount (Hamming 類似度)
fn and_pop(a: &[u64; NW], b: &[u64; NW]) -> u32 {
    let mut s = 0u32;
    for i in 0..NW { s += (a[i] & b[i]).count_ones(); }
    s
}

fn split_by_class(x: &[[u64; NW]], y: &[usize], idx: &[usize], n_class: usize) -> Vec<Vec<[u64; NW]>> {
    let mut m: Vec<Vec<[u64; NW]>> = vec![Vec::new(); n_class];
    for &i in idx { m[y[i]].push(x[i]); }
    m
}

fn main() {
    fs::create_dir_all(OUT_DIR).unwrap();
    let cnames: Vec<&str> = LANGS.iter().map(|(l,_)| *l).collect();
    let n_class = LANGS.len();

    println!("=== E115-XCORR-EXT-OUT-START ===");
    println!("# E115-XCORR-EXT: 完全展開行列 M_c で IDF² / XCORR 拡張\n");

    let (x, y) = load();
    let n = x.len();
    println!("総 {} 件, {} クラス", n, n_class);

    let (tr, te) = split(n, 4, 5, 0xBEEF);
    println!("train={} test={}\n", tr.len(), te.len());

    // ─── 学習: per-class M_c, df_c, col-sum (= df_c) [このモデルでは同じ]
    let t0 = Instant::now();
    let mats: Vec<Vec<[u64; NW]>> = split_by_class(&x, &y, &tr, n_class);
    let dfs: Vec<Vec<u32>> = mats.iter().map(|m| df_table(m)).collect();
    let totals: Vec<u32> = mats.iter().map(|m| m.len() as u32).collect();

    // (A) global IDF² (baseline): tr 全体で 1 つ
    let global_df: Vec<u32> = {
        let mut d = vec![0u32; NBITS];
        for c in 0..n_class { for b in 0..NBITS { d[b] += dfs[c][b]; } }
        d
    };
    let global_idf2 = idf2_from_df(&global_df, tr.len() as u32);

    // (B) per-class IDF²_c: クラス c 内の希少度
    let per_class_idf2: Vec<Vec<u32>> = (0..n_class)
        .map(|c| idf2_from_df(&dfs[c], totals[c]))
        .collect();

    // (C) discriminative weight: bit b の "クラス c 特有度"
    //   p_c[b] = df_c[b]/n_c (整数比のため p × DENOM で固定小数)
    //   w_c[b] = max(0, p_c[b] - max_{c'≠c} p_{c'}[b])
    //   2^16 倍してスケーリング
    const DENOM: u64 = 1 << 16;
    let p: Vec<Vec<u64>> = (0..n_class).map(|c| {
        dfs[c].iter().map(|&d| (d as u64 * DENOM) / totals[c].max(1) as u64).collect()
    }).collect();
    let disc: Vec<Vec<u32>> = (0..n_class).map(|c| {
        let mut w = vec![0u32; NBITS];
        for b in 0..NBITS {
            let mut max_other: u64 = 0;
            for c2 in 0..n_class {
                if c2 != c && p[c2][b] > max_other { max_other = p[c2][b]; }
            }
            if p[c][b] > max_other { w[b] = (p[c][b] - max_other) as u32; }
        }
        w
    }).collect();

    let train_ms = t0.elapsed().as_millis();
    println!("学習 (4 変種の重み構築): {} ms\n", train_ms);

    // ─── 予測 (4 変種を一気に評価)
    // クラスサイズの違いは予測時に正規化:
    //   score_c / total_c で比較 → 整数比較 score_c * Π_{c'} total_{c'} / total_c
    let prod: u128 = totals.iter().map(|&t| t.max(1) as u128).product();

    fn predict_with(
        x: &[u64; NW],
        weights: &[Vec<u32>],   // [n_class][NBITS]  or  per-class
        aggs: &[Vec<u32>],
        totals: &[u32],
        prod: u128,
        global_w: Option<&[u32]>,  // baseline 用 (global IDF² を全クラス同一)
    ) -> usize {
        let mut best = 0usize; let mut best_num: u128 = 0;
        for c in 0..aggs.len() {
            let w = global_w.unwrap_or(&weights[c]);
            let raw = xcorr(x, w, &aggs[c]);
            let t = totals[c].max(1) as u128;
            let num = raw * (prod / t);
            if num > best_num { best_num = num; best = c; }
        }
        best
    }

    // (D) NN-XCORR: 各クラスの行と直接マッチ。top-K の popcount 平均
    fn predict_nn(
        x: &[u64; NW],
        mats: &[Vec<[u64; NW]>],
    ) -> usize {
        let k = TOP_K;
        let mut best = 0usize; let mut best_score: u64 = 0;
        for c in 0..mats.len() {
            let mut sims: Vec<u32> = mats[c].iter().map(|r| and_pop(x, r)).collect();
            sims.sort_unstable_by(|a,b| b.cmp(a));
            let kk = k.min(sims.len()).max(1);
            let s: u64 = sims.iter().take(kk).map(|&v| v as u64).sum::<u64>() / kk as u64;
            if s > best_score { best_score = s; best = c; }
        }
        best
    }

    // df = col-sum なので aggs = dfs を使う
    let aggs: Vec<Vec<u32>> = dfs.clone();

    // baseline 用の重み配列: 単に [global_idf2] を 5 つ参照しても同じ
    let dummy_per_class_baseline: Vec<Vec<u32>> = (0..n_class).map(|_| global_idf2.clone()).collect();

    let variants = [
        ("A. baseline (global IDF² × col-sum)", &dummy_per_class_baseline, true),
        ("B. per-class IDF²_c × col-sum_c", &per_class_idf2, false),
        ("C. discriminative w_c × col-sum_c", &disc, false),
    ];

    let mut results: Vec<(String, usize, usize, u128, Vec<Vec<u32>>)> = Vec::new();

    for (name, weights, is_baseline) in variants.iter() {
        let t1 = Instant::now();
        let mut conf = vec![vec![0u32; n_class]; n_class];
        let mut ok = 0usize;
        for &i in &te {
            let p = predict_with(&x[i], weights, &aggs, &totals, prod,
                if *is_baseline { Some(&global_idf2) } else { None });
            conf[y[i]][p] += 1;
            if p == y[i] { ok += 1; }
        }
        let pred_us = t1.elapsed().as_micros();
        results.push((name.to_string(), ok, te.len(), pred_us, conf));
    }

    // D: NN
    {
        let t1 = Instant::now();
        let mut conf = vec![vec![0u32; n_class]; n_class];
        let mut ok = 0usize;
        for &i in &te {
            let p = predict_nn(&x[i], &mats);
            conf[y[i]][p] += 1;
            if p == y[i] { ok += 1; }
        }
        let pred_us = t1.elapsed().as_micros();
        results.push((format!("D. NN-XCORR (top-{} popcount)", TOP_K), ok, te.len(), pred_us, conf));
    }

    // ─── サマリ
    println!("## 4 変種比較\n");
    println!("| 変種 | テスト精度 | 予測時間 |");
    println!("|------|-----------|---------|");
    for (name, ok, total, us, _) in &results {
        println!("| {} | **{:.4}** ({}/{}) | {} μs |",
            name, *ok as f64 / *total as f64, ok, total, us);
    }

    // ─── 各変種の混同行列
    for (name, _, _, _, conf) in &results {
        println!("\n### {} 混同行列", name);
        print!("| true \\ pred |");
        for c in &cnames { print!(" {} |", c); }
        println!();
        print!("|");
        for _ in 0..(n_class + 1) { print!("---|"); }
        println!();
        for i in 0..n_class {
            print!("| **{}** |", cnames[i]);
            for j in 0..n_class {
                let mark = if i == j { "★" } else { "" };
                print!(" {}{} |", conf[i][j], mark);
            }
            println!();
        }
    }

    // ─── discriminative weight の non-zero bit 数 (各クラス)
    println!("\n## C. discriminative w_c の non-zero bit 数 (= 'c 特有の bit' の数)");
    println!("| lang | non-zero | mean (×2^-16) | max (×2^-16) |");
    println!("|------|----------|---------------|--------------|");
    for c in 0..n_class {
        let nz = disc[c].iter().filter(|&&v| v > 0).count();
        let sum: u64 = disc[c].iter().map(|&v| v as u64).sum();
        let mean = if nz > 0 { sum as f64 / nz as f64 / DENOM as f64 } else { 0.0 };
        let max = *disc[c].iter().max().unwrap_or(&0) as f64 / DENOM as f64;
        println!("| {} | {} | {:.4} | {:.4} |", cnames[c], nz, mean, max);
    }

    // Markdown 保存
    let mut md = String::new();
    md.push_str("# E115-XCORR-EXT — 完全展開行列で IDF² / XCORR 拡張\n\n");
    md.push_str(&format!("- データ: {} 件 (train={}, test={})\n", n, tr.len(), te.len()));
    md.push_str(&format!("- 学習 (4 変種重み構築): {} ms\n\n", train_ms));
    md.push_str("## 4 変種比較\n\n| 変種 | テスト精度 | 予測時間 |\n|------|-----------|---------|\n");
    for (name, ok, total, us, _) in &results {
        md.push_str(&format!("| {} | **{:.4}** ({}/{}) | {} μs |\n",
            name, *ok as f64 / *total as f64, ok, total, us));
    }
    for (name, _, _, _, conf) in &results {
        md.push_str(&format!("\n## {} 混同行列\n\n| true \\ pred |", name));
        for c in &cnames { md.push_str(&format!(" {} |", c)); }
        md.push_str("\n|");
        for _ in 0..(n_class + 1) { md.push_str("---|"); }
        md.push('\n');
        for i in 0..n_class {
            md.push_str(&format!("| **{}** |", cnames[i]));
            for j in 0..n_class {
                let mark = if i == j { "★" } else { "" };
                md.push_str(&format!(" {}{} |", conf[i][j], mark));
            }
            md.push('\n');
        }
    }
    fs::write(format!("{OUT_DIR}/xcorr_ext.md"), md).unwrap();

    println!("\n保存: {OUT_DIR}/xcorr_ext.md");
    println!("=== E115-XCORR-EXT-OUT-END ===");
}
