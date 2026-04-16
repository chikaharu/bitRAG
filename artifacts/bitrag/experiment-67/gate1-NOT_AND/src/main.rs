/// E67: u4ニブルヒストグラム + 二段ゲートパイプライン
///
/// gate1 = NOT_AND (¬A ∧ B) で buggy+gold_vocab から中間フィンガープリントを生成し、
/// gate2 = AND/OR/XOR/NOR/NAND/AND_NOT/NOT_AND/XNOR の全8パターンで
/// 最終ターゲットを生成して super_hunk_algo の gap_closure と mono_ratio を測定する。
///
/// u4ヒストグラム: 各バイトを上位4ビット(high nibble)と下位4ビット(low nibble)に分割し
/// 16エントリ (nibble値 0..15) でカウントする。
///
/// E66との違い:
///   - u8(256エントリ) → u4(16エントリ)
///   - 単一ゲート → gate1(NOT_AND) で中間FP、gate2(全8種) で最終ターゲット

use std::collections::HashSet;
use std::fs;

// ────────────────────────────────────────────────────────────────────────────
const DATASET:  &str = "artifacts/bitrag/experiment-38/rust_ui_dataset";
const GOLD_DIR: &str = "artifacts/bitrag/experiment-59/gold";
const OUT_DIR:  &str = "artifacts/bitrag/experiment-67/gate1-NOT_AND/results";

const FILES: &[&str] = &[
    "type-ascription",
    "type-check-defaults",
    "type-unsatisfiable",
    "typeid-consistency",
    "verbose",
];

// E66参照値 (u8 単一ゲート)
const E66_AND_GAP:     &[f64] = &[-10.269, -55.083,  -8.994, -0.021, -32.731];
const E66_NOT_AND_GAP: &[f64] = &[ -1.573,  -9.141,  -2.554, -3.511,  -4.438];

// ────────────────────────────────────────────────────────────────────────────
// u4 ヒストグラム (16エントリ)
// 各バイトから上位nibbleと下位nibbleを抽出してカウント
// ────────────────────────────────────────────────────────────────────────────
fn u4_hist(code: &str) -> [i64; 16] {
    let mut h = [0i64; 16];
    for b in code.bytes() {
        h[(b >> 4) as usize]  += 1;  // high nibble (0..15)
        h[(b & 0xF) as usize] += 1;  // low  nibble (0..15)
    }
    h
}

fn l2_16(a: &[i64; 16], b: &[i64; 16]) -> f64 {
    a.iter().zip(b.iter()).map(|(x, y)| (*x - *y).pow(2) as f64).sum::<f64>().sqrt()
}

fn or_max_16(a: &[i64; 16], b: &[i64; 16]) -> [i64; 16] {
    let mut r = [0i64; 16];
    for i in 0..16 { r[i] = a[i].max(b[i]); }
    r
}

// ────────────────────────────────────────────────────────────────────────────
// ビット演算 (presence ベース)
// ────────────────────────────────────────────────────────────────────────────
fn gate_op(pa: bool, pb: bool, op: &str) -> bool {
    match op {
        "AND"     => pa && pb,
        "OR"      => pa || pb,
        "XOR"     => pa ^ pb,
        "NOR"     => !pa && !pb,
        "NAND"    => !(pa && pb),
        "AND_NOT" => pa && !pb,
        "NOT_AND" => !pa && pb,
        "XNOR"    => !(pa ^ pb),
        _         => false,
    }
}

// gate1でAからBへの中間FP、gate2で中間FPからCへのターゲットを生成
// A = buggy u4 hist, B = gold_vocab u4 hist
// 中間FP = gate1(A, B) → C_mid
// ターゲット = gate2(A, C_mid)
fn bitop_target_u4_2stage(
    buggy: &[i64; 16],
    gold_vocab: &[i64; 16],
    gate1: &str,
    gate2: &str,
) -> [i64; 16] {
    // gate1で中間フィンガープリントを生成
    let mut mid = [0i64; 16];
    for i in 0..16 {
        let pa = buggy[i] > 0;
        let pb = gold_vocab[i] > 0;
        if gate_op(pa, pb, gate1) {
            mid[i] = if gate1 == "NOR" || gate1 == "NAND" {
                1
            } else {
                buggy[i].max(gold_vocab[i])
            };
        }
    }

    // gate2で最終ターゲットを生成 (buggy と 中間FP)
    let mut tgt = [0i64; 16];
    for i in 0..16 {
        let pa = buggy[i] > 0;
        let pm = mid[i] > 0;
        if gate_op(pa, pm, gate2) {
            tgt[i] = if gate2 == "NOR" || gate2 == "NAND" {
                1
            } else {
                buggy[i].max(mid[i])
            };
        }
    }
    tgt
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

// super_hunk_algo: u4ヒストグラム版
fn super_hunk_algo_u4(ops: &[DiffOp], mut hunks: Vec<Vec<usize>>, target: &[i64; 16]) -> Vec<Vec<usize>> {
    loop {
        let states = states_from_hunks(ops, &hunks);
        let ds: Vec<f64> = states.iter().map(|s| l2_16(&u4_hist(s), target)).collect();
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

fn gap_closure_u4(buggy: &[i64; 16], target: &[i64; 16], gold: &[i64; 16]) -> f64 {
    let d_b = l2_16(buggy, gold);
    let d_t = l2_16(target, gold);
    1.0 - d_t / d_b.max(1.0)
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

    // gold FP を先読み (leave-one-out用)
    let gold_fps: Vec<(String, [i64; 16])> = FILES.iter().map(|&name| {
        let src = fs::read_to_string(format!("{GOLD_DIR}/{name}.rs")).unwrap_or_default();
        (name.to_string(), u4_hist(&src))
    }).collect();

    // 結果テーブル: [file][op] → (gap_closure, mono_ratio, sh_count)
    let mut table: Vec<Vec<(f64, f64, usize)>> = Vec::new();

    for (fi, &name) in FILES.iter().enumerate() {
        println!("\n{}", "=".repeat(72));
        println!("FILE: {name}");
        println!("{}", "=".repeat(72));

        let buggy_raw = fs::read_to_string(format!("{DATASET}/{name}.rs")).unwrap_or_default();
        let buggy     = strip_annotations(&buggy_raw);
        let true_gold = fs::read_to_string(format!("{GOLD_DIR}/{name}.rs")).unwrap_or_default();

        let buggy_fp     = u4_hist(&buggy);
        let true_gold_fp = u4_hist(&true_gold);

        // leave-one-out gold vocab (u4)
        let gold_vocab: [i64; 16] = gold_fps.iter().enumerate()
            .filter(|(i, _)| *i != fi)
            .fold([0i64; 16], |acc, (_, (_, fp))| or_max_16(&acc, fp));

        let gold_lines:  Vec<&str> = true_gold.lines().collect();
        let buggy_lines: Vec<&str> = buggy.lines().collect();
        let ops_diff = lcs_diff(&buggy_lines, &gold_lines);
        let hunks    = group_hunks(&ops_diff);
        let n_raw    = hunks.len();

        let buggy_d = l2_16(&buggy_fp, &true_gold_fp);

        println!("  [ref] dist_u4(buggy,gold)={buggy_d:.1}  raw_hunks={n_raw}");
        println!("  [ref] E66 NOT_AND gc={:+.3}  E66 AND gc={:+.3}",
                 E66_NOT_AND_GAP[fi], E66_AND_GAP[fi]);

        // gate1 = NOT_AND で中間FP生成
        let mut mid_fp = [0i64; 16];
        for i in 0..16 {
            let pa = buggy_fp[i] > 0;
            let pb = gold_vocab[i] > 0;
            if !pa && pb {  // NOT_AND
                mid_fp[i] = buggy_fp[i].max(gold_vocab[i]);
            }
        }
        let n_mid = mid_fp.iter().filter(|&&v| v > 0).count();
        println!("  gate1=NOT_AND → mid_fp nibbles active={n_mid}/16");

        let mut row: Vec<(f64, f64, usize)> = Vec::new();

        for &gate2 in OPS {
            let target = bitop_target_u4_2stage(&buggy_fp, &gold_vocab, "NOT_AND", gate2);
            let gc     = gap_closure_u4(&buggy_fp, &target, &true_gold_fp);
            let n_pres = target.iter().filter(|&&v| v > 0).count();

            let sh      = super_hunk_algo_u4(&ops_diff, hunks.clone(), &target);
            let path_st = states_from_hunks(&ops_diff, &sh);
            let path_ds: Vec<f64> = path_st.iter()
                .map(|s| l2_16(&u4_hist(s), &true_gold_fp))
                .collect();
            let mono    = mono_ratio(&path_ds);
            let nm_cnt  = path_ds.windows(2).filter(|w| w[1] > w[0]).count();

            let nm_mark = if nm_cnt > 0 { format!("NM={nm_cnt}") } else { "✓".to_string() };
            println!("  gate2={:8}  gc={:+.3}  pres={:2}/16  sh={:>2}  mono={:.2}  {}",
                     gate2, gc, n_pres, sh.len(), mono, nm_mark);

            row.push((gc, mono, sh.len()));
        }

        table.push(row);
    }

    // ── summary.md ────────────────────────────────────────────────────────
    let mut md = String::new();
    md.push_str("# E67 サマリー: u4ニブルヒスト + gate1=NOT_AND → gate2全8種\n\n");
    md.push_str("## 実験設定\n\n");
    md.push_str("- **粒度**: u4（ニブル、16エントリ）各バイトを上位4ビット+下位4ビットに分割\n");
    md.push_str("- **gate1**: NOT_AND（¬A ∧ B）で buggy+gold_vocab → 中間フィンガープリント\n");
    md.push_str("- **gate2**: AND/OR/XOR/NOR/NAND/AND_NOT/NOT_AND/XNOR の全8パターン\n");
    md.push_str("- **参照**: E66（u8単一ゲート）の NOT_AND / AND 結果を並記\n\n");

    md.push_str("## gap closure (> 0 = 正解方向)\n\n");
    md.push_str("| gate2 | 真理値表 | ascription | check-def | unsatisf | typeid | verbose | 平均 |\n");
    md.push_str("|------|---------|-----------|----------|---------|--------|--------|------|\n");

    // 参照値
    {
        let avg66_na = E66_NOT_AND_GAP.iter().sum::<f64>() / E66_NOT_AND_GAP.len() as f64;
        let avg66_a  = E66_AND_GAP.iter().sum::<f64>()     / E66_AND_GAP.len()     as f64;
        md.push_str(&format!(
            "| *E66 NOT_AND(u8)* | *(参照)* | {:+.3} | {:+.3} | {:+.3} | {:+.3} | {:+.3} | {:+.3} |\n",
            E66_NOT_AND_GAP[0], E66_NOT_AND_GAP[1], E66_NOT_AND_GAP[2],
            E66_NOT_AND_GAP[3], E66_NOT_AND_GAP[4], avg66_na
        ));
        md.push_str(&format!(
            "| *E66 AND(u8)*     | *(参照)* | {:+.3} | {:+.3} | {:+.3} | {:+.3} | {:+.3} | {:+.3} |\n",
            E66_AND_GAP[0], E66_AND_GAP[1], E66_AND_GAP[2],
            E66_AND_GAP[3], E66_AND_GAP[4], avg66_a
        ));
        md.push_str("|---|---|---|---|---|---|---|---|\n");
    }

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

    md.push_str("\n## super-hunk マージ数\n\n");
    md.push_str("| gate2 | ascription | check-def | unsatisf | typeid | verbose |\n");
    md.push_str("|------|-----------|----------|---------|--------|--------|\n");
    for (oi, &op) in OPS.iter().enumerate() {
        let sh_counts: Vec<usize> = table.iter().map(|row| row[oi].2).collect();
        md.push_str(&format!(
            "| {} | {} | {} | {} | {} | {} |\n",
            op, sh_counts[0], sh_counts[1], sh_counts[2], sh_counts[3], sh_counts[4]
        ));
    }

    let sum_path = format!("{OUT_DIR}/summary.md");
    fs::write(&sum_path, &md).unwrap();
    println!("\n✓ summary → {sum_path}");
    println!("✓ E67 gate1=NOT_AND 完了");
}
