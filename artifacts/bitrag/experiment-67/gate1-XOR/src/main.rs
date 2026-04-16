/// E67: u4（ニブル）ヒストグラム × 二段ゲートパイプライン
///
/// gate1 = XOR  : buggy_u4 XOR gold_vocab_u4 → 中間フィンガープリント
/// gate2 ∈ {AND, OR, XOR, NOR, NAND, AND_NOT, NOT_AND, XNOR}
///               : buggy_u4 gate2 intermediate → 最終ターゲット
///
/// u4ヒストグラム: 各バイトを上位4ビット(nibble)と下位4ビット(nibble)に分割。
/// 16エントリ [0..15] にそれぞれの出現回数を加算する。
///
/// 参照: E66 は u8（バイト単位, 256エントリ）で全ゲートが負の gap_closure だった。
/// u4 粒度の二段パイプラインが改善をもたらすか検証する。

use plotters::prelude::*;
use std::collections::HashSet;
use std::fs;

// ────────────────────────────────────────────────────────────────────────────
const DATASET:  &str = "artifacts/bitrag/experiment-38/rust_ui_dataset";
const GOLD_DIR: &str = "artifacts/bitrag/experiment-59/gold";
const OUT_DIR:  &str = "artifacts/bitrag/experiment-67/gate1-XOR/results";

const FILES: &[&str] = &[
    "type-ascription",
    "type-check-defaults",
    "type-unsatisfiable",
    "typeid-consistency",
    "verbose",
];

// 参照値 (E66 u8単段ゲート)
const E66_XOR_GAP:  &[f64] = &[-1.572, -9.134, -2.554, -3.509, -4.438];
const E66_NOR_GAP:  &[f64] = &[-1.396, -5.067, -2.324, -3.511, -0.315];
const E66_AND_NOT_GAP: &[f64] = &[-1.389, -4.992, -2.319, -3.509, -0.217];

// ────────────────────────────────────────────────────────────────────────────
// u4 ヒストグラム: 16エントリ
// 各バイトを上位nibble(b>>4)と下位nibble(b&0xF)に分けてカウント
// ────────────────────────────────────────────────────────────────────────────
fn u4_hist(code: &str) -> [i64; 16] {
    let mut h = [0i64; 16];
    for b in code.bytes() {
        h[(b >> 4) as usize] += 1;
        h[(b & 0xF) as usize] += 1;
    }
    h
}

fn l2_16(a: &[i64; 16], b: &[i64; 16]) -> f64 {
    a.iter().zip(b.iter())
        .map(|(x, y)| (*x - *y).pow(2) as f64)
        .sum::<f64>()
        .sqrt()
}

fn or_max_16(a: &[i64; 16], b: &[i64; 16]) -> [i64; 16] {
    let mut r = [0i64; 16];
    for i in 0..16 { r[i] = a[i].max(b[i]); }
    r
}

// ────────────────────────────────────────────────────────────────────────────
// ビット演算ヘルパー (presence ベース)
// ────────────────────────────────────────────────────────────────────────────
fn bitop_16(
    a: &[i64; 16],  // freq A
    b: &[i64; 16],  // freq B
    op: &str,
) -> [i64; 16] {
    let mut r = [0i64; 16];
    for i in 0..16 {
        let pa = a[i] > 0;
        let pb = b[i] > 0;
        let sel = match op {
            "AND"     => pa && pb,
            "OR"      => pa || pb,
            "XOR"     => pa ^ pb,
            "NOR"     => !pa && !pb,
            "NAND"    => !(pa && pb),
            "AND_NOT" => pa && !pb,
            "NOT_AND" => !pa && pb,
            "XNOR"    => !(pa ^ pb),
            _         => false,
        };
        if sel {
            r[i] = if op == "NOR" || op == "NAND" { 1 } else { a[i].max(b[i]) };
        }
    }
    r
}

// ────────────────────────────────────────────────────────────────────────────
// 二段ゲートパイプライン
//   intermediate = gate1(buggy, gold_vocab)  where gate1 = "XOR"
//   target       = gate2(buggy, intermediate)
// ────────────────────────────────────────────────────────────────────────────
fn bitop_target_u4(
    buggy:      &[i64; 16],
    gold_vocab: &[i64; 16],
    gate2:      &str,
) -> ([i64; 16], [i64; 16]) {
    // stage 1: gate1 = XOR
    let intermediate = bitop_16(buggy, gold_vocab, "XOR");
    // stage 2: gate2(buggy, intermediate)
    let target = bitop_16(buggy, &intermediate, gate2);
    (intermediate, target)
}

// ────────────────────────────────────────────────────────────────────────────
// アノテーション除去
// ────────────────────────────────────────────────────────────────────────────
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

// ────────────────────────────────────────────────────────────────────────────
// LCS diff + super-hunk (u4 ヒストグラム版)
// ────────────────────────────────────────────────────────────────────────────
#[derive(Debug, Clone)]
enum DiffOp { Keep(String), Delete(String), Insert(String) }

fn lcs_diff(old: &[&str], new: &[&str]) -> Vec<DiffOp> {
    let m = old.len(); let n = new.len();
    let mut dp = vec![vec![0usize; n+1]; m+1];
    for i in (0..m).rev() {
        for j in (0..n).rev() {
            dp[i][j] = if old[i] == new[j] { dp[i+1][j+1]+1 }
                       else { dp[i+1][j].max(dp[i][j+1]) };
        }
    }
    let (mut i, mut j) = (0, 0);
    let mut ops = Vec::new();
    while i < m || j < n {
        if i < m && j < n && old[i] == new[j] {
            ops.push(DiffOp::Keep(old[i].to_string())); i += 1; j += 1;
        } else if j < n && (i >= m || dp[i][j+1] >= dp[i+1][j]) {
            ops.push(DiffOp::Insert(new[j].to_string())); j += 1;
        } else {
            ops.push(DiffOp::Delete(old[i].to_string())); i += 1;
        }
    }
    ops
}

fn group_hunks(ops: &[DiffOp]) -> Vec<Vec<usize>> {
    let mut hunks: Vec<Vec<usize>> = Vec::new();
    let mut cur: Vec<usize> = Vec::new();
    for (i, op) in ops.iter().enumerate() {
        match op {
            DiffOp::Keep(_) => { if !cur.is_empty() { hunks.push(cur.clone()); cur.clear(); } }
            _ => { cur.push(i); }
        }
    }
    if !cur.is_empty() { hunks.push(cur); }
    hunks
}

fn state_from_applied(ops: &[DiffOp], applied: &HashSet<usize>) -> String {
    ops.iter().enumerate().filter_map(|(idx, op)| match op {
        DiffOp::Keep(l)   => Some(l.as_str()),
        DiffOp::Insert(l) => if applied.contains(&idx) { Some(l.as_str()) } else { None },
        DiffOp::Delete(l) => if applied.contains(&idx) { None } else { Some(l.as_str()) },
    }).collect::<Vec<_>>().join("\n")
}

fn states_from_hunks(ops: &[DiffOp], hunks: &[Vec<usize>]) -> Vec<String> {
    let mut applied = HashSet::new();
    let mut states = vec![state_from_applied(ops, &applied)];
    for hunk in hunks {
        for &idx in hunk { applied.insert(idx); }
        states.push(state_from_applied(ops, &applied));
    }
    states
}

// super_hunk_algo: u4 ヒストグラム版 (target は [i64;16])
fn super_hunk_algo_u4(
    ops:    &[DiffOp],
    mut hunks: Vec<Vec<usize>>,
    target: &[i64; 16],
) -> Vec<Vec<usize>> {
    loop {
        let states = states_from_hunks(ops, &hunks);
        let ds: Vec<f64> = states.iter()
            .map(|s| l2_16(&u4_hist(s), target))
            .collect();
        match ds.windows(2).position(|w| w[1] > w[0]) {
            None => break,
            Some(i) => {
                if i + 1 >= hunks.len() { break; }
                let next = hunks.remove(i + 1);
                hunks[i].extend(next);
            }
        }
        if hunks.len() <= 1 { break; }
    }
    hunks
}

fn mono_ratio(vals: &[f64]) -> f64 {
    if vals.len() < 2 { return 1.0; }
    vals.windows(2).filter(|w| w[1] <= w[0]).count() as f64 / (vals.len()-1) as f64
}

fn gap_closure_u4(buggy: &[i64; 16], target: &[i64; 16], gold: &[i64; 16]) -> f64 {
    let d_b = l2_16(buggy, gold);
    let d_t = l2_16(target, gold);
    1.0 - d_t / d_b.max(1.0)
}

// ────────────────────────────────────────────────────────────────────────────
// 真理値表文字列
// ────────────────────────────────────────────────────────────────────────────
fn truth_table(op: &str) -> &'static str {
    match op {
        "AND"     => "(0,0)→0 (0,1)→0 (1,0)→0 (1,1)→1",
        "OR"      => "(0,0)→0 (0,1)→1 (1,0)→1 (1,1)→1",
        "XOR"     => "(0,0)→0 (0,1)→1 (1,0)→1 (1,1)→0",
        "NOR"     => "(0,0)→1 (0,1)→0 (1,0)→0 (1,1)→0",
        "NAND"    => "(0,0)→1 (0,1)→1 (1,0)→1 (1,1)→0",
        "AND_NOT" => "(0,0)→0 (0,1)→0 (1,0)→1 (1,1)→0  [A∧¬B]",
        "NOT_AND" => "(0,0)→0 (0,1)→1 (1,0)→0 (1,1)→0  [¬A∧B]",
        "XNOR"    => "(0,0)→1 (0,1)→0 (1,0)→0 (1,1)→1  [A⊙B]",
        _ => "",
    }
}

const OPS: &[&str] = &["AND", "OR", "XOR", "NOR", "NAND", "AND_NOT", "NOT_AND", "XNOR"];

// ────────────────────────────────────────────────────────────────────────────
// メイン
// ────────────────────────────────────────────────────────────────────────────
fn main() {
    fs::create_dir_all(OUT_DIR).unwrap();

    let gold_fps: Vec<(String, [i64; 16])> = FILES.iter().map(|&name| {
        let src = fs::read_to_string(format!("{GOLD_DIR}/{name}.rs")).unwrap_or_default();
        (name.to_string(), u4_hist(&src))
    }).collect();

    // 結果テーブル: [file][op] → (gap_closure, mono_ratio, sh_count)
    let mut table: Vec<Vec<(f64, f64, usize)>> = Vec::new();
    // intermediate presence カウント (gate1=XOR の nibble 数)
    let mut intermediate_pres: Vec<usize> = Vec::new();

    for (fi, &name) in FILES.iter().enumerate() {
        println!("\n{}", "=".repeat(68));
        println!("FILE: {name}");
        println!("{}", "=".repeat(68));

        let buggy_raw = fs::read_to_string(format!("{DATASET}/{name}.rs")).unwrap_or_default();
        let buggy     = strip_annotations(&buggy_raw);
        let true_gold = fs::read_to_string(format!("{GOLD_DIR}/{name}.rs")).unwrap_or_default();

        let buggy_fp      = u4_hist(&buggy);
        let true_gold_fp  = u4_hist(&true_gold);

        // leave-one-out gold vocab (OR max)
        let gold_vocab: [i64; 16] = gold_fps.iter().enumerate()
            .filter(|(i, _)| *i != fi)
            .fold([0i64; 16], |acc, (_, (_, fp))| or_max_16(&acc, fp));

        let gold_lines:  Vec<&str> = true_gold.lines().collect();
        let buggy_lines: Vec<&str> = buggy.lines().collect();
        let ops_diff = lcs_diff(&buggy_lines, &gold_lines);
        let hunks    = group_hunks(&ops_diff);
        let n_raw    = hunks.len();

        let buggy_d = l2_16(&buggy_fp, &true_gold_fp);

        // gate1=XOR の中間フィンガープリント
        let intermediate = bitop_16(&buggy_fp, &gold_vocab, "XOR");
        let inter_pres = intermediate.iter().filter(|&&v| v > 0).count();
        intermediate_pres.push(inter_pres);

        println!("  [ref] dist_u4(buggy,gold)={buggy_d:.2}  raw_hunks={n_raw}");
        println!("  [gate1=XOR] intermediate nibbles={inter_pres}/16");
        println!("  [ref] E66_XOR gc={:+.3}  E66_NOR gc={:+.3}  E66_AND_NOT gc={:+.3}",
                 E66_XOR_GAP[fi], E66_NOR_GAP[fi], E66_AND_NOT_GAP[fi]);

        let mut row_gc: Vec<(f64, f64, usize)> = Vec::new();

        for &op in OPS {
            let (_, target) = bitop_target_u4(&buggy_fp, &gold_vocab, op);
            let gc = gap_closure_u4(&buggy_fp, &target, &true_gold_fp);
            let n_pres = target.iter().filter(|&&v| v > 0).count();

            // super-hunk
            let sh      = super_hunk_algo_u4(&ops_diff, hunks.clone(), &target);
            let path_st = states_from_hunks(&ops_diff, &sh);
            let path_ds: Vec<f64> = path_st.iter()
                .map(|s| l2_16(&u4_hist(s), &true_gold_fp))
                .collect();
            let mono   = mono_ratio(&path_ds);
            let nm_cnt = path_ds.windows(2).filter(|w| w[1] > w[0]).count();

            let nm_mark = if nm_cnt > 0 { format!("NM={nm_cnt}") } else { "✓".to_string() };
            println!("  gate2={:8}  gc={:+.3}  pres={:2}/16  sh={:>2}  mono={:.2}  {}",
                     op, gc, n_pres, sh.len(), mono, nm_mark);

            row_gc.push((gc, mono, sh.len()));
        }

        table.push(row_gc);
    }

    // ── ヒートマップ ──────────────────────────────────────────────────────
    plot_heatmap(&table).unwrap_or_else(|e| eprintln!("plot err: {e}"));

    // ── summary.md ────────────────────────────────────────────────────────
    let mut md = String::new();
    md.push_str("# E67 gate1=XOR サマリー: u4 ニブルヒストグラム × 二段ゲートパイプライン\n\n");
    md.push_str("## 実験設定\n\n");
    md.push_str("- **粒度**: u4（ニブル）ヒストグラム — 16エントリ\n");
    md.push_str("  - 各バイトを上位4ビット + 下位4ビットに分割してカウント\n");
    md.push_str("- **gate1**: XOR（buggy_u4 XOR gold_vocab_u4 → 中間フィンガープリント）\n");
    md.push_str("- **gate2**: 全8種（AND/OR/XOR/NOR/NAND/AND_NOT/NOT_AND/XNOR）\n");
    md.push_str("  - buggy_u4 gate2 intermediate → 最終ターゲット\n");
    md.push_str("- **参照**: E66（u8, 単段ゲート）は全演算で gap_closure < 0\n\n");

    // intermediate presenceテーブル
    md.push_str("## gate1=XOR 中間フィンガープリント nibble出現数\n\n");
    md.push_str("| ファイル | ascription | check-def | unsatisf | typeid | verbose |\n");
    md.push_str("|---------|-----------|---------|---------|--------|--------|\n");
    md.push_str("| nibbles/16 |");
    for &pres in &intermediate_pres {
        md.push_str(&format!(" {pres}/16 |"));
    }
    md.push('\n');
    md.push('\n');

    // gap closure table
    md.push_str("## gap closure (> 0 = 正解方向)\n\n");
    md.push_str("| gate2 | 真理値表 | ascription | check-def | unsatisf | typeid | verbose | 平均 |\n");
    md.push_str("|------|---------|-----------|----------|---------|--------|--------|------|\n");

    // 参照値 (E66 から抜粋)
    let ref_rows: &[(&str, &[f64])] = &[
        ("E66 XOR(u8単段)", E66_XOR_GAP),
        ("E66 NOR(u8単段)", E66_NOR_GAP),
        ("E66 AND_NOT(u8単段)", E66_AND_NOT_GAP),
    ];
    for (label, gaps) in ref_rows {
        let avg = gaps.iter().sum::<f64>() / gaps.len() as f64;
        md.push_str(&format!(
            "| *{}* | *(参照)* | {:+.3} | {:+.3} | {:+.3} | {:+.3} | {:+.3} | {:+.3} |\n",
            label, gaps[0], gaps[1], gaps[2], gaps[3], gaps[4], avg
        ));
    }
    md.push_str("|---|---|---|---|---|---|---|---|\n");

    for (oi, &op) in OPS.iter().enumerate() {
        let gcs: Vec<f64> = table.iter().map(|row| row[oi].0).collect();
        let avg = gcs.iter().sum::<f64>() / gcs.len() as f64;
        let tt  = truth_table(op);
        md.push_str(&format!(
            "| **{}** | {} | {:+.3} | {:+.3} | {:+.3} | {:+.3} | {:+.3} | **{:+.3}** |\n",
            op, tt, gcs[0], gcs[1], gcs[2], gcs[3], gcs[4], avg
        ));
    }

    // mono ratio table
    md.push_str("\n## super-hunk 単調率\n\n");
    md.push_str("| gate2 | ascription | check-def | unsatisf | typeid | verbose |\n");
    md.push_str("|------|-----------|----------|---------|--------|--------|\n");
    for (oi, &op) in OPS.iter().enumerate() {
        let monos: Vec<f64> = table.iter().map(|row| row[oi].1).collect();
        let fmt = |v: f64| if v >= 1.0 { "1.00 ✓".to_string() } else { format!("{v:.2}") };
        md.push_str(&format!(
            "| {} | {} | {} | {} | {} | {} |\n",
            op, fmt(monos[0]), fmt(monos[1]), fmt(monos[2]), fmt(monos[3]), fmt(monos[4])
        ));
    }

    // super-hunk count table
    md.push_str("\n## super-hunk 数\n\n");
    md.push_str("| gate2 | ascription | check-def | unsatisf | typeid | verbose |\n");
    md.push_str("|------|-----------|----------|---------|--------|--------|\n");
    for (oi, &op) in OPS.iter().enumerate() {
        let shs: Vec<usize> = table.iter().map(|row| row[oi].2).collect();
        md.push_str(&format!(
            "| {} | {} | {} | {} | {} | {} |\n",
            op, shs[0], shs[1], shs[2], shs[3], shs[4]
        ));
    }

    let sum_path = format!("{OUT_DIR}/summary.md");
    fs::write(&sum_path, &md).unwrap();
    println!("\n✓ summary → {sum_path}");
    println!("✓ E67 gate1=XOR 完了");
}

// ────────────────────────────────────────────────────────────────────────────
// ヒートマップ
// ────────────────────────────────────────────────────────────────────────────
fn plot_heatmap(
    table: &[Vec<(f64, f64, usize)>],  // [file][op]
) -> Result<(), Box<dyn std::error::Error>> {
    let out = format!("{OUT_DIR}/gap_heatmap.png");
    let n_ops   = OPS.len();
    let n_files = FILES.len();
    let cell_w  = 140u32;
    let cell_h  = 48u32;
    let lmargin = 100u32;
    let tmargin = 32u32;
    let w = lmargin + cell_w * n_files as u32;
    let h = tmargin + cell_h * n_ops as u32;

    let root = BitMapBackend::new(&out, (w, h)).into_drawing_area();
    root.fill(&WHITE)?;

    let all_gc: Vec<f64> = table.iter().flat_map(|row| row.iter().map(|&(gc,_,_)| gc)).collect();
    let min_gc = all_gc.iter().cloned().fold(0.0f64, f64::min);
    let max_gc = all_gc.iter().cloned().fold(0.01f64, f64::max);

    let gc_to_color = |gc: f64| -> RGBColor {
        if gc >= 0.0 {
            let t = (gc / max_gc.max(0.01)).min(1.0) as f32;
            RGBColor((40.0*(1.0-t)) as u8, (150.0*(0.3+0.7*t)) as u8, (200.0*(0.3+0.7*t)) as u8)
        } else {
            let t = (gc / min_gc.min(-0.001)).min(1.0) as f32;
            RGBColor((180.0*(0.3+0.7*t)) as u8, (30.0*(1.0-t)) as u8, 30)
        }
    };

    for (oi, &op) in OPS.iter().enumerate() {
        let ty = tmargin + oi as u32 * cell_h;
        for (fi, _) in FILES.iter().enumerate() {
            let gc   = table[fi][oi].0;
            let mono = table[fi][oi].1;
            let tx   = lmargin + fi as u32 * cell_w;
            let color = gc_to_color(gc);
            root.draw(&Rectangle::new(
                [(tx as i32, ty as i32), ((tx+cell_w-2) as i32, (ty+cell_h-2) as i32)],
                color.filled()))?;
            // gc テキスト
            let label = format!("{gc:+.3}");
            let chars: Vec<char> = label.chars().collect();
            for (ci, &ch) in chars.iter().enumerate() {
                let cx = tx as i32 + 8 + ci as i32 * 9;
                let cy = ty as i32 + 10;
                let _ = draw_char(&root, ch, cx, cy, WHITE);
            }
            if mono >= 1.0 {
                root.draw(&Circle::new(
                    ((tx+cell_w-14) as i32, (ty+cell_h-14) as i32), 5, GREEN.filled()))?;
            } else {
                root.draw(&Circle::new(
                    ((tx+cell_w-14) as i32, (ty+cell_h-14) as i32), 5, RED.filled()))?;
            }
        }
        // op ラベル (左端)
        let op_label = format!("g2={op}");
        for (ci, ch) in op_label.chars().enumerate() {
            let _ = draw_char(&root, ch, 2 + ci as i32 * 8, ty as i32 + 18, BLACK);
        }
    }

    // ファイル名ヘッダ
    let short_names = ["ascr", "chkdef", "unsat", "typeid", "verb"];
    for (fi, &sn) in short_names.iter().enumerate() {
        let tx = lmargin + fi as u32 * cell_w;
        for (ci, ch) in sn.chars().enumerate() {
            let _ = draw_char(&root, ch, tx as i32 + 4 + ci as i32 * 8, 12, BLACK);
        }
    }

    root.present()?;
    println!("  → {out}");
    Ok(())
}

// 超簡易 1px セグメントフォント
fn draw_char(
    root: &DrawingArea<BitMapBackend, plotters::coord::Shift>,
    ch: char,
    x: i32, y: i32,
    color: RGBColor,
) -> Result<(), Box<dyn std::error::Error>> {
    let dots: &[(i32, i32)] = match ch {
        '0' => &[(0,0),(1,0),(2,0),(0,1),(2,1),(0,2),(2,2),(0,3),(2,3),(0,4),(1,4),(2,4)],
        '1' => &[(1,0),(0,1),(1,1),(1,2),(1,3),(1,4)],
        '2' => &[(0,0),(1,0),(2,0),(2,1),(0,2),(1,2),(2,2),(0,3),(0,4),(1,4),(2,4)],
        '3' => &[(0,0),(1,0),(2,0),(2,1),(1,2),(2,2),(2,3),(0,4),(1,4),(2,4)],
        '4' => &[(0,0),(2,0),(0,1),(2,1),(0,2),(1,2),(2,2),(2,3),(2,4)],
        '5' => &[(0,0),(1,0),(2,0),(0,1),(0,2),(1,2),(2,2),(2,3),(0,4),(1,4),(2,4)],
        '6' => &[(1,0),(2,0),(0,1),(0,2),(1,2),(2,2),(0,3),(2,3),(1,4)],
        '7' => &[(0,0),(1,0),(2,0),(2,1),(1,2),(1,3),(1,4)],
        '8' => &[(1,0),(0,1),(2,1),(1,2),(0,3),(2,3),(1,4),(0,2),(2,2)],
        '9' => &[(1,0),(0,1),(2,1),(1,2),(2,2),(2,3),(1,4)],
        '.' => &[(1,4)],
        '+' => &[(1,1),(0,2),(1,2),(2,2),(1,3)],
        '-' => &[(0,2),(1,2),(2,2)],
        'A' => &[(1,0),(0,1),(2,1),(0,2),(1,2),(2,2),(0,3),(2,3),(0,4),(2,4)],
        'B' => &[(0,0),(1,0),(0,1),(2,1),(0,2),(1,2),(0,3),(2,3),(0,4),(1,4)],
        'C' => &[(1,0),(2,0),(0,1),(0,2),(0,3),(1,4),(2,4)],
        'D' => &[(0,0),(1,0),(0,1),(2,1),(0,2),(2,2),(0,3),(2,3),(0,4),(1,4)],
        'E' => &[(0,0),(1,0),(2,0),(0,1),(0,2),(1,2),(0,3),(0,4),(1,4),(2,4)],
        'F' => &[(0,0),(1,0),(2,0),(0,1),(0,2),(1,2),(0,3),(0,4)],
        'G' => &[(1,0),(2,0),(0,1),(0,2),(2,2),(0,3),(2,3),(1,4),(2,4)],
        'H' => &[(0,0),(2,0),(0,1),(2,1),(0,2),(1,2),(2,2),(0,3),(2,3),(0,4),(2,4)],
        'I' => &[(0,0),(1,0),(2,0),(1,1),(1,2),(1,3),(0,4),(1,4),(2,4)],
        'K' => &[(0,0),(2,0),(0,1),(1,1),(0,2),(1,2),(0,3),(1,3),(0,4),(2,4)],
        'L' => &[(0,0),(0,1),(0,2),(0,3),(0,4),(1,4),(2,4)],
        'M' => &[(0,0),(2,0),(0,1),(1,1),(2,1),(0,2),(2,2),(0,3),(2,3),(0,4),(2,4)],
        'N' => &[(0,0),(2,0),(0,1),(1,1),(2,1),(0,2),(1,2),(2,2),(0,3),(2,3),(0,4),(2,4)],
        'O' => &[(1,0),(0,1),(2,1),(0,2),(2,2),(0,3),(2,3),(1,4)],
        'P' => &[(0,0),(1,0),(2,0),(0,1),(2,1),(0,2),(1,2),(0,3),(0,4)],
        'R' => &[(0,0),(1,0),(0,1),(2,1),(0,2),(1,2),(0,3),(2,3),(0,4),(2,4)],
        'S' => &[(1,0),(2,0),(0,1),(0,2),(1,2),(2,3),(0,4),(1,4)],
        'T' => &[(0,0),(1,0),(2,0),(1,1),(1,2),(1,3),(1,4)],
        'U' => &[(0,0),(2,0),(0,1),(2,1),(0,2),(2,2),(0,3),(2,3),(1,4)],
        'V' => &[(0,0),(2,0),(0,1),(2,1),(0,2),(2,2),(1,3),(1,4)],
        'W' => &[(0,0),(2,0),(0,1),(2,1),(0,2),(2,2),(0,3),(1,3),(2,3),(0,4),(2,4)],
        'X' => &[(0,0),(2,0),(0,1),(2,1),(1,2),(0,3),(2,3),(0,4),(2,4)],
        'Y' => &[(0,0),(2,0),(0,1),(2,1),(1,2),(1,3),(1,4)],
        'Z' => &[(0,0),(1,0),(2,0),(2,1),(1,2),(0,3),(0,4),(1,4),(2,4)],
        '=' => &[(0,1),(1,1),(2,1),(0,3),(1,3),(2,3)],
        _ => &[(1,2)],
    };
    for &(dx, dy) in dots {
        let _ = root.draw(&Circle::new((x+dx*2, y+dy*2), 1, color.filled()));
    }
    Ok(())
}
