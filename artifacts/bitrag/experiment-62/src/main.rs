/// E62: スーパーハンク — 非単調 hunk の隣接マージによる完全単調化
///
/// E61 の残存 3 非単調点（孤立 hunk）を、隣接 hunk とのグリーディーマージで解消する。
/// 出力: results/<file>_superhunk.png  results/summary.md

use plotters::prelude::*;
use std::collections::HashSet;
use std::fs;

// ────────────────────────────────────────────────────────────────────────────
// 定数
// ────────────────────────────────────────────────────────────────────────────
const DATASET:  &str = "artifacts/bitrag/experiment-38/rust_ui_dataset";
const GOLD_DIR: &str = "artifacts/bitrag/experiment-59/gold";
const OUT_DIR:  &str = "artifacts/bitrag/experiment-62/results";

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
// Hunk 化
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
            _ => { current.push(i); }
        }
    }
    if !current.is_empty() { hunks.push(current); }
    hunks
}

// ────────────────────────────────────────────────────────────────────────────
// 状態生成
// ────────────────────────────────────────────────────────────────────────────
fn state_from_applied(ops: &[DiffOp], applied: &HashSet<usize>) -> String {
    ops.iter().enumerate().filter_map(|(idx, op)| match op {
        DiffOp::Keep(l)   => Some(l.as_str()),
        DiffOp::Insert(l) => if applied.contains(&idx) { Some(l.as_str()) } else { None },
        DiffOp::Delete(l) => if applied.contains(&idx) { None } else { Some(l.as_str()) },
    }).collect::<Vec<_>>().join("\n")
}

/// hunk リストの各プレフィックスを適用した状態列を返す
fn states_from_hunks(ops: &[DiffOp], hunks: &[Vec<usize>]) -> Vec<String> {
    let mut states = Vec::with_capacity(hunks.len() + 1);
    let mut applied: HashSet<usize> = HashSet::new();
    states.push(state_from_applied(ops, &applied));
    for hunk in hunks {
        for &idx in hunk { applied.insert(idx); }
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

fn dists(states: &[String], gold_u8: &[i64; 256]) -> Vec<f64> {
    states.iter().map(|s| l2_256(&u8_hist(s), gold_u8)).collect()
}

fn monotonicity_ratio(vals: &[f64]) -> f64 {
    if vals.len() < 2 { return 1.0; }
    let dec = vals.windows(2).filter(|w| w[1] <= w[0]).count();
    dec as f64 / (vals.len() - 1) as f64
}

fn nonmonotone_count(vals: &[f64]) -> usize {
    vals.windows(2).filter(|w| w[1] > w[0]).count()
}

// ────────────────────────────────────────────────────────────────────────────
// Super-hunk アルゴリズム
//
// 前向きグリーディー:
//   左から右に走査し、hunk[i] を適用した後に距離が増加するなら
//   hunk[i] と hunk[i+1] をマージして1つの super-hunk にする。
//   マージが発生した場合は先頭から再走査。
//   収束するまで繰り返す（最悪: 全 hunk が1つの super-hunk になる）。
// ────────────────────────────────────────────────────────────────────────────
fn super_hunk(
    ops: &[DiffOp],
    initial_hunks: Vec<Vec<usize>>,
    gold_u8: &[i64; 256],
) -> (Vec<Vec<usize>>, Vec<MergeRecord>) {
    let mut hunks = initial_hunks;
    let mut records: Vec<MergeRecord> = Vec::new();
    let mut pass = 0usize;

    loop {
        pass += 1;
        let states = states_from_hunks(ops, &hunks);
        let ds = dists(&states, gold_u8);

        // 前向きスキャンで最初の非単調ペアを探す
        let mut merge_at: Option<usize> = None;
        for i in 0..hunks.len().saturating_sub(1) {
            if ds[i+1] > ds[i] {
                merge_at = Some(i);
                break;
            }
        }

        match merge_at {
            None => break,   // 完全単調 → 終了
            Some(i) => {
                records.push(MergeRecord {
                    pass,
                    merged_at: i,
                    dist_before: ds[i],
                    dist_nonmono: ds[i+1],
                    n_hunks_before: hunks.len(),
                });
                // hunk[i] と hunk[i+1] をマージ
                let next = hunks.remove(i + 1);
                hunks[i].extend(next);
            }
        }

        // 安全ガード: hunks が 1 つになれば終了
        if hunks.len() <= 1 { break; }
    }

    (hunks, records)
}

struct MergeRecord {
    pass:          usize,
    merged_at:     usize,
    dist_before:   f64,
    dist_nonmono:  f64,
    n_hunks_before: usize,
}

// ────────────────────────────────────────────────────────────────────────────
// hunk 構造の文字列記述
// ────────────────────────────────────────────────────────────────────────────
fn hunk_desc(ops: &[DiffOp], hunk: &[usize]) -> String {
    let n_del = hunk.iter().filter(|&&i| matches!(&ops[i], DiffOp::Delete(_))).count();
    let n_ins = hunk.iter().filter(|&&i| matches!(&ops[i], DiffOp::Insert(_))).count();
    format!("-{}+{}", n_del, n_ins)
}

// ────────────────────────────────────────────────────────────────────────────
// Plotters: 3方式の距離軌跡比較（フォントなし）
//   単一op (赤・細), hunk-atomic (青・中), super-hunk (緑・太)
// ────────────────────────────────────────────────────────────────────────────
fn plot_three(
    filename:     &str,
    single_dists: &[f64],
    hunk_dists:   &[f64],
    super_dists:  &[f64],
) -> Result<(), Box<dyn std::error::Error>> {
    let out_path = format!("{OUT_DIR}/{filename}_superhunk.png");
    let (w, h) = (900u32, 460u32);
    let margin = 45u32;
    let plot_w = w - margin * 2;
    let plot_h = h - margin * 2;

    let root = BitMapBackend::new(&out_path, (w, h)).into_drawing_area();
    root.fill(&WHITE)?;

    let max_y = single_dists.iter().chain(hunk_dists.iter()).chain(super_dists.iter())
        .cloned().fold(1.0f64, f64::max) * 1.1;

    let make_px = |n: usize| move |step: usize, val: f64| -> (i32, i32) {
        let x = margin as i32 + (step as f64 / (n.max(2) - 1) as f64 * plot_w as f64) as i32;
        let y = (margin + plot_h) as i32 - (val / max_y * plot_h as f64) as i32;
        (x, y)
    };

    let to_s  = make_px(single_dists.len());
    let to_h  = make_px(hunk_dists.len());
    let to_sh = make_px(super_dists.len());

    // 軸
    root.draw(&PathElement::new(
        vec![(margin as i32, margin as i32), (margin as i32, (margin + plot_h) as i32)], BLACK))?;
    root.draw(&PathElement::new(
        vec![(margin as i32, (margin + plot_h) as i32), ((margin + plot_w) as i32, (margin + plot_h) as i32)], BLACK))?;

    // 非単調点背景 (super-hunk)
    for i in 0..super_dists.len().saturating_sub(1) {
        if super_dists[i+1] > super_dists[i] {
            let (x0, _) = to_sh(i, 0.0);
            let (x1, _) = to_sh(i+1, 0.0);
            root.draw(&Rectangle::new(
                [(x0, margin as i32), (x1, (margin+plot_h) as i32)],
                RGBAColor(255,0,0,0.15).filled()))?;
        }
    }

    // 単一op (赤・細)
    for i in 0..single_dists.len().saturating_sub(1) {
        let (x0,y0) = to_s(i, single_dists[i]);
        let (x1,y1) = to_s(i+1, single_dists[i+1]);
        root.draw(&PathElement::new(vec![(x0,y0),(x1,y1)], RED.stroke_width(1)))?;
    }

    // hunk-atomic (青・中)
    for i in 0..hunk_dists.len().saturating_sub(1) {
        let (x0,y0) = to_h(i, hunk_dists[i]);
        let (x1,y1) = to_h(i+1, hunk_dists[i+1]);
        root.draw(&PathElement::new(vec![(x0,y0),(x1,y1)], BLUE.stroke_width(2)))?;
    }

    // super-hunk (緑・太)
    for i in 0..super_dists.len().saturating_sub(1) {
        let (x0,y0) = to_sh(i, super_dists[i]);
        let (x1,y1) = to_sh(i+1, super_dists[i+1]);
        root.draw(&PathElement::new(vec![(x0,y0),(x1,y1)], GREEN.stroke_width(3)))?;
    }
    // super-hunk の各ステップに緑丸
    for i in 0..super_dists.len() {
        let (cx,cy) = to_sh(i, super_dists[i]);
        let color = if i > 0 && super_dists[i] > super_dists[i-1] { &RED } else { &GREEN };
        root.draw(&Circle::new((cx,cy), 5, color.filled()))?;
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

    struct Row {
        name:         String,
        n_changes:    usize,
        n_hunks:      usize,
        n_superhunks: usize,
        hunk_mono:    f64,
        super_mono:   f64,
        hunk_nm:      usize,
        super_nm:     usize,
        n_merges:     usize,
    }
    let mut rows: Vec<Row> = Vec::new();

    for &name in FILES {
        println!("\n{}", "=".repeat(62));
        println!("FILE: {name}");
        println!("{}", "=".repeat(62));

        let buggy_raw = fs::read_to_string(format!("{DATASET}/{name}.rs")).unwrap_or_default();
        let buggy = strip_annotations(&buggy_raw);
        let gold  = fs::read_to_string(format!("{GOLD_DIR}/{name}.rs")).unwrap_or_default();

        let buggy_lines: Vec<&str> = buggy.lines().collect();
        let gold_lines:  Vec<&str> = gold.lines().collect();
        let ops = lcs_diff(&buggy_lines, &gold_lines);
        let gold_u8 = u8_hist(&gold);

        // 初期 hunk 化
        let initial_hunks = group_hunks(&ops);
        let n_changes = ops.iter().filter(|op| !matches!(op, DiffOp::Keep(_))).count();
        let n_hunks   = initial_hunks.len();

        // E61 の hunk-atomic 距離軌跡
        let hunk_states = states_from_hunks(&ops, &initial_hunks);
        let hunk_dists  = dists(&hunk_states, &gold_u8);
        let hunk_mono   = monotonicity_ratio(&hunk_dists);
        let hunk_nm     = nonmonotone_count(&hunk_dists);

        // super-hunk 化
        let (super_hunks, merge_records) = super_hunk(&ops, initial_hunks.clone(), &gold_u8);
        let n_superhunks = super_hunks.len();
        let n_merges     = merge_records.len();

        // super-hunk 距離軌跡
        let super_states = states_from_hunks(&ops, &super_hunks);
        let super_dists  = dists(&super_states, &gold_u8);
        let super_mono   = monotonicity_ratio(&super_dists);
        let super_nm     = nonmonotone_count(&super_dists);

        // 単一op 距離軌跡（グラフ比較用）
        let single_hunks: Vec<Vec<usize>> = ops.iter().enumerate()
            .filter(|(_, op)| !matches!(op, DiffOp::Keep(_)))
            .map(|(i, _)| vec![i])
            .collect();
        let single_states = states_from_hunks(&ops, &single_hunks);
        let single_dists  = dists(&single_states, &gold_u8);

        // マージ履歴
        println!("  初期 hunk 数: {n_hunks}  → super-hunk 数: {n_superhunks}  (マージ {n_merges} 回)");
        for r in &merge_records {
            println!("    [pass {}] hunk {} をマージ  d: {:.1} → {:.1} (非単調)  残り {} hunk",
                r.pass, r.merged_at + 1, r.dist_before, r.dist_nonmono, r.n_hunks_before - 1);
        }

        // super-hunk 構造
        println!("\n  Super-hunk 構造:");
        for (h, hunk) in super_hunks.iter().enumerate() {
            let desc = hunk_desc(&ops, hunk);
            let d_before = super_dists[h];
            let d_after  = super_dists[h+1];
            let arrow = if d_after > d_before { "↑" } else { "↓" };
            let n_orig_hunks = initial_hunks.iter()
                .filter(|ih| ih.iter().all(|idx| hunk.contains(idx)))
                .count();
            let merged_str = if n_orig_hunks > 1 { format!(" [{}→1]", n_orig_hunks) } else { String::new() };
            println!("    super-hunk {:>2}: {:8}  d {:.1} → {:.1} {arrow}{merged_str}", h+1, desc, d_before, d_after);
        }

        println!("\n  【hunk 方式 (E61)】  単調率: {hunk_mono:.2}  非単調点: {hunk_nm}");
        println!("  【super-hunk (E62)】 単調率: {super_mono:.2}  非単調点: {super_nm}");

        let improvement = super_mono - hunk_mono;
        let sign = if improvement >= 0.0 { "+" } else { "" };
        println!("  改善: {sign}{improvement:.2}");

        if let Err(e) = plot_three(name, &single_dists, &hunk_dists, &super_dists) {
            eprintln!("  plot error: {e}");
        }

        rows.push(Row {
            name: name.to_string(),
            n_changes,
            n_hunks,
            n_superhunks,
            hunk_mono,
            super_mono,
            hunk_nm,
            super_nm,
            n_merges,
        });
    }

    // ── summary.md ──────────────────────────────────────────────────────────
    let mut md = String::new();
    md.push_str("# E62 サマリー: super-hunk 化による完全単調化\n\n");
    md.push_str("## 単調率 3方式比較\n\n");
    md.push_str("| ファイル | 変更数 | hunk数(E61) | super-hunk数 | マージ回数 | hunk単調率 | super単調率 | 改善 |\n");
    md.push_str("|---------|--------|------------|-------------|----------|----------|------------|------|\n");
    for r in &rows {
        let imp = r.super_mono - r.hunk_mono;
        md.push_str(&format!(
            "| {} | {} | {} | {} | {} | {:.2} | {:.2} | {:+.2} |\n",
            r.name, r.n_changes, r.n_hunks, r.n_superhunks, r.n_merges,
            r.hunk_mono, r.super_mono, imp,
        ));
    }

    // 全体集計
    let total_nm_hunk:  usize = rows.iter().map(|r| r.hunk_nm).sum();
    let total_nm_super: usize = rows.iter().map(|r| r.super_nm).sum();
    let fully_monotone: usize = rows.iter().filter(|r| r.super_nm == 0).count();
    md.push_str(&format!("\n**全体**: 非単調点 {total_nm_hunk} (E61) → {total_nm_super} (E62) | 完全単調ファイル: {fully_monotone}/5\n\n"));

    md.push_str("## 解釈\n\n");
    md.push_str("- super-hunk = 孤立 hunk を隣接 hunk とマージした複合操作単位\n");
    md.push_str("- **単調率 1.00** = 勾配降下で正解に到達可能（LLM-less 到達確認）\n");
    md.push_str("- マージ回数は「局所最適の解消に必要だった組み合わせ数」\n");

    let sum_path = format!("{OUT_DIR}/summary.md");
    fs::write(&sum_path, &md).unwrap();
    println!("\n✓ summary → {sum_path}");
    println!("✓ E62 完了");
}
