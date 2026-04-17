/// E71b-GOLDCYCLE-NIB: nibble 値 GOLD 系列 循環 XCorr nibble ウォーク
///
/// 共通骨格は `bitrag_core::gold_cycle` に抽出済み (function/parameter 分離)。
/// 本ファイルは E71b 固有の parameter (NibField + 出力) のみを保持する。

use bitrag_core::gold_cycle::{
    self as gc,
    NibField, WalkConfig,
    circ_xcorr_nib, l2_u4, strip_annotations, to_nib_seq, u4_freq,
};
use bitrag_core::gold_cycle::plot::plot_xcorr_i64;
use plotters::style::GREEN;
use std::fs;

const DATASET:  &str = "artifacts/bitrag/experiment-38/rust_ui_dataset";
const GOLD_DIR: &str = "artifacts/bitrag/experiment-59/gold";
const OUT_DIR:  &str = "artifacts/bitrag/experiment-71b/results";
const TMP_RS:   &str = "/tmp/e71b_probe.rs";

const FILES: &[&str] = &[
    "type-ascription",
    "type-check-defaults",
    "type-unsatisfiable",
    "typeid-consistency",
    "verbose",
];

const WALK_CFG_BASE: WalkConfig = WalkConfig {
    top_k_shifts: 3,
    cands_per_shift: 20,
    phase2_trials: 40,
    seed: 0,
};
const SEED_BASE: u64 = 0x0071_b000_cafe_babe;

const E68_ACCEPTS: &[usize] = &[0, 2, 0, 1, 0];
const E68_GC_H:  f64 = 0.2714;
const E68_GC_U4: f64 = 0.0049;

const E71A_GC_H:  f64 = 0.2714;
const E71A_GC_U4: f64 = 0.0077;

fn main() {
    fs::create_dir_all(OUT_DIR).unwrap();

    println!("E71b-GOLDCYCLE-NIB: nibble 値 GOLD 系列 循環 XCorr nibble ウォーク");
    println!(
        "TOP_K_SHIFTS={}  CANDS_PER_SHIFT={}  PHASE2={}",
        WALK_CFG_BASE.top_k_shifts, WALK_CFG_BASE.cands_per_shift, WALK_CFG_BASE.phase2_trials
    );
    println!("固定シード: 0x{SEED_BASE:016x}");
    println!("{}", "=".repeat(72));

    let mut md = String::new();
    md.push_str("# E71b-GOLDCYCLE-NIB 結果\n\n");
    md.push_str(&format!(
        "**TOP_K_SHIFTS**: {}  **CANDS_PER_SHIFT**: {}  **PHASE2**: {}\n\n",
        WALK_CFG_BASE.top_k_shifts, WALK_CFG_BASE.cands_per_shift, WALK_CFG_BASE.phase2_trials
    ));
    md.push_str("## 結果サマリ\n\n");
    md.push_str(&format!(
        "| ファイル | H_start | H_min | k* | xcorr_peak | P1受理/P1試行 | P2受理/{} | gc_H | gc_u4 |\n",
        WALK_CFG_BASE.phase2_trials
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
        let gold_b = gold_src.as_bytes();

        let fp_buggy = u4_freq(buggy_b);
        let fp_gold  = u4_freq(gold_b);
        let d_bg     = l2_u4(&fp_buggy, &fp_gold);

        println!("\nFILE: {name}  ({} bytes / {} gold bytes)", buggy_b.len(), gold_b.len());

        let a_full = to_nib_seq(buggy_b);
        let b_full = to_nib_seq(gold_b);
        let xcorr_full = circ_xcorr_nib(&a_full, &b_full);
        let k_star_full = xcorr_full.iter().copied()
            .enumerate().max_by_key(|&(_, v)| v)
            .map(|(i, _)| i).unwrap_or(0);
        let peak_full = xcorr_full.get(k_star_full).copied().unwrap_or(0);

        plot_xcorr_i64(&format!("{OUT_DIR}/xcorr_nib_{name}.png"), &xcorr_full, k_star_full, &GREEN);
        println!("  xcorr_peak={peak_full} at k*={k_star_full} (M={})", b_full.len());

        let mut cfg = WALK_CFG_BASE;
        cfg.seed = SEED_BASE.wrapping_add(fi as u64 * 0xdead_beef_1337);
        let res = gc::goldcycle_walk::<NibField>(buggy_b, gold_b, &cfg, TMP_RS);

        let gc_h = if res.h_start == 0 { 0.0 }
                   else { (res.h_start as f64 - res.h_min as f64) / res.h_start as f64 };
        let fp_best = u4_freq(&res.best_bytes);
        let d_best  = l2_u4(&fp_best, &fp_gold);
        let gc_u4   = 1.0 - d_best / d_bg.max(1.0);

        total_gc_h  += gc_h;
        total_gc_u4 += gc_u4;

        println!("  H_start={} H_min={}", res.h_start, res.h_min);
        println!("  P1受理={}/{} P2受理={}/{}",
                 res.p1_accepts, res.p1_trials, res.p2_accepts, WALK_CFG_BASE.phase2_trials);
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
            res.p1_accepts, res.p1_trials, res.p2_accepts,
            WALK_CFG_BASE.phase2_trials, E68_ACCEPTS[fi]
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
    md.push_str(&format!(
        "| **平均** | — | — | — | — | — | — | **{:+.4}** | **{:+.4}** |\n",
        total_gc_h / n, total_gc_u4 / n
    ));

    md.push_str("\n## E68 / E71a 比較\n\n");
    md.push_str("| 手法 | 平均 gc_H | 平均 gc_u4 |\n");
    md.push_str("|------|----------|----------|\n");
    md.push_str(&format!("| E68-walker (random 100) | {:+.4} | {:+.4} |\n", E68_GC_H, E68_GC_U4));
    md.push_str(&format!("| E71a-GOLDCYCLE-BIN | {:+.4} | {:+.4} |\n", E71A_GC_H, E71A_GC_U4));
    md.push_str(&format!(
        "| **E71b-GOLDCYCLE-NIB** | **{:+.4}** | **{:+.4}** |\n",
        total_gc_h / n, total_gc_u4 / n
    ));

    md.push_str("\n## 考察\n\n");
    md.push_str("### 二値 vs nibble 循環 XCorr の比較\n\n");
    md.push_str("E71a (二値) では nibble ≥ 8 の符号のみを使うのに対し、\n");
    md.push_str("E71b (nibble) では 0-15 の値域全体を使う。\n");
    md.push_str("nibble xcorr は `|diff| 降順` ソートで差異の大きな nibble を優先し、\n");
    md.push_str("より積極的な変換を試みる。gc_H が高い場合、nibble 粒度の\n");
    md.push_str("アライメントが oracle を通過しやすい変換を同定していることになる。\n\n");

    md.push_str("## ファイル別詳細\n");
    md.push_str(&detail_md);

    let result_path = format!("{OUT_DIR}/result.md");
    fs::write(&result_path, &md).unwrap();
    println!("\n{}", "=".repeat(72));
    println!("平均 gc_H={:+.4}  平均 gc_u4={:+.4}", total_gc_h / n, total_gc_u4 / n);
    println!("✓ result.md         → {result_path}");
    println!("✓ xcorr_nib_*.png   → {OUT_DIR}/");
}
