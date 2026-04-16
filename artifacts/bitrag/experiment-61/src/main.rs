/// E61: 複式簿記的チャンキング — 挿入・削除の同時適用
///
/// hunk（連続した Delete/Insert のグループ）を1原子操作として適用し、
/// 単一操作方式(E59)と比較して単調率がどれだけ改善するかを計測する。
///
/// 出力: results/<file>_compare.png  results/summary.md

use plotters::prelude::*;
use std::collections::HashSet;
use std::fs;

// ────────────────────────────────────────────────────────────────────────────
// 定数
// ────────────────────────────────────────────────────────────────────────────
const DATASET:  &str = "artifacts/bitrag/experiment-38/rust_ui_dataset";
const GOLD_DIR: &str = "artifacts/bitrag/experiment-59/gold";
const OUT_DIR:  &str = "artifacts/bitrag/experiment-61/results";

const FILES: &[&str] = &[
    "type-ascription",
    "type-check-defaults",
    "type-unsatisfiable",
    "typeid-consistency",
    "verbose",
];

// ────────────────────────────────────────────────────────────────────────────
// アノテーション除去
// ────────────────────────────────────────────────────────────────────────────
fn strip_annotations(src: &str) -> String {
    src.lines()
        .filter(|l| {
            let t = l.trim();
            !t.starts_with("//@")
                && !t.starts_with("//~")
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

// ────────────────────────────────────────────────────────────────────────────
// LCS diff
// ────────────────────────────────────────────────────────────────────────────
#[derive(Debug, Clone)]
enum DiffOp {
    Keep(String),
    Delete(String),
    Insert(String),
}

fn lcs_diff(old: &[&str], new: &[&str]) -> Vec<DiffOp> {
    let m = old.len();
    let n = new.len();
    let mut dp = vec![vec![0usize; n + 1]; m + 1];
    for i in (0..m).rev() {
        for j in (0..n).rev() {
            dp[i][j] = if old[i] == new[j] {
                dp[i+1][j+1] + 1
            } else {
                dp[i+1][j].max(dp[i][j+1])
            };
        }
    }
    let mut ops = Vec::new();
    let (mut i, mut j) = (0, 0);
    while i < m || j < n {
        if i < m && j < n && old[i] == new[j] {
            ops.push(DiffOp::Keep(old[i].to_string()));
            i += 1; j += 1;
        } else if j < n && (i >= m || dp[i][j+1] >= dp[i+1][j]) {
            ops.push(DiffOp::Insert(new[j].to_string()));
            j += 1;
        } else {
            ops.push(DiffOp::Delete(old[i].to_string()));
            i += 1;
        }
    }
    ops
}

// ────────────────────────────────────────────────────────────────────────────
// Hunk 化: 連続する非Keep操作を1グループに束ねる
// 返り値: 各 hunk が含む op インデックスのリスト
// ────────────────────────────────────────────────────────────────────────────
fn group_hunks(ops: &[DiffOp]) -> Vec<Vec<usize>> {
    let mut hunks: Vec<Vec<usize>> = Vec::new();
    let mut current: Vec<usize> = Vec::new();
    for (i, op) in ops.iter().enumerate() {
        match op {
            DiffOp::Keep(_) => {
                if !current.is_empty() {
                    hunks.push(current.clone());
                    current.clear();
                }
            }
            DiffOp::Delete(_) | DiffOp::Insert(_) => {
                current.push(i);
            }
        }
    }
    if !current.is_empty() { hunks.push(current); }
    hunks
}

// ────────────────────────────────────────────────────────────────────────────
// 状態生成: 適用済み op インデックス集合から現在のコードを再構成
// ────────────────────────────────────────────────────────────────────────────
fn state_from_applied(ops: &[DiffOp], applied: &HashSet<usize>) -> String {
    ops.iter().enumerate().filter_map(|(idx, op)| {
        match op {
            DiffOp::Keep(l)   => Some(l.as_str()),
            DiffOp::Insert(l) => if applied.contains(&idx) { Some(l.as_str()) } else { None },
            DiffOp::Delete(_) => if applied.contains(&idx) { None }
                                 else { if let DiffOp::Delete(l) = op { Some(l.as_str()) } else { None } },
        }
    }).collect::<Vec<_>>().join("\n")
}

/// 単一操作方式 (E59) の状態列を返す
fn single_op_states(ops: &[DiffOp]) -> Vec<String> {
    let changes: Vec<usize> = ops.iter().enumerate()
        .filter(|(_, op)| !matches!(op, DiffOp::Keep(_)))
        .map(|(i, _)| i)
        .collect();

    let mut states = Vec::with_capacity(changes.len() + 1);
    for step in 0..=changes.len() {
        let applied: HashSet<usize> = changes[..step].iter().cloned().collect();
        states.push(state_from_applied(ops, &applied));
    }
    states
}

/// hunk-atomic 方式 (E61) の状態列を返す
fn hunk_atomic_states(ops: &[DiffOp]) -> Vec<String> {
    let hunks = group_hunks(ops);
    let mut states = Vec::with_capacity(hunks.len() + 1);
    let mut applied: HashSet<usize> = HashSet::new();

    // step 0: buggy のまま
    states.push(state_from_applied(ops, &applied));

    for hunk in &hunks {
        // hunk 内の全 op を同時適用
        for &idx in hunk {
            applied.insert(idx);
        }
        states.push(state_from_applied(ops, &applied));
    }
    states
}

// ────────────────────────────────────────────────────────────────────────────
// u8 距離
// ────────────────────────────────────────────────────────────────────────────
fn u8_hist(code: &str) -> [i64; 256] {
    let mut h = [0i64; 256];
    for b in code.bytes() { h[b as usize] += 1; }
    h
}
fn l2_256(a: &[i64; 256], b: &[i64; 256]) -> f64 {
    a.iter().zip(b.iter()).map(|(x,y)| (*x-*y).pow(2) as f64).sum::<f64>().sqrt()
}

// ────────────────────────────────────────────────────────────────────────────
// 単調率
// ────────────────────────────────────────────────────────────────────────────
fn monotonicity_ratio(vals: &[f64]) -> f64 {
    if vals.len() < 2 { return 1.0; }
    let dec = vals.windows(2).filter(|w| w[1] <= w[0]).count();
    dec as f64 / (vals.len() - 1) as f64
}

/// 非単調ステップ数
fn nonmonotone_count(vals: &[f64]) -> usize {
    vals.windows(2).filter(|w| w[1] > w[0]).count()
}

// ────────────────────────────────────────────────────────────────────────────
// Plotters: 2方式の距離軌跡を比較（フォントなし）
// ────────────────────────────────────────────────────────────────────────────
fn plot_compare(
    filename: &str,
    single_dists: &[f64],
    hunk_dists:   &[f64],
) -> Result<(), Box<dyn std::error::Error>> {
    let out_path = format!("{OUT_DIR}/{filename}_compare.png");
    let (w, h) = (900u32, 440u32);
    let margin = 45u32;
    let plot_w = w - margin * 2;
    let plot_h = h - margin * 2;

    let root = BitMapBackend::new(&out_path, (w, h)).into_drawing_area();
    root.fill(&WHITE)?;

    let all_vals: Vec<f64> = single_dists.iter().chain(hunk_dists.iter()).cloned().collect();
    let max_y = all_vals.iter().cloned().fold(1.0f64, f64::max) * 1.1;

    // 座標変換: hunk 方式は X をスケーリングして 0..1 区間に正規化
    let n_single = single_dists.len();
    let n_hunk   = hunk_dists.len();

    let to_single_px = |step: usize, val: f64| -> (i32, i32) {
        let x = margin as i32 + (step as f64 / (n_single.max(2) - 1) as f64 * plot_w as f64) as i32;
        let y = (margin + plot_h) as i32 - (val / max_y * plot_h as f64) as i32;
        (x, y)
    };
    let to_hunk_px = |step: usize, val: f64| -> (i32, i32) {
        let x = margin as i32 + (step as f64 / (n_hunk.max(2) - 1) as f64 * plot_w as f64) as i32;
        let y = (margin + plot_h) as i32 - (val / max_y * plot_h as f64) as i32;
        (x, y)
    };

    // 軸
    root.draw(&PathElement::new(
        vec![(margin as i32, margin as i32), (margin as i32, (margin + plot_h) as i32)],
        BLACK,
    ))?;
    root.draw(&PathElement::new(
        vec![(margin as i32, (margin + plot_h) as i32), ((margin + plot_w) as i32, (margin + plot_h) as i32)],
        BLACK,
    ))?;

    // 非単調点の背景: single-op 方式 (薄赤)
    for i in 0..n_single - 1 {
        if single_dists[i+1] > single_dists[i] {
            let (x0, _) = to_single_px(i, 0.0);
            let (x1, _) = to_single_px(i+1, 0.0);
            root.draw(&Rectangle::new(
                [(x0, margin as i32), (x1, (margin + plot_h) as i32)],
                RGBAColor(255, 0, 0, 0.10).filled(),
            ))?;
        }
    }

    // single-op 軌跡 (赤)
    for i in 0..n_single - 1 {
        let (x0, y0) = to_single_px(i,   single_dists[i]);
        let (x1, y1) = to_single_px(i+1, single_dists[i+1]);
        root.draw(&PathElement::new(vec![(x0,y0),(x1,y1)], RED.stroke_width(1)))?;
    }
    // 非単調点に小さい赤丸
    for i in 0..n_single - 1 {
        if single_dists[i+1] > single_dists[i] {
            let (cx, cy) = to_single_px(i, single_dists[i]);
            root.draw(&Circle::new((cx, cy), 3, RED.filled()))?;
        }
    }

    // hunk-atomic 軌跡 (青, 太め)
    for i in 0..n_hunk - 1 {
        let (x0, y0) = to_hunk_px(i,   hunk_dists[i]);
        let (x1, y1) = to_hunk_px(i+1, hunk_dists[i+1]);
        root.draw(&PathElement::new(vec![(x0,y0),(x1,y1)], BLUE.stroke_width(3)))?;
    }
    // 非単調点に青丸
    for i in 0..n_hunk - 1 {
        if hunk_dists[i+1] > hunk_dists[i] {
            let (cx, cy) = to_hunk_px(i, hunk_dists[i]);
            root.draw(&Circle::new((cx, cy), 6, BLUE.filled()))?;
        }
    }

    root.present()?;
    println!("  → {out_path}");
    Ok(())
}

// ────────────────────────────────────────────────────────────────────────────
// メイン
// ────────────────────────────────────────────────────────────────────────────
fn main() {
    fs::create_dir_all(OUT_DIR).unwrap();

    // (file, n_changes, single_mono, hunk_mono, n_hunks,
    //  single_nm, hunk_nm, hunk_sizes_summary)
    struct Row {
        name:       String,
        n_changes:  usize,
        n_hunks:    usize,
        single_mono: f64,
        hunk_mono:   f64,
        single_nm:   usize,
        hunk_nm:     usize,
        avg_hunk_sz: f64,
    }
    let mut rows: Vec<Row> = Vec::new();

    for &name in FILES {
        println!("\n{}", "=".repeat(60));
        println!("FILE: {name}");
        println!("{}", "=".repeat(60));

        let buggy_raw = fs::read_to_string(format!("{DATASET}/{name}.rs")).unwrap_or_default();
        let buggy = strip_annotations(&buggy_raw);
        let gold  = fs::read_to_string(format!("{GOLD_DIR}/{name}.rs")).unwrap_or_default();

        let buggy_lines: Vec<&str> = buggy.lines().collect();
        let gold_lines:  Vec<&str> = gold.lines().collect();
        let ops = lcs_diff(&buggy_lines, &gold_lines);

        // hunk 構造
        let hunks = group_hunks(&ops);
        let n_changes = ops.iter().filter(|op| !matches!(op, DiffOp::Keep(_))).count();
        let n_hunks   = hunks.len();
        let avg_hunk_sz = if n_hunks > 0 { n_changes as f64 / n_hunks as f64 } else { 0.0 };

        println!("  変更操作数: {n_changes}");
        println!("  hunk 数:    {n_hunks}  (平均 {avg_hunk_sz:.1} ops/hunk)");
        for (h, hunk) in hunks.iter().enumerate() {
            let n_del = hunk.iter().filter(|&&i| matches!(&ops[i], DiffOp::Delete(_))).count();
            let n_ins = hunk.iter().filter(|&&i| matches!(&ops[i], DiffOp::Insert(_))).count();
            println!("    hunk {:>2}: -{n_del}行 +{n_ins}行", h+1);
        }

        // 距離軌跡
        let gold_u8 = u8_hist(&gold);

        let single_states = single_op_states(&ops);
        let single_dists: Vec<f64> = single_states.iter()
            .map(|s| l2_256(&u8_hist(s), &gold_u8))
            .collect();

        let hunk_states = hunk_atomic_states(&ops);
        let hunk_dists: Vec<f64> = hunk_states.iter()
            .map(|s| l2_256(&u8_hist(s), &gold_u8))
            .collect();

        let single_mono = monotonicity_ratio(&single_dists);
        let hunk_mono   = monotonicity_ratio(&hunk_dists);
        let single_nm   = nonmonotone_count(&single_dists);
        let hunk_nm     = nonmonotone_count(&hunk_dists);

        println!("\n  【単一操作方式 (E59)】");
        println!("    状態数: {}  単調率: {:.2}  非単調点: {}", single_states.len(), single_mono, single_nm);
        for (i, &d) in single_dists.iter().enumerate() {
            let marker = if i > 0 && d > single_dists[i-1] { " ↑" } else { "" };
            println!("    step {:>3}: d={:>8.1}{marker}", i, d);
        }

        println!("\n  【hunk-atomic方式 (E61)】");
        println!("    状態数: {}  単調率: {:.2}  非単調点: {}", hunk_states.len(), hunk_mono, hunk_nm);
        for (i, &d) in hunk_dists.iter().enumerate() {
            let marker = if i > 0 && d > hunk_dists[i-1] { " ↑ 非単調" } else { "" };
            println!("    hunk {:>2}: d={:>8.1}{marker}", i, d);
        }

        let improvement = hunk_mono - single_mono;
        println!("\n  単調率改善: {:.2} → {:.2}  (+{:.2})",
            single_mono, hunk_mono, improvement);

        if let Err(e) = plot_compare(name, &single_dists, &hunk_dists) {
            eprintln!("  plot error: {e}");
        }

        rows.push(Row {
            name: name.to_string(),
            n_changes,
            n_hunks,
            single_mono,
            hunk_mono,
            single_nm,
            hunk_nm,
            avg_hunk_sz,
        });
    }

    // ── summary.md ─────────────────────────────────────────────────────────
    let mut md = String::new();
    md.push_str("# E61 サマリー: 複式簿記的チャンキングの効果\n\n");
    md.push_str("## 単調率 before/after\n\n");
    md.push_str("| ファイル | 変更数 | hunk数 | 平均hunk | single単調率(E59) | hunk単調率(E61) | 改善 | 残存非単調数 |\n");
    md.push_str("|---------|--------|--------|---------|-----------------|----------------|------|------------|\n");
    for r in &rows {
        let imp = r.hunk_mono - r.single_mono;
        let imp_str = if imp > 0.0 { format!("+{:.2}", imp) } else { format!("{:.2}", imp) };
        md.push_str(&format!(
            "| {} | {} | {} | {:.1} | {:.2} | {:.2} | {} | {}/{} |\n",
            r.name, r.n_changes, r.n_hunks, r.avg_hunk_sz,
            r.single_mono, r.hunk_mono, imp_str,
            r.hunk_nm, r.n_hunks,
        ));
    }
    md.push_str("\n## 解釈\n\n");
    md.push_str("- **単調率 1.0** = hunk-atomic 方式で完全単調 → LLM-less 勾配降下到達可能\n");
    md.push_str("- **hunk 数** = 実質的な「意思決定ステップ数」: 意味的な変更単位の数\n");
    md.push_str("- **残存非単調数 > 0** = hunk 単位でも局所最適が残る → さらなる評価関数改善が必要\n");
    md.push_str("\n## 各ファイルの hunk 構造\n\n");

    for r in &rows {
        md.push_str(&format!(
            "- **{}**: {} 変更 → {} hunk (平均 {:.1} ops/hunk)\n",
            r.name, r.n_changes, r.n_hunks, r.avg_hunk_sz
        ));
    }

    let sum_path = format!("{OUT_DIR}/summary.md");
    fs::write(&sum_path, &md).unwrap();
    println!("\n✓ summary → {sum_path}");
    println!("✓ E61 完了");
}
