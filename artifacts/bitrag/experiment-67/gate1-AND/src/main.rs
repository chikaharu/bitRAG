/// E67: u4 ニブルヒストグラム × 二段ゲートパイプライン
///
/// u4ヒストグラム（16エントリ）を使い、
///   stage1: intermediate = gate1=AND(buggy_u4, gold_vocab_u4)
///   stage2: target       = gate2(intermediate_u4, gold_vocab_u4)
/// の二段パイプラインで super_hunk を駆動し gap_closure / mono_ratio を測定する。
///
/// E66（u8 単段）では全ゲート負の gap closure だったが、
/// u4 粒度での二段パイプラインが改善をもたらすか検証する。

use std::collections::HashSet;
use std::fs;

// ────────────────────────────────────────────────────────────────────────────
const DATASET:  &str = "artifacts/bitrag/experiment-38/rust_ui_dataset";
const GOLD_DIR: &str = "artifacts/bitrag/experiment-59/gold";
const OUT_DIR:  &str = "artifacts/bitrag/experiment-67/gate1-AND/results";

const FILES: &[&str] = &[
    "type-ascription",
    "type-check-defaults",
    "type-unsatisfiable",
    "typeid-consistency",
    "verbose",
];

// E66 参照値（u8 単段、全ゲート負）
const E66_AVG_GC: &[(&str, f64)] = &[
    ("AND",     -21.420),
    ("OR",      -21.644),
    ("XOR",      -4.241),
    ("NOR",      -2.522),
    ("NAND",     -2.527),
    ("AND_NOT",  -2.485),
    ("NOT_AND",  -4.243),
    ("XNOR",    -21.420),
];

// ────────────────────────────────────────────────────────────────────────────
// u4 ヒストグラム (nibble 単位, 16 エントリ)
// 各バイトの上位4ビットと下位4ビットをそれぞれカウント
// ────────────────────────────────────────────────────────────────────────────
fn u4_hist(code: &str) -> [i64; 16] {
    let mut h = [0i64; 16];
    for b in code.bytes() {
        h[(b >> 4) as usize] += 1;
        h[(b & 0x0f) as usize] += 1;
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
// ビット演算 (presence ベース)
// presence(x) = x > 0
// sel が true なら freq = max(A, B)、NOR/NAND は 1
// ────────────────────────────────────────────────────────────────────────────
fn bitop_u4(
    a: &[i64; 16],
    b: &[i64; 16],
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
// LCS diff + super-hunk (u4版)
// ────────────────────────────────────────────────────────────────────────────
#[derive(Debug, Clone)]
enum DiffOp { Keep(String), Delete(String), Insert(String) }

fn lcs_diff(old: &[&str], new: &[&str]) -> Vec<DiffOp> {
    let m = old.len(); let n = new.len();
    let mut dp = vec![vec![0usize; n+1]; m+1];
    for i in (0..m).rev() {
        for j in (0..n).rev() {
            dp[i][j] = if old[i] == new[j] {
                dp[i+1][j+1] + 1
            } else {
                dp[i+1][j].max(dp[i][j+1])
            };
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

/// super_hunk_algo — u4 ヒストグラム版
fn super_hunk_algo_u4(
    ops: &[DiffOp],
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
    vals.windows(2).filter(|w| w[1] <= w[0]).count() as f64 / (vals.len() - 1) as f64
}

fn gap_closure_u4(buggy: &[i64; 16], target: &[i64; 16], gold: &[i64; 16]) -> f64 {
    let d_b = l2_16(buggy, gold);
    let d_t = l2_16(target, gold);
    1.0 - d_t / d_b.max(1.0)
}

// ────────────────────────────────────────────────────────────────────────────
// 二段ゲートパイプライン: gate1=ANDで中間生成、gate2でターゲット生成
// ────────────────────────────────────────────────────────────────────────────
/// gate1=AND で buggy_u4 と gold_vocab_u4 から中間フィンガープリントを生成し、
/// さらに gate2 でターゲットを生成する二段パイプライン
fn bitop_target_u4(
    buggy: &[i64; 16],
    gold_vocab: &[i64; 16],
    gate2: &str,
) -> ([i64; 16], [i64; 16]) {
    let intermediate = bitop_u4(buggy, gold_vocab, "AND");
    let target = bitop_u4(&intermediate, gold_vocab, gate2);
    (intermediate, target)
}

// ────────────────────────────────────────────────────────────────────────────
const OPS: &[&str] = &["AND", "OR", "XOR", "NOR", "NAND", "AND_NOT", "NOT_AND", "XNOR"];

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

fn main() {
    fs::create_dir_all(OUT_DIR).unwrap();

    // gold ファイルの u4 フィンガープリントを収集
    let gold_fps: Vec<(String, [i64; 16])> = FILES.iter().map(|&name| {
        let src = fs::read_to_string(format!("{GOLD_DIR}/{name}.rs")).unwrap_or_default();
        (name.to_string(), u4_hist(&src))
    }).collect();

    // 結果テーブル: [op][file] → (gap_closure, mono_ratio, sh_count)
    let mut table: Vec<Vec<(f64, f64, usize)>> = vec![Vec::new(); OPS.len()];
    // presence カウント
    let mut presence_counts: Vec<Vec<usize>> = vec![Vec::new(); OPS.len()];

    for (fi, &name) in FILES.iter().enumerate() {
        println!("\n{}", "=".repeat(68));
        println!("FILE: {name}");
        println!("{}", "=".repeat(68));

        let buggy_raw = fs::read_to_string(format!("{DATASET}/{name}.rs")).unwrap_or_default();
        let buggy = strip_annotations(&buggy_raw);
        let true_gold = fs::read_to_string(format!("{GOLD_DIR}/{name}.rs")).unwrap_or_default();

        let buggy_fp     = u4_hist(&buggy);
        let true_gold_fp = u4_hist(&true_gold);

        // gold_vocab: leave-one-out OR_MAX
        let gold_vocab: [i64; 16] = gold_fps.iter().enumerate()
            .filter(|(i, _)| *i != fi)
            .fold([0i64; 16], |acc, (_, (_, fp))| or_max_16(&acc, fp));

        let gold_lines:  Vec<&str> = true_gold.lines().collect();
        let buggy_lines: Vec<&str> = buggy.lines().collect();
        let ops_diff = lcs_diff(&buggy_lines, &gold_lines);
        let hunks    = group_hunks(&ops_diff);
        let n_raw    = hunks.len();

        let buggy_d = l2_16(&buggy_fp, &true_gold_fp);
        println!("  [ref] dist_u4(buggy,gold)={buggy_d:.2}  raw_hunks={n_raw}");

        // ── 二段パイプライン: gate1=AND → intermediate, gate2 → target ──
        // presenceを表示するため最初に一度 AND を実行
        let (intermediate_ref, _) = bitop_target_u4(&buggy_fp, &gold_vocab, "AND");
        let n_inter = intermediate_ref.iter().filter(|&&v| v > 0).count();
        println!("  [gate1=AND] intermediate pres={n_inter}/16");

        for (oi, &op) in OPS.iter().enumerate() {
            let (_, target) = bitop_target_u4(&buggy_fp, &gold_vocab, op);
            let gc     = gap_closure_u4(&buggy_fp, &target, &true_gold_fp);
            let n_pres = target.iter().filter(|&&v| v > 0).count();

            // super-hunk (u4 版)
            let sh      = super_hunk_algo_u4(&ops_diff, hunks.clone(), &target);
            let path_st = states_from_hunks(&ops_diff, &sh);
            let path_ds: Vec<f64> = path_st.iter()
                .map(|s| l2_16(&u4_hist(s), &true_gold_fp))
                .collect();
            let mono   = mono_ratio(&path_ds);
            let nm_cnt = path_ds.windows(2).filter(|w| w[1] > w[0]).count();
            let nm_mark = if nm_cnt > 0 { format!("NM={nm_cnt}") } else { "✓".to_string() };

            println!("  gate2={:8}  gc={:+.4}  pres={:2}/16  sh={:>2}  mono={:.2}  {}",
                     op, gc, n_pres, sh.len(), mono, nm_mark);

            table[oi].push((gc, mono, sh.len()));
            presence_counts[oi].push(n_pres);
        }
    }

    // ── summary.md ────────────────────────────────────────────────────────
    let mut md = String::new();
    md.push_str("# E67 サマリー: u4ニブルヒストグラム × 二段ゲートパイプライン (gate1=AND)\n\n");
    md.push_str("## 実験設定\n\n");
    md.push_str("- **粒度**: u4 ニブル（16エントリ）—各バイトの上位4bit・下位4bitを個別カウント\n");
    md.push_str("- **stage1 (gate1=AND)**: intermediate = AND(buggy_u4, gold_vocab_u4)\n");
    md.push_str("- **stage2 (gate2=全8種)**: target = gate2(intermediate_u4, gold_vocab_u4)\n");
    md.push_str("- **比較基準**: E66（u8 単段、全ゲート負の gap closure）\n\n");

    md.push_str("## gap closure 結果 (> 0 = 正解方向)\n\n");
    md.push_str("| gate2演算 | 真理値表 | ascription | check-def | unsatisf | typeid | verbose | 平均 | E66平均(参照) |\n");
    md.push_str("|---------|---------|-----------|----------|---------|--------|--------|------|-------------|\n");

    for (oi, &op) in OPS.iter().enumerate() {
        let gcs: Vec<f64> = table[oi].iter().map(|&(gc, _, _)| gc).collect();
        let avg = gcs.iter().sum::<f64>() / gcs.len() as f64;
        let e66_avg = E66_AVG_GC.iter().find(|&&(o, _)| o == op).map(|&(_, v)| v).unwrap_or(0.0);
        let tt = truth_table(op);
        let better = if avg > e66_avg { " ▲" } else { "" };
        md.push_str(&format!(
            "| **{}** | {} | {:+.4} | {:+.4} | {:+.4} | {:+.4} | {:+.4} | **{:+.4}**{} | {:+.3} |\n",
            op, tt,
            gcs[0], gcs[1], gcs[2], gcs[3], gcs[4],
            avg, better,
            e66_avg
        ));
    }

    md.push_str("\n## super-hunk 単調率\n\n");
    md.push_str("| gate2演算 | ascription | check-def | unsatisf | typeid | verbose | 平均 |\n");
    md.push_str("|---------|-----------|----------|---------|--------|--------|------|\n");
    for (oi, &op) in OPS.iter().enumerate() {
        let monos: Vec<f64> = table[oi].iter().map(|&(_, m, _)| m).collect();
        let avg_mono = monos.iter().sum::<f64>() / monos.len() as f64;
        let fmt = |v: f64| if v >= 1.0 { "1.00 ✓".to_string() } else { format!("{v:.2}") };
        md.push_str(&format!(
            "| {} | {} | {} | {} | {} | {} | {:.2} |\n",
            op,
            fmt(monos[0]), fmt(monos[1]), fmt(monos[2]), fmt(monos[3]), fmt(monos[4]),
            avg_mono
        ));
    }

    md.push_str("\n## intermediate フィンガープリント presence (gate1=AND)\n\n");
    md.push_str("gate1=ANDの中間フィンガープリントは buggy∩gold_vocab の共通ニブル集合。\n");
    md.push_str("u4空間(16エントリ)における AND は共通存在ニブルのみを残す。\n\n");

    md.push_str("## E66 vs E67 比較まとめ\n\n");
    md.push_str("| gate2演算 | E66(u8単段)平均gc | E67(u4二段)平均gc | 改善量 |\n");
    md.push_str("|---------|----------------|----------------|------|\n");
    for (oi, &op) in OPS.iter().enumerate() {
        let gcs: Vec<f64> = table[oi].iter().map(|&(gc, _, _)| gc).collect();
        let avg_e67 = gcs.iter().sum::<f64>() / gcs.len() as f64;
        let e66_avg = E66_AVG_GC.iter().find(|&&(o, _)| o == op).map(|&(_, v)| v).unwrap_or(0.0);
        let delta = avg_e67 - e66_avg;
        let mark = if delta > 0.0 { "▲" } else { "▼" };
        md.push_str(&format!(
            "| {} | {:+.3} | {:+.4} | {} {:+.4} |\n",
            op, e66_avg, avg_e67, mark, delta
        ));
    }

    let sum_path = format!("{OUT_DIR}/summary.md");
    fs::write(&sum_path, &md).unwrap();
    println!("\n✓ summary → {sum_path}");
    println!("✓ E67 gate1=AND 完了");
}
