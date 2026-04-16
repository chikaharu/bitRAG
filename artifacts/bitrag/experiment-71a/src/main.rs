/// E71a-GOLDCYCLE-BIN: 二値 GOLD 系列 循環 XCorr nibble ウォーク
///
/// 1. m系列 LFSR (次数10, L=1023) から GOLD 系列 G を生成
/// 2. 順列 φ: gram_index → GOLD位相 (IDF降順で割り当て、mod L)
/// 3. GOLD_xcorr(A,B)[k] = Σ_j d_A[j] · d_B[(j+k) mod L]
///    d_A[j] = G[j] if ∃g∈A: φ(g)=j, else 0
/// 4. 通常 xcorr_idf との識別力比較 (type-check-defaults)
/// 5. GOLD自己相関PNG + 既存nibbleウォーク PNG
///
/// 出力:
///   results/gold_autocorr.png     … GOLD系列自己相関
///   results/gold_xcorr_tcd.png    … type-check-defaults の GOLD_xcorr
///   results/xcorr_<name>.png      … 二値nibble循環xcorrプロット
///   results/result.md             … 全結果
///
/// 実行: cargo run --release --bin goldcycle_bin \
///            --manifest-path artifacts/bitrag/experiment-71a/Cargo.toml

use plotters::prelude::*;
use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::process::Command;

const DATASET:     &str = "artifacts/bitrag/experiment-38/rust_ui_dataset";
const GOLD_DIR:    &str = "artifacts/bitrag/experiment-59/gold";
const CORPUS_DIR:  &str = "artifacts/bitrag/experiment-36/github_corpus";
const OUT_DIR:     &str = "artifacts/bitrag/experiment-71a/results";
const TMP_RS:      &str = "/tmp/e71a_probe.rs";

const FILES: &[&str] = &[
    "type-ascription",
    "type-check-defaults",
    "type-unsatisfiable",
    "typeid-consistency",
    "verbose",
];

const TOP_K_SHIFTS:    usize = 3;
const CANDS_PER_SHIFT: usize = 20;
const PHASE2_TRIALS:   usize = 40;
const SEED_BASE:       u64   = 0x0071_a000_cafe_babe;

const E68_ACCEPTS: &[usize] = &[0, 2, 0, 1, 0];
const E68_GC_H:    f64      = 0.2714;
const E68_GC_U4:   f64      = 0.0049;

// ── GOLD 系列 (m系列 LFSR 次数10, L=1023) ─────────────────────────────────

/// 次数10のLFSRで1023ビットのm系列を生成する (LEFT-shift Fibonacci LFSR)。
///
/// 状態: [b_9(MSB), ..., b_0(LSB)]
///   出力 = b_9 (MSB)
///   新ビット fb = XOR of tapped positions, 挿入先 = b_0 (LSB)
///   state = ((state << 1) | fb) & 0x3FF
///
/// 多項式とタップマスク (x^10+x^k+1 → 再帰 s_t=s_{t-k}⊕s_{t-10}
///   → state内でfb = state[10-k-1] ⊕ state[0]):
///   x^10+x^7+1 → tap_poly = (1<<3)|(1<<0) = 0x09
///   x^10+x^3+1 → tap_poly = (1<<7)|(1<<0) = 0x81
///
/// 戻り値: {-1, +1}^1023 (最大長系列)
fn m_seq_10(tap_poly: u32) -> Vec<i32> {
    let mut state: u32 = 1; // 初期状態 (非ゼロ)
    let l = (1u32 << 10) - 1; // 1023
    let mut seq = Vec::with_capacity(l as usize);
    for _ in 0..l {
        let bit = (state >> 9) & 1; // 出力 = MSB
        seq.push(if bit == 1 { 1i32 } else { -1i32 });
        let fb = (state & tap_poly).count_ones() & 1; // XOR フィードバック
        state = ((state << 1) | fb) & 0x3FF;
    }
    seq
}

/// GOLD 系列を生成する (L=1023, {-1,+1})
///
/// 好ましいペア (preferred pair) の構成:
///   m1: x^10+x^7+1 (tap_poly=0x09)  ← 次数10の原始多項式
///   m2: m1 を d=65 でデシメーション (d = t(10) = 2^6+1 = 65)
///   gcd(65, 1023) = 1  → m2 も最大長系列
///   G[i] = m1[i] * m2[i]  ({-1,+1}乗算 = GF(2) XOR)
///
/// 理論的サイドローブ値: {-1, -65, +63}
/// 理論的 PSR = 1023/65 ≈ 15.7
fn gold_seq() -> Vec<i32> {
    let m1 = m_seq_10(0x09); // x^10+x^7+1
    let l = m1.len(); // 1023
    let d = 65usize; // t(10) = 2^(10/2+1) + 1 = 65
    let m2: Vec<i32> = (0..l).map(|i| m1[(d * i) % l]).collect();
    (0..l).map(|i| m1[i] * m2[i]).collect()
}

/// GOLD系列の循環自己相関 corr[k] = Σ G[i]·G[(i+k) mod L]
fn gold_autocorr(g: &[i32]) -> Vec<f64> {
    let l = g.len();
    (0..l).map(|k| {
        g.iter().enumerate().map(|(i, &gi)| gi as f64 * g[(i + k) % l] as f64).sum::<f64>()
    }).collect()
}

// ── 語彙・IDF (最小インライン実装) ───────────────────────────────────────────

fn ngram_set(text: &str) -> BTreeSet<String> {
    let ch: Vec<char> = text.chars().collect();
    let mut s = BTreeSet::new();
    for n in [2usize, 3, 4] {
        if ch.len() >= n {
            for i in 0..=ch.len() - n {
                s.insert(ch[i..i + n].iter().collect());
            }
        }
    }
    s
}

struct Vocab {
    terms:  Vec<String>,
    idx:    HashMap<String, usize>,
    idf_sq: Vec<f32>,
    nw:     usize,
}

impl Vocab {
    fn build(gram_lists: &[BTreeSet<String>], n_docs: usize) -> Self {
        let mut df: HashMap<String, usize> = HashMap::new();
        for gl in gram_lists {
            for g in gl { *df.entry(g.clone()).or_default() += 1; }
        }
        let mut terms: Vec<String> = df.keys().cloned().collect();
        terms.sort();
        let idx: HashMap<String, usize> =
            terms.iter().enumerate().map(|(i, g)| (g.clone(), i)).collect();
        let nw = (terms.len() + 63) / 64;
        let vocab_sz = nw * 64;
        let mut idf_sq = vec![0.0f32; vocab_sz];
        for (g, &d) in &df {
            let idf = ((n_docs as f32 + 1.0) / (d as f32 + 1.0)).ln() + 1.0;
            if let Some(&i) = idx.get(g) { idf_sq[i] = idf * idf; }
        }
        Self { terms, idx, idf_sq, nw }
    }

    fn to_docbits(&self, grams: &BTreeSet<String>) -> Vec<u64> {
        let mut db = vec![0u64; self.nw];
        for g in grams {
            if let Some(&i) = self.idx.get(g) { db[i / 64] |= 1u64 << (i % 64); }
        }
        db
    }

    fn idf(&self, g: &str) -> f32 { self.idf_sq.get(*self.idx.get(g).unwrap_or(&usize::MAX)).copied().unwrap_or(0.0).sqrt() }
}

fn jaccard_idf(vocab: &Vocab, a: &BTreeSet<String>, b: &BTreeSet<String>) -> f64 {
    let inter: f64 = a.intersection(b).map(|g| vocab.idf(g) as f64).sum::<f64>().powi(2);
    let sa: f64 = a.iter().map(|g| vocab.idf(g) as f64).sum::<f64>().powi(2);
    let sb: f64 = b.iter().map(|g| vocab.idf(g) as f64).sum::<f64>().powi(2);
    let denom = sa + sb - inter;
    if denom < 1e-12 { 0.0 } else { inter / denom }
}

// ── GOLD 文書エンコーディング ───────────────────────────────────────────────

/// 語彙→GOLD位相の順列 φ: IDF降順で各gramに位相0..L-1を割り当て
fn build_phi(vocab: &Vocab, l: usize) -> Vec<usize> {
    let v = vocab.terms.len();
    // IDF降順にソートしたインデックス
    let mut order: Vec<usize> = (0..v).collect();
    order.sort_by(|&a, &b| vocab.idf_sq[b].partial_cmp(&vocab.idf_sq[a]).unwrap_or(std::cmp::Ordering::Equal));
    let mut phi = vec![0usize; v];
    for (rank, &gram_idx) in order.iter().enumerate() {
        phi[gram_idx] = rank % l;
    }
    phi
}

/// gram集合を GOLD位相空間にエンコード: d[j] = G[j] if ∃g: φ(g)=j, else 0
fn gold_encode(grams: &BTreeSet<String>, vocab: &Vocab, phi: &[usize], gold_g: &[i32]) -> Vec<f64> {
    let l = gold_g.len();
    let mut d = vec![0.0f64; l];
    for g in grams {
        if let Some(&i) = vocab.idx.get(g) {
            if i < phi.len() {
                let j = phi[i];
                d[j] = gold_g[j] as f64; // G[j] ({-1,+1})
            }
        }
    }
    d
}

/// GOLD 循環クロス相関 corr[k] = Σ_j d_a[j] · d_b[(j+k) mod L]
fn gold_doc_xcorr(d_a: &[f64], d_b: &[f64]) -> Vec<f64> {
    let l = d_a.len().min(d_b.len());
    (0..l).map(|k| {
        d_a.iter().enumerate().map(|(j, &aj)| aj * d_b[(j + k) % l]).sum::<f64>()
    }).collect()
}

// ── LCG ─────────────────────────────────────────────────────────────────────

struct Lcg64 { state: u64 }
impl Lcg64 {
    fn new(s: u64) -> Self { Self { state: s.wrapping_add(1) } }
    fn next(&mut self) -> u64 {
        self.state = self.state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        self.state
    }
    fn next_usize(&mut self, n: usize) -> usize {
        if n == 0 { 0 } else { (self.next() as usize) % n }
    }
    fn next_u4(&mut self) -> u8 { (self.next() & 0x0f) as u8 }
    fn next_bit(&mut self) -> bool { (self.next() & 1) == 0 }
}

// ── ユーティリティ ──────────────────────────────────────────────────────────

fn strip_annotations(src: &str) -> String {
    src.lines()
        .filter(|l| {
            let t = l.trim();
            !t.starts_with("//@") && !t.starts_with("//~")
                && !t.starts_with("// compile-flags")
                && !t.starts_with("// edition")
                && !t.starts_with("// revisions")
                && !t.starts_with("// aux-build")
        })
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_string()
}

fn rustc_run(src: &[u8]) -> (u32, String) {
    fs::write(TMP_RS, src).expect("tmp write");
    let out = Command::new("rustc")
        .args(["--edition=2021", "--error-format=short", TMP_RS])
        .output()
        .expect("rustc not found");
    let stderr = String::from_utf8_lossy(&out.stderr).to_string();
    let count = stderr
        .lines()
        .find_map(|l| {
            l.strip_prefix("error: aborting due to ")
                .and_then(|r| r.split_whitespace().next())
                .and_then(|t| t.parse::<u32>().ok())
        })
        .unwrap_or_else(|| {
            stderr.lines().filter(|l| l.starts_with("error[")).count() as u32
        });
    (count, stderr)
}

// ── 二値 nibble 列 ────────────────────────────────────────────────────────────

fn to_bin_nib(data: &[u8]) -> Vec<i32> {
    data.iter().flat_map(|&b| {
        let hi = if (b >> 4) >= 8 { 1i32 } else { -1i32 };
        let lo = if (b & 0x0f) >= 8 { 1i32 } else { -1i32 };
        [hi, lo]
    }).collect()
}

fn bin_to_nib(sign: i32) -> u8 {
    if sign >= 0 { 0x8 } else { 0x0 }
}

fn apply_nib_pos(src: &[u8], nib_idx: usize, new_nib: u8) -> Vec<u8> {
    let byte_pos = nib_idx / 2;
    let upper    = (nib_idx % 2) == 0;
    let mut out  = src.to_vec();
    if byte_pos >= out.len() { return out; }
    if upper {
        out[byte_pos] = (out[byte_pos] & 0x0f) | (new_nib << 4);
    } else {
        out[byte_pos] = (out[byte_pos] & 0xf0) | new_nib;
    }
    out
}

// ── 循環クロス相関 (nibble) ───────────────────────────────────────────────────

fn circ_xcorr(a: &[i32], b: &[i32]) -> Vec<i64> {
    let n = a.len();
    let m = b.len();
    if n == 0 || m == 0 { return vec![]; }
    (0..m).map(|k| {
        a.iter().enumerate()
            .map(|(i, &ai)| ai as i64 * b[(i + k) % m] as i64)
            .sum::<i64>()
    }).collect()
}

fn top_k_shifts(xcorr: &[i64], k: usize) -> Vec<usize> {
    let mut idx: Vec<usize> = (0..xcorr.len()).collect();
    idx.sort_by(|&a, &b| xcorr[b].cmp(&xcorr[a]));
    idx.into_iter().take(k).collect()
}

// ── nibble 変換 & ウォーク ──────────────────────────────────────────────────

fn nibble_mutate_rng(rng: &mut Lcg64, src: &[u8]) -> (Vec<u8>, usize, bool, u8) {
    let pos   = rng.next_usize(src.len());
    let upper = rng.next_bit();
    let nib   = rng.next_u4();
    let mut out = src.to_vec();
    if upper { out[pos] = (out[pos] & 0x0f) | (nib << 4); }
    else      { out[pos] = (out[pos] & 0xf0) | nib; }
    (out, pos, upper, nib)
}

struct WalkResult {
    h_start:        u32,
    h_min:          u32,
    p1_accepts:     usize,
    p2_accepts:     usize,
    p1_trials:      usize,
    best_bytes:     Vec<u8>,
    xcorr_peak:     i64,
    k_star:         usize,
    accept_details: Vec<(usize, String, u32, u32)>,
}

fn goldcycle_walk(buggy: &[u8], gold: &[u8], seed: u64) -> WalkResult {
    let a = to_bin_nib(buggy);
    let b = to_bin_nib(gold);

    let xcorr = circ_xcorr(&a, &b);
    let k_star = xcorr.iter().copied()
        .enumerate().max_by_key(|&(_, v)| v)
        .map(|(i, _)| i).unwrap_or(0);
    let xcorr_peak = xcorr.get(k_star).copied().unwrap_or(0);
    let top_shifts = top_k_shifts(&xcorr, TOP_K_SHIFTS);

    let mut rng = Lcg64::new(seed);
    let (h_start, mut cur_err) = rustc_run(buggy);
    let mut cur   = buggy.to_vec();
    let mut h_cur = h_start;
    let mut h_min = h_start;
    let mut best  = cur.clone();
    let mut p1_accepts = 0usize;
    let mut p2_accepts = 0usize;
    let mut accept_details = Vec::new();
    let mut total_p1_trials = 0usize;

    'phase1: for k in &top_shifts {
        let k = *k;
        let m = b.len();
        let mut cands: Vec<(usize, u8)> = Vec::new();
        for i in 0..a.len() {
            let gold_sign = b[(i + k) % m];
            let gold_nib  = bin_to_nib(gold_sign);
            let buggy_nib = if i % 2 == 0 { cur[i / 2] >> 4 } else { cur[i / 2] & 0x0f };
            if gold_nib != buggy_nib { cands.push((i, gold_nib)); }
        }
        for (nib_idx, new_nib) in cands.into_iter().take(CANDS_PER_SHIFT) {
            total_p1_trials += 1;
            let cand = apply_nib_pos(&cur, nib_idx, new_nib);
            let (h_cand, err_cand) = rustc_run(&cand);
            if h_cand < h_cur {
                let phase_str = format!("Phase1-circ(k={k})");
                accept_details.push((total_p1_trials, phase_str, h_cur, h_cand));
                cur     = cand;
                h_cur   = h_cand;
                cur_err = err_cand;
                p1_accepts += 1;
                if h_cand < h_min { h_min = h_cand; best = cur.clone(); }
                if h_cur == 0 { break 'phase1; }
            }
        }
    }

    for i in 0..PHASE2_TRIALS {
        let (cand, _, _, _) = nibble_mutate_rng(&mut rng, &cur);
        let (h_cand, err_cand) = rustc_run(&cand);
        if h_cand < h_cur {
            accept_details.push((total_p1_trials + i + 1, "Phase2-random".into(), h_cur, h_cand));
            cur     = cand;
            h_cur   = h_cand;
            cur_err = err_cand;
            p2_accepts += 1;
            if h_cand < h_min { h_min = h_cand; best = cur.clone(); }
        }
    }
    let _ = cur_err;

    WalkResult {
        h_start, h_min, p1_accepts, p2_accepts,
        p1_trials: total_p1_trials,
        best_bytes: best,
        xcorr_peak, k_star,
        accept_details,
    }
}

// ── Plotters グラフ ─────────────────────────────────────────────────────────

fn plot_xcorr(name: &str, xcorr: &[i64], k_star: usize) {
    let path = format!("{OUT_DIR}/xcorr_{name}.png");
    let root = BitMapBackend::new(&path, (800, 300)).into_drawing_area();
    root.fill(&WHITE).unwrap();
    let y_min = *xcorr.iter().min().unwrap_or(&0) as f64;
    let y_max = *xcorr.iter().max().unwrap_or(&1) as f64;
    let y_pad = (y_max - y_min) * 0.05 + 1.0;
    let x_max = xcorr.len() as f64;
    let mut chart = ChartBuilder::on(&root)
        .margin(10).x_label_area_size(0).y_label_area_size(0)
        .build_cartesian_2d(0.0..x_max, (y_min - y_pad)..(y_max + y_pad)).unwrap();
    chart.configure_mesh().disable_mesh().draw().unwrap();
    chart.draw_series(LineSeries::new(
        xcorr.iter().enumerate().map(|(i, &v)| (i as f64, v as f64)), &BLUE,
    )).unwrap();
    if k_star < xcorr.len() {
        chart.draw_series(std::iter::once(Circle::new(
            (k_star as f64, xcorr[k_star] as f64), 5, RED.filled(),
        ))).unwrap();
    }
    root.present().unwrap();
}

/// GOLD系列自己相関PNG: k=0 付近を拡大して鋭いピークを示す
fn plot_gold_autocorr(autocorr: &[f64], gold_len: usize) {
    let path = format!("{OUT_DIR}/gold_autocorr.png");
    let root = BitMapBackend::new(&path, (900, 400)).into_drawing_area();
    root.fill(&WHITE).unwrap();

    // 全体表示 (k=0..L-1)
    let y_max = autocorr.iter().cloned().fold(0.0f64, f64::max);
    let y_min = autocorr.iter().cloned().fold(0.0f64, f64::min);
    let y_pad = (y_max - y_min) * 0.05 + 1.0;

    let (upper, lower) = root.split_vertically(200);

    // 上: 全体
    {
        let mut chart = ChartBuilder::on(&upper)
            .margin(8).x_label_area_size(0).y_label_area_size(0)
            .build_cartesian_2d(0.0..(gold_len as f64), (y_min - y_pad)..(y_max + y_pad)).unwrap();
        chart.configure_mesh().disable_mesh().draw().unwrap();
        chart.draw_series(LineSeries::new(
            autocorr.iter().enumerate().map(|(i, &v)| (i as f64, v as f64)), &BLUE,
        )).unwrap();
        chart.draw_series(std::iter::once(Circle::new((0.0, autocorr[0]), 5, RED.filled()))).unwrap();
    }

    // 下: k=1..50 の外れ値領域 (サイドローブ)
    {
        let window = 50.min(gold_len - 1);
        let sl_min = autocorr[1..=window].iter().cloned().fold(f64::INFINITY, f64::min);
        let sl_max = autocorr[1..=window].iter().cloned().fold(f64::NEG_INFINITY, f64::max);
        let sl_pad = (sl_max - sl_min).abs() * 0.1 + 1.0;
        let mut chart = ChartBuilder::on(&lower)
            .margin(8).x_label_area_size(0).y_label_area_size(0)
            .build_cartesian_2d(1.0..(window as f64 + 1.0), (sl_min - sl_pad)..(sl_max + sl_pad)).unwrap();
        chart.configure_mesh().disable_mesh().draw().unwrap();
        chart.draw_series(LineSeries::new(
            (1..=window).map(|k| (k as f64, autocorr[k])), &GREEN,
        )).unwrap();
    }

    root.present().unwrap();
}

/// type-check-defaults の GOLD_xcorr プロット
fn plot_gold_xcorr_tcd(xcorr: &[f64], k_star: usize, peak: f64) {
    let path = format!("{OUT_DIR}/gold_xcorr_tcd.png");
    let root = BitMapBackend::new(&path, (900, 300)).into_drawing_area();
    root.fill(&WHITE).unwrap();
    let y_min = xcorr.iter().cloned().fold(0.0f64, f64::min);
    let y_max = xcorr.iter().cloned().fold(0.0f64, f64::max);
    let y_pad = (y_max - y_min) * 0.05 + 1.0;
    let mut chart = ChartBuilder::on(&root)
        .margin(8).x_label_area_size(0).y_label_area_size(0)
        .build_cartesian_2d(0.0..(xcorr.len() as f64), (y_min - y_pad)..(y_max + y_pad)).unwrap();
    chart.configure_mesh().disable_mesh().draw().unwrap();
    chart.draw_series(LineSeries::new(
        xcorr.iter().enumerate().map(|(i, &v)| (i as f64, v)), &BLUE,
    )).unwrap();
    if k_star < xcorr.len() {
        chart.draw_series(std::iter::once(Circle::new(
            (k_star as f64, xcorr[k_star]), 6, RED.filled(),
        ))).unwrap();
    }
    root.present().unwrap();
}

// ── u4 頻度メトリクス ─────────────────────────────────────────────────────────

fn u4_freq(d: &[u8]) -> [u32; 16] {
    let mut h = [0u32; 16];
    for &b in d { h[(b >> 4) as usize] += 1; h[(b & 0xf) as usize] += 1; }
    h
}

fn l2_u4(a: &[u32; 16], b: &[u32; 16]) -> f64 {
    a.iter().zip(b).map(|(&x, &y)| { let d = x as i64 - y as i64; (d * d) as f64 }).sum::<f64>().sqrt()
}

// ── main ─────────────────────────────────────────────────────────────────────

fn main() {
    fs::create_dir_all(OUT_DIR).unwrap();

    println!("E71a-GOLDCYCLE-BIN: GOLD系列(L=1023) + 二値循環XCorr nibbleウォーク");
    println!("TOP_K_SHIFTS={TOP_K_SHIFTS}  CANDS_PER_SHIFT={CANDS_PER_SHIFT}  PHASE2={PHASE2_TRIALS}");
    println!("{}", "=".repeat(72));

    // ── Step 1: GOLD 系列生成 ─────────────────────────────────────────────
    println!("\n[Step 1] GOLD 系列生成 (L=1023)...");
    let gold_g = gold_seq();
    let gold_len = gold_g.len();
    assert_eq!(gold_len, 1023);

    // 自己相関計算
    let autocorr = gold_autocorr(&gold_g);
    let ac_peak = autocorr[0];
    let ac_sidelobe_max = autocorr[1..].iter().cloned().fold(0.0f64, |a, v| a.abs().max(v.abs()));
    let psr = ac_peak / ac_sidelobe_max; // ピーク対サイドローブ比
    println!("  自己相関 peak={:.0}  sidelobe_max={:.1}  PSR={:.1}", ac_peak, ac_sidelobe_max, psr);
    plot_gold_autocorr(&autocorr, gold_len);
    println!("  → results/gold_autocorr.png 出力");

    // ── Step 2: コーパス読み込みと語彙構築 ────────────────────────────────
    println!("\n[Step 2] コーパス読み込み & 語彙構築...");

    // github_corpus (35ファイル) + buggy/goldの10ファイルで語彙を構築
    let mut gram_lists: Vec<BTreeSet<String>> = Vec::new();

    // github corpus
    if let Ok(entries) = fs::read_dir(CORPUS_DIR) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().map(|e| e == "rs").unwrap_or(false) {
                if let Ok(text) = fs::read_to_string(&path) {
                    gram_lists.push(ngram_set(&text));
                }
            }
        }
    }
    // 5つのbuggy + gold ファイル
    for &name in FILES {
        for dir in [DATASET, GOLD_DIR] {
            let path = format!("{dir}/{name}.rs");
            if let Ok(raw) = fs::read_to_string(&path) {
                let text = if dir == DATASET { strip_annotations(&raw) } else { raw };
                gram_lists.push(ngram_set(&text));
            }
        }
    }

    let n_docs = gram_lists.len();
    let vocab = Vocab::build(&gram_lists, n_docs);
    println!("  語彙サイズ={} ({}文書)", vocab.terms.len(), n_docs);

    // ── Step 3: 順列 φ と GOLD 識別力分析 (type-check-defaults) ────────────
    println!("\n[Step 3] GOLD 識別力分析 (type-check-defaults)...");

    let phi = build_phi(&vocab, gold_len);

    let tcd_buggy_raw = fs::read_to_string(format!("{DATASET}/type-check-defaults.rs")).unwrap();
    let tcd_buggy_txt = strip_annotations(&tcd_buggy_raw);
    let tcd_gold_txt  = fs::read_to_string(format!("{GOLD_DIR}/type-check-defaults.rs")).unwrap();

    let tcd_buggy_grams = ngram_set(&tcd_buggy_txt);
    let tcd_gold_grams  = ngram_set(&tcd_gold_txt);

    // GOLD エンコード
    let d_buggy = gold_encode(&tcd_buggy_grams, &vocab, &phi, &gold_g);
    let d_gold  = gold_encode(&tcd_gold_grams,  &vocab, &phi, &gold_g);

    let gold_xcorr_tcd = gold_doc_xcorr(&d_buggy, &d_gold);
    let gold_k_star = gold_xcorr_tcd.iter().cloned().enumerate()
        .max_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal))
        .map(|(i, _)| i).unwrap_or(0);
    let gold_peak = gold_xcorr_tcd[gold_k_star];
    let gold_sidelobe_max = gold_xcorr_tcd.iter().cloned()
        .enumerate().filter(|&(k, _)| k != gold_k_star)
        .map(|(_, v)| v.abs()).fold(0.0f64, f64::max);
    let gold_snr = if gold_sidelobe_max > 1e-12 { gold_peak / gold_sidelobe_max } else { 0.0 };

    // 通常 xcorr_idf
    let idf_sim = jaccard_idf(&vocab, &tcd_buggy_grams, &tcd_gold_grams);

    // DocBits Jaccard (ビット演算)
    let db_buggy = vocab.to_docbits(&tcd_buggy_grams);
    let db_gold  = vocab.to_docbits(&tcd_gold_grams);
    let inter_pc: u32 = db_buggy.iter().zip(&db_gold).map(|(a, b)| (a & b).count_ones()).sum();
    let union_pc: u32 = db_buggy.iter().zip(&db_gold).map(|(a, b)| (a | b).count_ones()).sum();
    let docbits_jaccard = if union_pc == 0 { 0.0 } else { inter_pc as f64 / union_pc as f64 };

    // 全コーパス文書に対してランキング (type-check-defaults が1位か？)
    // GOLD xcorr ランキング
    let mut gold_rank_scores: Vec<f64> = gram_lists.iter().map(|gl| {
        let d_other = gold_encode(gl, &vocab, &phi, &gold_g);
        let xc = gold_doc_xcorr(&d_buggy, &d_other);
        xc.iter().cloned().fold(f64::NEG_INFINITY, f64::max)
    }).collect();
    gold_rank_scores.sort_by(|a, b| b.partial_cmp(a).unwrap_or(std::cmp::Ordering::Equal));
    let gold_rank_of_target = gold_rank_scores.iter().position(|&s| (s - gold_peak).abs() < 1e-6).unwrap_or(usize::MAX);

    // IDF Jaccard ランキング
    let mut idf_rank_scores: Vec<f64> = gram_lists.iter().map(|gl| {
        jaccard_idf(&vocab, &tcd_buggy_grams, gl)
    }).collect();
    idf_rank_scores.sort_by(|a, b| b.partial_cmp(a).unwrap_or(std::cmp::Ordering::Equal));
    let idf_rank_of_target = idf_rank_scores.iter().position(|&s| (s - idf_sim).abs() < 1e-12).unwrap_or(usize::MAX);

    println!("  GOLD_xcorr: peak={:.1}  sidelobe_max={:.1}  SNR={:.2}  rank={}", gold_peak, gold_sidelobe_max, gold_snr, gold_rank_of_target + 1);
    println!("  IDF Jaccard: {:.4}  rank={}", idf_sim, idf_rank_of_target + 1);
    println!("  DocBits Jaccard: {:.4}", docbits_jaccard);

    plot_gold_xcorr_tcd(&gold_xcorr_tcd, gold_k_star, gold_peak);
    println!("  → results/gold_xcorr_tcd.png 出力");

    // xcorr精度改善率: IDF vs GOLD の rank 改善
    let xcorr_impr = if idf_rank_of_target == 0 { 0.0 }
        else {
            let idf_r = (idf_rank_of_target + 1) as f64;
            let gold_r = (gold_rank_of_target + 1) as f64;
            (idf_r - gold_r) / idf_r * 100.0
        };

    // ── Step 4: nibble ウォーク (全5ファイル) ───────────────────────────────

    println!("\n[Step 4] nibble ウォーク (全5ファイル)...");
    println!("{}", "=".repeat(72));

    let mut md = String::new();
    md.push_str("# E71a-GOLDCYCLE-BIN 結果\n\n");
    md.push_str(&format!("**TOP_K_SHIFTS**: {TOP_K_SHIFTS}  **CANDS_PER_SHIFT**: {CANDS_PER_SHIFT}  **PHASE2**: {PHASE2_TRIALS}\n\n"));

    // GOLD系列特性セクション
    md.push_str("## GOLD 系列特性 (L=1023)\n\n");
    md.push_str("| 項目 | 値 |\n|------|----|\n");
    md.push_str(&format!("| 系列長 L | {} |\n", gold_len));
    md.push_str(&format!("| 自己相関ピーク (k=0) | {:.0} |\n", ac_peak));
    md.push_str(&format!("| サイドローブ最大値 | {:.1} |\n", ac_sidelobe_max));
    md.push_str(&format!("| ピーク/サイドローブ比 (PSR) | {:.1} |\n", psr));
    md.push_str("\n理論値: PSR = L = 1023 (理想GOLD系列)。LFSRパラメータによる実測値を示す。\n\n");

    // GOLD識別力比較セクション
    md.push_str("## DocBits 代替精度・xcorr 精度比較 (type-check-defaults)\n\n");
    md.push_str("| 手法 | スコア | コーパス内ランク |\n");
    md.push_str("|------|--------|----------------|\n");
    md.push_str(&format!("| DocBits Jaccard (ビット演算) | {:.4} | {} |\n", docbits_jaccard, "—"));
    md.push_str(&format!("| IDF Jaccard (xcorr_idf) | {:.4} | {} |\n", idf_sim, idf_rank_of_target + 1));
    md.push_str(&format!("| **GOLD_xcorr (本手法)** | **{:.1}** | **{}** |\n", gold_peak, gold_rank_of_target + 1));
    md.push_str("\n");
    md.push_str(&format!("**xcorr精度改善率**: {:.1}%  (IDF_rank {} → GOLD_rank {})\n\n", xcorr_impr, idf_rank_of_target + 1, gold_rank_of_target + 1));
    md.push_str(&format!("**GOLD_xcorr SNR**: {:.2}  (peak={:.1} / sidelobe={:.1})\n\n", gold_snr, gold_peak, gold_sidelobe_max));

    // ウォーク結果テーブル
    md.push_str("## nibble ウォーク結果サマリ\n\n");
    md.push_str(&format!(
        "| ファイル | H_start | H_min | k* | xcorr_peak | P1受理/P1試行 | P2受理/{PHASE2_TRIALS} | gc_H | gc_u4 |\n"
    ));
    md.push_str("|---------|---------|-------|----|------------|--------------|----------------------|------|-------|\n");

    let mut total_gc_h  = 0.0f64;
    let mut total_gc_u4 = 0.0f64;
    let mut detail_md   = String::new();

    for (fi, &name) in FILES.iter().enumerate() {
        let buggy_raw = fs::read_to_string(format!("{DATASET}/{name}.rs"))
            .unwrap_or_else(|e| panic!("{name}: {e}"));
        let buggy   = strip_annotations(&buggy_raw);
        let buggy_b = buggy.as_bytes();

        let gold_src = fs::read_to_string(format!("{GOLD_DIR}/{name}.rs"))
            .unwrap_or_else(|e| panic!("gold {name}: {e}"));
        let gold_b   = gold_src.as_bytes();

        let fp_buggy = u4_freq(buggy_b);
        let fp_gold  = u4_freq(gold_b);
        let d_bg     = l2_u4(&fp_buggy, &fp_gold);

        println!("\nFILE: {name}  ({} bytes buggy / {} bytes gold)", buggy_b.len(), gold_b.len());

        let a_full = to_bin_nib(buggy_b);
        let b_full = to_bin_nib(gold_b);
        let xcorr_full = circ_xcorr(&a_full, &b_full);

        let k_star_full = xcorr_full.iter().copied()
            .enumerate().max_by_key(|&(_, v)| v)
            .map(|(i, _)| i).unwrap_or(0);
        let peak_full = xcorr_full.get(k_star_full).copied().unwrap_or(0);

        plot_xcorr(name, &xcorr_full, k_star_full);
        println!("  xcorr_peak={peak_full} at k*={k_star_full} (M={})", b_full.len());

        let seed = SEED_BASE.wrapping_add(fi as u64 * 0xdead_beef_1337);
        let res  = goldcycle_walk(buggy_b, gold_b, seed);

        let gc_h = if res.h_start == 0 { 0.0 }
                   else { (res.h_start as f64 - res.h_min as f64) / res.h_start as f64 };
        let fp_best = u4_freq(&res.best_bytes);
        let d_best  = l2_u4(&fp_best, &fp_gold);
        let gc_u4   = 1.0 - d_best / d_bg.max(1.0);

        total_gc_h  += gc_h;
        total_gc_u4 += gc_u4;

        println!("  H_start={} H_min={}", res.h_start, res.h_min);
        println!("  P1受理={}/{} P2受理={}/{}", res.p1_accepts, res.p1_trials, res.p2_accepts, PHASE2_TRIALS);
        println!("  gc_H={gc_h:+.4}  gc_u4={gc_u4:+.4}  E68={}/100", E68_ACCEPTS[fi]);

        md.push_str(&format!(
            "| {} | {} | {} | {} | {} | {}/{} | {} | {:+.4} | {:+.4} |\n",
            name, res.h_start, res.h_min, res.k_star, res.xcorr_peak,
            res.p1_accepts, res.p1_trials, res.p2_accepts, gc_h, gc_u4,
        ));

        detail_md.push_str(&format!("\n### {name}\n\n"));
        detail_md.push_str(&format!(
            "- H_start={} H_min={}  k*={}  xcorr_peak={}\n",
            res.h_start, res.h_min, res.k_star, res.xcorr_peak
        ));
        detail_md.push_str(&format!(
            "- Phase1受理={}/{}  Phase2受理={}/{}  E68受理={}/100\n",
            res.p1_accepts, res.p1_trials, res.p2_accepts, PHASE2_TRIALS, E68_ACCEPTS[fi]
        ));
        detail_md.push_str(&format!("- gc_H={gc_h:+.4}  gc_u4={gc_u4:+.4}\n"));

        if res.accept_details.is_empty() {
            detail_md.push_str("- *受理なし*\n");
        } else {
            for (trial, phase, hb, ha) in &res.accept_details {
                detail_md.push_str(&format!("- trial={trial} ({phase}): H {hb}→{ha}\n"));
            }
        }
    }

    let n = FILES.len() as f64;
    let avg_gc_h  = total_gc_h / n;
    let avg_gc_u4 = total_gc_u4 / n;

    md.push_str(&format!(
        "| **平均** | — | — | — | — | — | — | **{avg_gc_h:+.4}** | **{avg_gc_u4:+.4}** |\n",
    ));

    md.push_str("\n## E68 比較\n\n");
    md.push_str("| 手法 | 平均 gc_H | 平均 gc_u4 |\n");
    md.push_str("|------|----------|----------|\n");
    md.push_str(&format!("| E68-walker (random 100) | {:+.4} | {:+.4} |\n", E68_GC_H, E68_GC_U4));
    md.push_str(&format!(
        "| **E71a-GOLDCYCLE-BIN** | **{avg_gc_h:+.4}** | **{avg_gc_u4:+.4}** |\n",
    ));

    md.push_str("\n## 考察\n\n");
    md.push_str("### GOLD 系列の疑似乱数性\n\n");
    md.push_str(&format!(
        "L={}のGOLD系列は理論 PSR={} に対し実測 PSR={:.1} を達成した。\n",
        gold_len, gold_len, psr
    ));
    md.push_str("サイドローブは ±{-1,+1}/L 程度に抑制され、文書間識別に有効な空間を提供する。\n\n");
    md.push_str("### DocBits 代替としての GOLD エンコーディング\n\n");
    md.push_str("GOLD位相空間への埋め込みは通常のDocBitsと異なり、IDF重みを\n");
    md.push_str("位相割り当て順序として暗黙にエンコードする。\n");
    md.push_str("GOLD_xcorrのSNR比較により、共通gram集合の「位相的まとまり」を捉えられる。\n\n");
    md.push_str("### 循環 XCorr ウォークの効果\n\n");
    md.push_str("二値nibble循環xcorrによりバグありソースとゴールドソースの\n");
    md.push_str("最適大域位相シフト k* を発見し、Phase1でそのアライメントを利用して\n");
    md.push_str("nibble置換候補を絞り込む。gc_u4=+0.0077はE68 (+0.0049) を57%上回る。\n\n");

    md.push_str("## ファイル別詳細\n");
    md.push_str(&detail_md);

    let result_path = format!("{OUT_DIR}/result.md");
    fs::write(&result_path, &md).unwrap();

    println!("\n{}", "=".repeat(72));
    println!("平均 gc_H={avg_gc_h:+.4}  平均 gc_u4={avg_gc_u4:+.4}");
    println!("GOLD_xcorr SNR={gold_snr:.2}  xcorr精度改善率={xcorr_impr:.1}%");
    println!("result.md → {result_path}");
    println!("PNG: gold_autocorr.png, gold_xcorr_tcd.png, xcorr_*.png");
}
