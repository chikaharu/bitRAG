/// E66: ビット演算による虚構 gold fingerprint の全探索
///
/// A = buggy presence (各バイト: 0 or 1)
/// B = gold_vocab presence (leave-one-out OR)
///
/// 8種類の基本ビット演算から生成した target fingerprint で super-hunk を駆動:
///
///   E64  complement  : NOT(A) AND B  = gold にあるが buggy にない    (虚空を fill)
///   E65a NOT_compl   : A AND NOT(B)  → 除去方向 ≈ A AND NOT B
///   XOR              : A XOR B       = 対称差 (どちらかにしかない)
///   NOR              : NOT(A OR B)   = どちらにもない
///   AND_NOT (A∧¬B)  : A AND NOT(B)  = buggy固有 (=削除すべき方向)
///   XNOR             : NOT(A XOR B)  = 両者一致 (共通+共通不在)
///   AND              : A AND B       = 共通部分
///   OR               : A OR B        = 合計
///
/// target fingerprint の値 = 各バイトについて:
///   - operation が 1 を返す → max(A_freq, B_freq) を使用
///   - operation が 0 を返す → 0
///
/// 参照値: E63 gap closure も並記

use plotters::prelude::*;
use std::collections::HashSet;
use std::fs;

// ────────────────────────────────────────────────────────────────────────────
const DATASET:  &str = "artifacts/bitrag/experiment-38/rust_ui_dataset";
const GOLD_DIR: &str = "artifacts/bitrag/experiment-59/gold";
const OUT_DIR:  &str = "artifacts/bitrag/experiment-66/results";

const FILES: &[&str] = &[
    "type-ascription",
    "type-check-defaults",
    "type-unsatisfiable",
    "typeid-consistency",
    "verbose",
];

// 参照値
const E63_GAP: &[f64] = &[-0.014, -0.384,  0.000,  0.000, -0.110];
const E64_GAP: &[f64] = &[-0.382, -7.233, -0.618, -0.002, -4.393];
const E65A_GAP: &[f64] = &[-0.000, -0.067, -0.001, -0.007,  0.000];

// ────────────────────────────────────────────────────────────────────────────
// u8 fingerprint 演算
// ────────────────────────────────────────────────────────────────────────────
fn u8_hist(code: &str) -> [i64; 256] {
    let mut h = [0i64; 256];
    for b in code.bytes() { h[b as usize] += 1; }
    h
}
fn l2_256(a: &[i64; 256], b: &[i64; 256]) -> f64 {
    a.iter().zip(b.iter()).map(|(x,y)| (*x-*y).pow(2) as f64).sum::<f64>().sqrt()
}
fn or_max(a: &[i64; 256], b: &[i64; 256]) -> [i64; 256] {
    let mut r = [0i64; 256];
    for i in 0..256 { r[i] = a[i].max(b[i]); }
    r
}

// ────────────────────────────────────────────────────────────────────────────
// 8種類のビット演算 target fingerprint
// 戦略: presence(0/1) を演算し、1 の位置に freq = max(A,B) を割り当て
// ────────────────────────────────────────────────────────────────────────────
fn bitop_target(
    a: &[i64; 256],   // buggy freq
    b: &[i64; 256],   // gold_vocab freq
    op: &str,
) -> [i64; 256] {
    let mut r = [0i64; 256];
    for i in 0..256 {
        let pa = a[i] > 0;  // presence A
        let pb = b[i] > 0;  // presence B
        let sel = match op {
            "AND"     => pa && pb,
            "OR"      => pa || pb,
            "XOR"     => pa ^ pb,
            "NOR"     => !pa && !pb,
            "NAND"    => !(pa && pb),
            "AND_NOT" => pa && !pb,      // A AND NOT B
            "NOT_AND" => !pa && pb,      // NOT A AND B  (= E64 complement)
            "XNOR"    => !(pa ^ pb),     // = AND | NOR
            _         => false,
        };
        if sel {
            // freq = max(A, B) for meaningful bytes, 1 for NOR/NAND (both absent)
            r[i] = if op == "NOR" || op == "NAND" { 1 } else { a[i].max(b[i]) };
        }
    }
    r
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
// LCS diff + super-hunk (共通)
// ────────────────────────────────────────────────────────────────────────────
#[derive(Debug, Clone)]
enum DiffOp { Keep(String), Delete(String), Insert(String) }

fn lcs_diff(old: &[&str], new: &[&str]) -> Vec<DiffOp> {
    let m = old.len(); let n = new.len();
    let mut dp = vec![vec![0usize; n+1]; m+1];
    for i in (0..m).rev() {
        for j in (0..n).rev() {
            dp[i][j] = if old[i]==new[j] { dp[i+1][j+1]+1 } else { dp[i+1][j].max(dp[i][j+1]) };
        }
    }
    let (mut i, mut j) = (0, 0);
    let mut ops = Vec::new();
    while i<m || j<n {
        if i<m && j<n && old[i]==new[j] {
            ops.push(DiffOp::Keep(old[i].to_string())); i+=1; j+=1;
        } else if j<n && (i>=m || dp[i][j+1]>=dp[i+1][j]) {
            ops.push(DiffOp::Insert(new[j].to_string())); j+=1;
        } else {
            ops.push(DiffOp::Delete(old[i].to_string())); i+=1;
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
fn super_hunk_algo(ops: &[DiffOp], mut hunks: Vec<Vec<usize>>, target: &[i64; 256]) -> Vec<Vec<usize>> {
    loop {
        let states = states_from_hunks(ops, &hunks);
        let ds: Vec<f64> = states.iter().map(|s| l2_256(&u8_hist(s), target)).collect();
        match ds.windows(2).position(|w| w[1] > w[0]) {
            None => break,
            Some(i) => {
                if i+1 >= hunks.len() { break; }
                let next = hunks.remove(i+1);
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
fn gap_closure(buggy: &[i64; 256], target: &[i64; 256], gold: &[i64; 256]) -> f64 {
    let d_b = l2_256(buggy, gold);
    let d_t = l2_256(target, gold);
    1.0 - d_t / d_b.max(1.0)
}

// ────────────────────────────────────────────────────────────────────────────
// メイン
// ────────────────────────────────────────────────────────────────────────────
const OPS: &[&str] = &["AND", "OR", "XOR", "NOR", "NAND", "AND_NOT", "NOT_AND", "XNOR"];
// 真理値表 (A,B) → result
// AND:     (0,0)=0 (0,1)=0 (1,0)=0 (1,1)=1
// OR:      0,1,1,1
// XOR:     0,1,1,0
// NOR:     1,0,0,0
// NAND:    1,1,1,0
// AND_NOT: 0,0,1,0   (A AND NOT B = A without B)
// NOT_AND: 0,1,0,0   (NOT A AND B = B without A = E64)
// XNOR:    1,0,0,1

fn truth_table(op: &str) -> &'static str {
    match op {
        "AND"     => "(0,0)→0 (0,1)→0 (1,0)→0 (1,1)→1",
        "OR"      => "(0,0)→0 (0,1)→1 (1,0)→1 (1,1)→1",
        "XOR"     => "(0,0)→0 (0,1)→1 (1,0)→1 (1,1)→0",
        "NOR"     => "(0,0)→1 (0,1)→0 (1,0)→0 (1,1)→0",
        "NAND"    => "(0,0)→1 (0,1)→1 (1,0)→1 (1,1)→0",
        "AND_NOT" => "(0,0)→0 (0,1)→0 (1,0)→1 (1,1)→0  [A∧¬B]",
        "NOT_AND" => "(0,0)→0 (0,1)→1 (1,0)→0 (1,1)→0  [¬A∧B = E64]",
        "XNOR"    => "(0,0)→1 (0,1)→0 (1,0)→0 (1,1)→1  [A⊙B]",
        _ => "",
    }
}

fn main() {
    fs::create_dir_all(OUT_DIR).unwrap();

    let gold_fps: Vec<(String, [i64; 256])> = FILES.iter().map(|&name| {
        let src = fs::read_to_string(format!("{GOLD_DIR}/{name}.rs")).unwrap_or_default();
        (name.to_string(), u8_hist(&src))
    }).collect();

    // 結果テーブル: [file][op] → (gap_closure, mono, sh_count)
    let mut table: Vec<Vec<(f64, f64, usize)>> = Vec::new();
    // presence カウント: 各演算が何バイトを対象にするか
    let mut presence_counts: Vec<Vec<usize>> = Vec::new();

    for (fi, &name) in FILES.iter().enumerate() {
        println!("\n{}", "=".repeat(68));
        println!("FILE: {name}");
        println!("{}", "=".repeat(68));

        let buggy_raw = fs::read_to_string(format!("{DATASET}/{name}.rs")).unwrap_or_default();
        let buggy     = strip_annotations(&buggy_raw);
        let true_gold = fs::read_to_string(format!("{GOLD_DIR}/{name}.rs")).unwrap_or_default();

        let buggy_fp    = u8_hist(&buggy);
        let true_gold_fp = u8_hist(&true_gold);

        let gold_vocab: [i64; 256] = gold_fps.iter().enumerate()
            .filter(|(i, _)| *i != fi)
            .fold([0i64; 256], |acc, (_, (_, fp))| or_max(&acc, fp));

        let gold_lines:  Vec<&str> = true_gold.lines().collect();
        let buggy_lines: Vec<&str> = buggy.lines().collect();
        let ops_diff = lcs_diff(&buggy_lines, &gold_lines);
        let hunks    = group_hunks(&ops_diff);
        let n_raw    = hunks.len();

        let buggy_d = l2_256(&buggy_fp, &true_gold_fp);

        // 参照値を先に表示
        println!("  [ref] dist(buggy,gold)={buggy_d:.1}  raw_hunks={n_raw}");
        println!("  [ref] E63 gc={:+.3}  E64 gc={:+.3}  E65a gc={:+.3}",
                 E63_GAP[fi], E64_GAP[fi], E65A_GAP[fi]);

        let mut row_gc: Vec<(f64, f64, usize)> = Vec::new();
        let mut row_pc: Vec<usize> = Vec::new();

        for &op in OPS {
            let target = bitop_target(&buggy_fp, &gold_vocab, op);
            let gc     = gap_closure(&buggy_fp, &target, &true_gold_fp);
            let n_pres = target.iter().filter(|&&v| v > 0).count();

            // super-hunk
            let sh       = super_hunk_algo(&ops_diff, hunks.clone(), &target);
            let path_st  = states_from_hunks(&ops_diff, &sh);
            let path_ds: Vec<f64> = path_st.iter()
                .map(|s| l2_256(&u8_hist(s), &true_gold_fp))
                .collect();
            let mono   = mono_ratio(&path_ds);
            let nm_cnt = path_ds.windows(2).filter(|w| w[1]>w[0]).count();

            let nm_mark = if nm_cnt > 0 { format!("NM={nm_cnt}") } else { "✓".to_string() };
            println!("  {:8}  gc={:+.3}  pres={:3}  sh={:>2}  mono={:.2}  {}",
                     op, gc, n_pres, sh.len(), mono, nm_mark);

            row_gc.push((gc, mono, sh.len()));
            row_pc.push(n_pres);
        }

        table.push(row_gc);
        presence_counts.push(row_pc);
    }

    // ── 全ファイル × 全演算のヒートマップ (gap closure) ──────────────────
    plot_heatmap(&table, presence_counts).unwrap_or_else(|e| eprintln!("plot err: {e}"));

    // ── summary.md ────────────────────────────────────────────────────────
    let mut md = String::new();
    md.push_str("# E66 サマリー: ビット演算による虚構 gold fingerprint\n\n");
    md.push_str("## gap closure (> 0 = 正解方向)\n\n");

    md.push_str("| 演算 | 真理値表 | ascription | check-def | unsatisf | typeid | verbose | 平均 |\n");
    md.push_str("|-----|---------|-----------|----------|---------|--------|--------|------|\n");

    // 参照値行
    let ref_rows = [
        ("E63(rustc)", E63_GAP),
        ("E64(¬A∧B)", E64_GAP),
        ("E65a(A∧¬B)", E65A_GAP),
    ];
    for (label, gaps) in &ref_rows {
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

    md.push_str("\n## super-hunk 単調率\n\n");
    md.push_str("| 演算 | ascription | check-def | unsatisf | typeid | verbose |\n");
    md.push_str("|-----|-----------|----------|---------|--------|--------|\n");
    for (oi, &op) in OPS.iter().enumerate() {
        let monos: Vec<f64> = table.iter().map(|row| row[oi].1).collect();
        let fmt = |v: f64| if v >= 1.0 { "1.00 ✓".to_string() } else { format!("{v:.2}") };
        md.push_str(&format!(
            "| {} | {} | {} | {} | {} | {} |\n",
            op, fmt(monos[0]), fmt(monos[1]), fmt(monos[2]), fmt(monos[3]), fmt(monos[4])
        ));
    }

    let sum_path = format!("{OUT_DIR}/summary.md");
    fs::write(&sum_path, &md).unwrap();
    println!("\n✓ summary → {sum_path}");
    println!("✓ E66 完了");
}

// ────────────────────────────────────────────────────────────────────────────
// ヒートマップ: 演算(縦) × ファイル(横)  gap closure を色で表現
// ────────────────────────────────────────────────────────────────────────────
fn plot_heatmap(
    table: &[Vec<(f64, f64, usize)>],  // [file][op]
    presence: Vec<Vec<usize>>,
) -> Result<(), Box<dyn std::error::Error>> {
    let out = format!("{OUT_DIR}/gap_heatmap.png");
    let n_ops   = OPS.len();
    let n_files = FILES.len();
    let cell_w  = 140u32;
    let cell_h  = 48u32;
    let lmargin = 90u32;
    let tmargin = 32u32;
    let w = lmargin + cell_w * n_files as u32;
    let h = tmargin + cell_h * n_ops as u32;

    let root = BitMapBackend::new(&out, (w, h)).into_drawing_area();
    root.fill(&WHITE)?;

    // 全 gap_closure の最小・最大
    let all_gc: Vec<f64> = table.iter().flat_map(|row| row.iter().map(|&(gc,_,_)| gc)).collect();
    let min_gc = all_gc.iter().cloned().fold(0.0f64, f64::min);
    let max_gc = all_gc.iter().cloned().fold(0.01f64, f64::max);

    let gc_to_color = |gc: f64| -> RGBColor {
        if gc >= 0.0 {
            // 正 = 青 (good)
            let t = (gc / max_gc.max(0.01)).min(1.0) as f32;
            RGBColor((40.0*(1.0-t)) as u8, (80.0*(1.0-t)) as u8, (200.0*(0.3+0.7*t)) as u8)
        } else {
            // 負 = 赤 (bad)
            let t = (gc / min_gc.min(-0.001)).min(1.0) as f32;
            RGBColor((180.0*(0.3+0.7*t)) as u8, (30.0*(1.0-t)) as u8, 30)
        }
    };

    for (oi, &op) in OPS.iter().enumerate() {
        let ty = tmargin + oi as u32 * cell_h;
        // op ラベル
        for (fi, _) in FILES.iter().enumerate() {
            let gc   = table[fi][oi].0;
            let mono = table[fi][oi].1;
            let tx   = lmargin + fi as u32 * cell_w;
            let color = gc_to_color(gc);
            root.draw(&Rectangle::new(
                [(tx as i32, ty as i32),((tx+cell_w-2) as i32, (ty+cell_h-2) as i32)],
                color.filled()))?;
            // gc テキスト（白）
            let label = format!("{gc:+.3}");
            let chars: Vec<char> = label.chars().collect();
            for (ci, &ch) in chars.iter().enumerate() {
                let cx = tx as i32 + 8 + ci as i32 * 9;
                let cy = ty as i32 + 10;
                let _ = draw_char(&root, ch, cx, cy, WHITE);
            }
            // mono インジケータ
            if mono >= 1.0 {
                root.draw(&Circle::new(
                    ((tx+cell_w-14) as i32, (ty+cell_h-14) as i32), 5, GREEN.filled()))?;
            } else {
                root.draw(&Circle::new(
                    ((tx+cell_w-14) as i32, (ty+cell_h-14) as i32), 5, RED.filled()))?;
            }
        }
        // op ラベル (左端)
        let op_chars: Vec<char> = op.chars().collect();
        for (ci, &ch) in op_chars.iter().enumerate() {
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

// 超簡易 1px セグメントフォント描画
fn draw_char(
    root: &DrawingArea<BitMapBackend, plotters::coord::Shift>,
    ch: char,
    x: i32, y: i32,
    color: RGBColor,
) -> Result<(), Box<dyn std::error::Error>> {
    // 5×7 ドットフォント (数値と記号のみ)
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
        _ => &[(1,2)], // デフォルト: 中点
    };
    for &(dx, dy) in dots {
        let _ = root.draw(&Circle::new((x+dx*2, y+dy*2), 1, color.filled()));
    }
    Ok(())
}
