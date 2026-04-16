/// E71a-GOLDCYCLE-BIN: 二値 GOLD 系列 循環 XCorr nibble ウォーク
///
/// nibble 列を二値 {-1, +1} に符号化し、buggy ↔ gold 間の
/// 循環クロス相関 (circ_xcorr) を計算する。
///
/// circ_xcorr[k] = Σ_{i=0}^{N-1} a[i] · b[(i+k) mod M]
///   a = buggy 二値 nibble 列 (N = 2 * buggy_len bytes)
///   b = gold  二値 nibble 列 (M = 2 * gold_len  bytes)
///
/// 線形 xcorr との差: 端でビットが消えず全シフト対称。
/// k* = argmax circ_xcorr[k] がソース間の最良大域アライメントを示す。
/// k* での gold nibble 置換候補を greedy walk で試行する。
///
/// 出力:
///   results/xcorr_<name>.png  … 各ファイルの circ_xcorr プロット
///   results/result.md         … 数値結果
///
/// 実行: cargo run --release --bin goldcycle_bin \
///            --manifest-path artifacts/bitrag/experiment-71a/Cargo.toml

use plotters::prelude::*;
use std::fs;
use std::process::Command;

const DATASET:  &str = "artifacts/bitrag/experiment-38/rust_ui_dataset";
const GOLD_DIR: &str = "artifacts/bitrag/experiment-59/gold";
const OUT_DIR:  &str = "artifacts/bitrag/experiment-71a/results";
const TMP_RS:   &str = "/tmp/e71a_probe.rs";

const FILES: &[&str] = &[
    "type-ascription",
    "type-check-defaults",
    "type-unsatisfiable",
    "typeid-consistency",
    "verbose",
];

/// Phase1: 上位 K アライメントシフト (各シフトから nibble 置換候補を生成)
const TOP_K_SHIFTS: usize = 3;
/// 1シフトあたりの最大試行候補
const CANDS_PER_SHIFT: usize = 20;
/// Phase2: ランダム nibble 変換 (E68 比較基準)
const PHASE2_TRIALS: usize = 40;

const SEED_BASE: u64 = 0x0071_a000_cafe_babe;

/// E68 各ファイル受理数 (100試行)
const E68_ACCEPTS: &[usize] = &[0, 2, 0, 1, 0];
const E68_GC_H: f64 = 0.2714;
const E68_GC_U4: f64 = 0.0049;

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

/// バイト列 → 二値 nibble 列 (+1/-1)
/// nibble ≥ 8 → +1, nibble < 8 → -1
fn to_bin_nib(data: &[u8]) -> Vec<i32> {
    data.iter().flat_map(|&b| {
        let hi = if (b >> 4) >= 8 { 1i32 } else { -1i32 };
        let lo = if (b & 0x0f) >= 8 { 1i32 } else { -1i32 };
        [hi, lo]
    }).collect()
}

/// nibble インデックス → バイト変換
/// nib_idx: 0-based nibble 位置
/// nib_val: 新しい nibble 値 (0-15、二値 +1→8, -1→0 に変換)
fn bin_to_nib(sign: i32) -> u8 {
    if sign >= 0 { 0x8 } else { 0x0 }
}

/// nibble 位置 i のバイトを置換したソースを返す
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

// ── 循環クロス相関 ─────────────────────────────────────────────────────────────

/// circ_xcorr[k] = Σ_{i=0}^{N-1} a[i] · b[(i+k) mod M]
/// 戻り値: k = 0..M のすべての xcorr 値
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

/// xcorr ベクトルの上位 K インデックスを返す (降順)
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
    h_start:       u32,
    h_min:         u32,
    p1_accepts:    usize,
    p2_accepts:    usize,
    p1_trials:     usize,
    best_bytes:    Vec<u8>,
    xcorr_peak:    i64,
    k_star:        usize,
    accept_details: Vec<(usize, String, u32, u32)>, // (trial, phase, H_before, H_after)
}

fn goldcycle_walk(
    buggy:  &[u8],
    gold:   &[u8],
    seed:   u64,
) -> WalkResult {
    let a = to_bin_nib(buggy);
    let b = to_bin_nib(gold);

    // 循環クロス相関
    let xcorr = circ_xcorr(&a, &b);
    let k_star  = xcorr.iter().copied()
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

    // ── Phase 1: 循環アライメント誘導 ─────────────────────────────────────

    'phase1: for k in &top_shifts {
        let k = *k;
        let m = b.len();

        // k アライメントでの差異 nibble 候補 (buggy != gold_aligned)
        let mut cands: Vec<(usize, u8)> = Vec::new();
        for i in 0..a.len() {
            let gold_sign = b[(i + k) % m];
            let gold_nib  = bin_to_nib(gold_sign);
            let buggy_nib = if i % 2 == 0 {
                cur[i / 2] >> 4
            } else {
                cur[i / 2] & 0x0f
            };
            if gold_nib != buggy_nib {
                cands.push((i, gold_nib));
            }
        }
        // 順番は先頭から (nibble 位置昇順)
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

    // ── Phase 2: ランダム nibble 変換 ────────────────────────────────────────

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
    let _ = cur_err; // suppress unused warning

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
        .margin(10)
        .x_label_area_size(0)
        .y_label_area_size(0)
        .build_cartesian_2d(0.0..x_max, (y_min - y_pad)..(y_max + y_pad))
        .unwrap();

    chart.configure_mesh().disable_mesh().draw().unwrap();

    // xcorr 曲線
    chart.draw_series(LineSeries::new(
        xcorr.iter().enumerate().map(|(i, &v)| (i as f64, v as f64)),
        &BLUE,
    )).unwrap();

    // ピーク点
    if k_star < xcorr.len() {
        chart.draw_series(std::iter::once(Circle::new(
            (k_star as f64, xcorr[k_star] as f64),
            5,
            RED.filled(),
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

    println!("E71a-GOLDCYCLE-BIN: 二値 GOLD 系列 循環 XCorr nibble ウォーク");
    println!("TOP_K_SHIFTS={TOP_K_SHIFTS}  CANDS_PER_SHIFT={CANDS_PER_SHIFT}  PHASE2={PHASE2_TRIALS}");
    println!("固定シード: 0x{SEED_BASE:016x}");
    println!("{}", "=".repeat(72));

    let mut md = String::new();
    md.push_str("# E71a-GOLDCYCLE-BIN 結果\n\n");
    md.push_str(&format!("**TOP_K_SHIFTS**: {TOP_K_SHIFTS}  **CANDS_PER_SHIFT**: {CANDS_PER_SHIFT}  **PHASE2**: {PHASE2_TRIALS}\n\n"));
    md.push_str("## 結果サマリ\n\n");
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
        let buggy     = strip_annotations(&buggy_raw);
        let buggy_b   = buggy.as_bytes();

        let gold_src  = fs::read_to_string(format!("{GOLD_DIR}/{name}.rs"))
            .unwrap_or_else(|e| panic!("gold {name}: {e}"));
        let gold_b    = gold_src.as_bytes();

        let fp_buggy  = u4_freq(buggy_b);
        let fp_gold   = u4_freq(gold_b);
        let d_bg      = l2_u4(&fp_buggy, &fp_gold);

        println!("\nFILE: {name}  ({} bytes buggy / {} bytes gold)", buggy_b.len(), gold_b.len());

        // 循環 xcorr 計算 (プロット用)
        let a_full = to_bin_nib(buggy_b);
        let b_full = to_bin_nib(gold_b);
        let xcorr_full = circ_xcorr(&a_full, &b_full);

        let k_star_full = xcorr_full.iter().copied()
            .enumerate().max_by_key(|&(_, v)| v)
            .map(|(i, _)| i).unwrap_or(0);
        let peak_full = xcorr_full.get(k_star_full).copied().unwrap_or(0);

        // グラフ出力
        plot_xcorr(name, &xcorr_full, k_star_full);
        println!("  xcorr_peak={peak_full} at k*={k_star_full} (M={})", b_full.len());

        // ウォーク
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
            res.p1_accepts, res.p1_trials,
            res.p2_accepts, gc_h, gc_u4,
        ));

        // 詳細
        detail_md.push_str(&format!("\n### {name}\n\n"));
        detail_md.push_str(&format!(
            "- H_start={} H_min={}  k*={}  xcorr_peak={}\n",
            res.h_start, res.h_min, res.k_star, res.xcorr_peak
        ));
        detail_md.push_str(&format!(
            "- Phase1受理={}/{}  Phase2受理={}/{}  E68受理={}/100\n",
            res.p1_accepts, res.p1_trials, res.p2_accepts, PHASE2_TRIALS, E68_ACCEPTS[fi]
        ));
        detail_md.push_str(&format!(
            "- gc_H={gc_h:+.4}  gc_u4={gc_u4:+.4}\n"
        ));

        if res.accept_details.is_empty() {
            detail_md.push_str("- *受理なし*\n");
        } else {
            for (trial, phase, hb, ha) in &res.accept_details {
                detail_md.push_str(&format!("- trial={trial} ({phase}): H {hb}→{ha}\n"));
            }
        }
    }

    let n = FILES.len() as f64;
    md.push_str(&format!(
        "| **平均** | — | — | — | — | — | — | **{:+.4}** | **{:+.4}** |\n",
        total_gc_h / n, total_gc_u4 / n
    ));

    md.push_str("\n## E68 比較\n\n");
    md.push_str("| 手法 | 平均 gc_H | 平均 gc_u4 |\n");
    md.push_str("|------|----------|----------|\n");
    md.push_str(&format!("| E68-walker (random 100) | {:+.4} | {:+.4} |\n", E68_GC_H, E68_GC_U4));
    md.push_str(&format!(
        "| **E71a-GOLDCYCLE-BIN** | **{:+.4}** | **{:+.4}** |\n",
        total_gc_h / n, total_gc_u4 / n
    ));

    md.push_str("\n## 考察\n\n");
    md.push_str("### 循環 XCorr の意義\n\n");
    md.push_str("線形 xcorr では端でビットが消えるのに対し、循環 xcorr は\n");
    md.push_str("全シフト対称性を保ちソース間の大域的アライメントを発見できる。\n");
    md.push_str("k* はバグありソースとゴールドソースの最適大域位相シフトを示す。\n\n");
    md.push_str("### Phase1 誘導の効果\n\n");
    md.push_str("k* アライメントでの gold nibble 置換が oracle 受理された場合、\n");
    md.push_str("循環 XCorr が意味的に有効な nibble を同定できることを示す。\n\n");

    md.push_str("## ファイル別詳細\n");
    md.push_str(&detail_md);

    let result_path = format!("{OUT_DIR}/result.md");
    fs::write(&result_path, &md).unwrap();
    println!("\n{}", "=".repeat(72));
    println!("平均 gc_H={:+.4}  平均 gc_u4={:+.4}", total_gc_h / n, total_gc_u4 / n);
    println!("✓ result.md    → {result_path}");
    println!("✓ xcorr_*.png  → {OUT_DIR}/");
}
