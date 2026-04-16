/// E67: u4 ニブルヒストグラム × gate1=OR → gate2全8種 網羅解析
///
/// u4 (nibble) ヒストグラム: 各バイトを上位4ビット・下位4ビットに分解し
/// 16エントリのヒストグラムを生成する。
///
/// パイプライン:
///   A  = buggy nibble histogram
///   B  = gold_vocab nibble histogram (leave-one-out OR-max)
///   M  = gate1(A, B) where gate1=OR  → 中間フィンガープリント
///   T  = gate2(M, B) where gate2 ∈ {AND/OR/XOR/NOR/NAND/AND_NOT/NOT_AND/XNOR}
///
/// 各 gate2 ターゲット T で super_hunk_algo を実行し
/// gap_closure と mono_ratio を測定する。

use std::collections::HashSet;
use std::fs;

// ────────────────────────────────────────────────────────────────────────────
const DATASET:  &str = "artifacts/bitrag/experiment-38/rust_ui_dataset";
const GOLD_DIR: &str = "artifacts/bitrag/experiment-59/gold";
const OUT_DIR:  &str = "artifacts/bitrag/experiment-67/gate1-OR/results";

const FILES: &[&str] = &[
    "type-ascription",
    "type-check-defaults",
    "type-unsatisfiable",
    "typeid-consistency",
    "verbose",
];

// 参照値 (E63/E64/E65a/E66-OR)
const E63_GAP:  &[f64] = &[-0.014, -0.384,  0.000,  0.000, -0.110];
const E64_GAP:  &[f64] = &[-0.382, -7.233, -0.618, -0.002, -4.393];
const E65A_GAP: &[f64] = &[-0.000, -0.067, -0.001, -0.007,  0.000];
const E66_OR_GAP: &[f64] = &[-10.310, -55.674, -9.075, -0.016, -33.145];

// ────────────────────────────────────────────────────────────────────────────
// u4 ニブルヒストグラム (16エントリ)
// 各バイトを上位ニブル(byte>>4)と下位ニブル(byte&0xF)に分解してカウント
// ────────────────────────────────────────────────────────────────────────────
fn u4_hist(code: &str) -> [i64; 16] {
    let mut h = [0i64; 16];
    for b in code.bytes() {
        h[(b >> 4) as usize]  += 1;
        h[(b & 0xF) as usize] += 1;
    }
    h
}

fn l2_16(a: &[i64; 16], b: &[i64; 16]) -> f64 {
    a.iter().zip(b.iter()).map(|(x, y)| (*x - *y).pow(2) as f64).sum::<f64>().sqrt()
}

// OR-max: 各エントリの最大値
fn or_max_16(a: &[i64; 16], b: &[i64; 16]) -> [i64; 16] {
    let mut r = [0i64; 16];
    for i in 0..16 { r[i] = a[i].max(b[i]); }
    r
}

// ────────────────────────────────────────────────────────────────────────────
// gate1=OR: buggy と gold_vocab の presence OR を取り、freq=max(A,B) を割り当て
// ────────────────────────────────────────────────────────────────────────────
fn gate1_or(a: &[i64; 16], b: &[i64; 16]) -> [i64; 16] {
    let mut r = [0i64; 16];
    for i in 0..16 {
        let pa = a[i] > 0;
        let pb = b[i] > 0;
        if pa || pb {
            r[i] = a[i].max(b[i]);
        }
    }
    r
}

// ────────────────────────────────────────────────────────────────────────────
// gate2: 中間フィンガープリント M と gold_vocab B の presence 演算
// 1 の位置に freq = max(M, B) を割り当て
// ────────────────────────────────────────────────────────────────────────────
fn gate2_target(
    m: &[i64; 16],  // 中間フィンガープリント (gate1出力)
    b: &[i64; 16],  // gold_vocab freq
    op: &str,
) -> [i64; 16] {
    let mut r = [0i64; 16];
    for i in 0..16 {
        let pm = m[i] > 0;
        let pb = b[i] > 0;
        let sel = match op {
            "AND"     => pm && pb,
            "OR"      => pm || pb,
            "XOR"     => pm ^ pb,
            "NOR"     => !pm && !pb,
            "NAND"    => !(pm && pb),
            "AND_NOT" => pm && !pb,
            "NOT_AND" => !pm && pb,
            "XNOR"    => !(pm ^ pb),
            _         => false,
        };
        if sel {
            r[i] = if op == "NOR" || op == "NAND" { 1 } else { m[i].max(b[i]) };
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
// LCS diff + super-hunk (u4 対応)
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

// super_hunk_algo: u4ヒストグラムでの距離を使用
fn super_hunk_algo(ops: &[DiffOp], mut hunks: Vec<Vec<usize>>, target: &[i64; 16]) -> Vec<Vec<usize>> {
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

fn gap_closure(buggy: &[i64; 16], target: &[i64; 16], gold: &[i64; 16]) -> f64 {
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
        "AND_NOT" => "(0,0)→0 (0,1)→0 (1,0)→1 (1,1)→0  [M∧¬B]",
        "NOT_AND" => "(0,0)→0 (0,1)→1 (1,0)→0 (1,1)→0  [¬M∧B]",
        "XNOR"    => "(0,0)→1 (0,1)→0 (1,0)→0 (1,1)→1  [M⊙B]",
        _ => "",
    }
}

fn main() {
    fs::create_dir_all(OUT_DIR).unwrap();

    // gold fingerprints (u4)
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

        // leave-one-out gold_vocab (u4, OR-max)
        let gold_vocab: [i64; 16] = gold_fps.iter().enumerate()
            .filter(|(i, _)| *i != fi)
            .fold([0i64; 16], |acc, (_, (_, fp))| or_max_16(&acc, fp));

        // gate1=OR: 中間フィンガープリント
        let intermediate = gate1_or(&buggy_fp, &gold_vocab);

        let gold_lines:  Vec<&str> = true_gold.lines().collect();
        let buggy_lines: Vec<&str> = buggy.lines().collect();
        let ops_diff = lcs_diff(&buggy_lines, &gold_lines);
        let hunks    = group_hunks(&ops_diff);
        let n_raw    = hunks.len();

        let buggy_d = l2_16(&buggy_fp, &true_gold_fp);

        println!("  [ref] dist(buggy,gold)_u4={buggy_d:.3}  raw_hunks={n_raw}");
        println!("  [ref] E63 gc={:+.3}  E64 gc={:+.3}  E65a gc={:+.3}  E66-OR gc={:+.3}",
                 E63_GAP[fi], E64_GAP[fi], E65A_GAP[fi], E66_OR_GAP[fi]);

        // gate1=OR intermediate stats
        let inter_pres = intermediate.iter().filter(|&&v| v > 0).count();
        println!("  [gate1=OR] intermediate pres={inter_pres}/16");

        let mut row: Vec<(f64, f64, usize)> = Vec::new();

        for &op in OPS {
            let target = gate2_target(&intermediate, &gold_vocab, op);
            let gc     = gap_closure(&buggy_fp, &target, &true_gold_fp);
            let n_pres = target.iter().filter(|&&v| v > 0).count();

            let sh       = super_hunk_algo(&ops_diff, hunks.clone(), &target);
            let path_st  = states_from_hunks(&ops_diff, &sh);
            let path_ds: Vec<f64> = path_st.iter()
                .map(|s| l2_16(&u4_hist(s), &true_gold_fp))
                .collect();
            let mono   = mono_ratio(&path_ds);
            let nm_cnt = path_ds.windows(2).filter(|w| w[1] > w[0]).count();

            let nm_mark = if nm_cnt > 0 { format!("NM={nm_cnt}") } else { "✓".to_string() };
            println!("  gate2={:8}  gc={:+.4}  pres={:2}/16  sh={:>2}  mono={:.2}  {}",
                     op, gc, n_pres, sh.len(), mono, nm_mark);

            row.push((gc, mono, sh.len()));
        }

        table.push(row);
    }

    // ── summary.md ────────────────────────────────────────────────────────
    let mut md = String::new();
    md.push_str("# E67 gate1=OR サマリー: u4ニブルヒストグラム × 全gate2網羅解析\n\n");
    md.push_str("## 実験設定\n\n");
    md.push_str("- **粒度**: u4 (nibble) — 各バイトを上位/下位4ビットに分解、16エントリのヒストグラム\n");
    md.push_str("- **gate1**: OR — buggy と gold_vocab の presence OR で中間フィンガープリント生成\n");
    md.push_str("- **gate2**: 全8種（AND/OR/XOR/NOR/NAND/AND_NOT/NOT_AND/XNOR）\n");
    md.push_str("- **距離**: L2(u4_hist)\n\n");
    md.push_str("## gap closure (> 0 = 正解方向)\n\n");

    md.push_str("| gate2演算 | 真理値表 | ascription | check-def | unsatisf | typeid | verbose | 平均 |\n");
    md.push_str("|----------|---------|-----------|----------|---------|--------|--------|------|\n");

    // 参照値行
    let ref_rows: &[(&str, &[f64])] = &[
        ("E63(rustc)",  E63_GAP),
        ("E64(¬A∧B)",   E64_GAP),
        ("E65a(A∧¬B)",  E65A_GAP),
        ("E66-OR(u8)",  E66_OR_GAP),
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
            "| **{}** | {} | {:+.4} | {:+.4} | {:+.4} | {:+.4} | {:+.4} | **{:+.4}** |\n",
            op, tt, gcs[0], gcs[1], gcs[2], gcs[3], gcs[4], avg
        ));
    }

    md.push_str("\n## super-hunk 単調率\n\n");
    md.push_str("| gate2演算 | ascription | check-def | unsatisf | typeid | verbose |\n");
    md.push_str("|----------|-----------|----------|---------|--------|--------|\n");
    for (oi, &op) in OPS.iter().enumerate() {
        let monos: Vec<f64> = table.iter().map(|row| row[oi].1).collect();
        let fmt = |v: f64| if v >= 1.0 { "1.00 ✓".to_string() } else { format!("{v:.2}") };
        md.push_str(&format!(
            "| {} | {} | {} | {} | {} | {} |\n",
            op, fmt(monos[0]), fmt(monos[1]), fmt(monos[2]), fmt(monos[3]), fmt(monos[4])
        ));
    }

    md.push_str("\n## super-hunk 数\n\n");
    md.push_str("| gate2演算 | ascription | check-def | unsatisf | typeid | verbose |\n");
    md.push_str("|----------|-----------|----------|---------|--------|--------|\n");
    for (oi, &op) in OPS.iter().enumerate() {
        let shcs: Vec<usize> = table.iter().map(|row| row[oi].2).collect();
        md.push_str(&format!(
            "| {} | {} | {} | {} | {} | {} |\n",
            op, shcs[0], shcs[1], shcs[2], shcs[3], shcs[4]
        ));
    }

    let sum_path = format!("{OUT_DIR}/summary.md");
    fs::write(&sum_path, &md).unwrap();
    println!("\n✓ summary → {sum_path}");
    println!("✓ E67 gate1=OR 完了");
}
