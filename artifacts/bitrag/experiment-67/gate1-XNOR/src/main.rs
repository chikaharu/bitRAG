/// E67: u4ヒストグラム二段ゲートパイプライン解析
///
/// A = buggy の u4 fingerprint (nibble ヒストグラム, 16エントリ)
/// B = gold_vocab の u4 fingerprint (leave-one-out OR)
///
/// 二段ゲートパイプライン:
///   intermediate = gate1(A, B)   ← gate1 = XNOR
///   target       = gate2(intermediate, B)  ← gate2 ∈ 全8種
///
/// gate2: AND / OR / XOR / NOR / NAND / AND_NOT / NOT_AND / XNOR
///
/// u4ヒストグラム: 各バイトの上位4ビット (nibble >> 4) と
///                下位4ビット (nibble & 0xF) を 16エントリに集計

use std::collections::HashSet;
use std::fs;

// ────────────────────────────────────────────────────────────────────────────
const DATASET:  &str = "artifacts/bitrag/experiment-38/rust_ui_dataset";
const GOLD_DIR: &str = "artifacts/bitrag/experiment-59/gold";
const OUT_DIR:  &str = "artifacts/bitrag/experiment-67/gate1-XNOR/results";

const FILES: &[&str] = &[
    "type-ascription",
    "type-check-defaults",
    "type-unsatisfiable",
    "typeid-consistency",
    "verbose",
];

// E66参照値 (u8 単段ゲート結果)
const E66_XNOR_GAP: &[f64] = &[-10.269, -55.083, -8.994, -0.021, -32.731];

// ────────────────────────────────────────────────────────────────────────────
// u4 fingerprint: 16エントリ nibble ヒストグラム
// 各バイトを上位nibble (bits 7-4) と下位nibble (bits 3-0) に分解してカウント
// ────────────────────────────────────────────────────────────────────────────
fn u4_hist(code: &str) -> [i64; 16] {
    let mut h = [0i64; 16];
    for b in code.bytes() {
        h[(b >> 4) as usize]  += 1;   // 上位nibble
        h[(b & 0xF) as usize] += 1;   // 下位nibble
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
// u4 ビット演算ゲート: presence(0/1) を演算し、選択された nibble に freq を割り当て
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
// LCS diff + super-hunk (u4対応: target は [i64; 16])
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

// u4対応 super_hunk_algo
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

    // gold_vocab fingerprints (u4)
    let gold_fps: Vec<(String, [i64; 16])> = FILES.iter().map(|&name| {
        let src = fs::read_to_string(format!("{GOLD_DIR}/{name}.rs")).unwrap_or_default();
        (name.to_string(), u4_hist(&src))
    }).collect();

    // 結果テーブル: [file][op] → (gap_closure, mono_ratio, sh_count)
    let mut table: Vec<Vec<(f64, f64, usize)>> = Vec::new();

    for (fi, &name) in FILES.iter().enumerate() {
        println!("\n{}", "=".repeat(72));
        println!("FILE: {name}");
        println!("gate1=XNOR → intermediate → gate2 × {} ops", OPS.len());
        println!("{}", "=".repeat(72));

        let buggy_raw = fs::read_to_string(format!("{DATASET}/{name}.rs")).unwrap_or_default();
        let buggy     = strip_annotations(&buggy_raw);
        let true_gold = fs::read_to_string(format!("{GOLD_DIR}/{name}.rs")).unwrap_or_default();

        let buggy_fp     = u4_hist(&buggy);
        let true_gold_fp = u4_hist(&true_gold);

        // leave-one-out gold_vocab (u4, OR max)
        let gold_vocab: [i64; 16] = gold_fps.iter().enumerate()
            .filter(|(i, _)| *i != fi)
            .fold([0i64; 16], |acc, (_, (_, fp))| or_max_16(&acc, fp));

        let gold_lines:  Vec<&str> = true_gold.lines().collect();
        let buggy_lines: Vec<&str> = buggy.lines().collect();
        let ops_diff = lcs_diff(&buggy_lines, &gold_lines);
        let hunks    = group_hunks(&ops_diff);
        let n_raw    = hunks.len();

        let buggy_d = l2_16(&buggy_fp, &true_gold_fp);

        // gate1 = XNOR: intermediate fingerprint
        let intermediate = bitop_u4(&buggy_fp, &gold_vocab, "XNOR");
        let n_inter_pres = intermediate.iter().filter(|&&v| v > 0).count();

        println!("  dist(buggy,gold)={buggy_d:.3}  raw_hunks={n_raw}");
        println!("  gate1=XNOR → intermediate nibbles active: {n_inter_pres}/16");
        println!("  [ref] E66-XNOR gc={:+.3}", E66_XNOR_GAP[fi]);
        println!();

        let mut row: Vec<(f64, f64, usize)> = Vec::new();

        for &op in OPS {
            // gate2: target = gate2(intermediate, gold_vocab)
            let target  = bitop_u4(&intermediate, &gold_vocab, op);
            let gc      = gap_closure_u4(&buggy_fp, &target, &true_gold_fp);
            let n_pres  = target.iter().filter(|&&v| v > 0).count();

            // super-hunk with u4 target
            let sh       = super_hunk_algo_u4(&ops_diff, hunks.clone(), &target);
            let path_st  = states_from_hunks(&ops_diff, &sh);
            let path_ds: Vec<f64> = path_st.iter()
                .map(|s| l2_16(&u4_hist(s), &true_gold_fp))
                .collect();
            let mono   = mono_ratio(&path_ds);
            let nm_cnt = path_ds.windows(2).filter(|w| w[1] > w[0]).count();
            let nm_mark = if nm_cnt > 0 { format!("NM={nm_cnt}") } else { "OK".to_string() };

            println!("  gate2={:8}  gc={:+.3}  pres={:2}/16  sh={:>2}  mono={:.2}  {}",
                     op, gc, n_pres, sh.len(), mono, nm_mark);

            row.push((gc, mono, sh.len()));
        }

        table.push(row);
    }

    // ── summary.md ────────────────────────────────────────────────────────
    let mut md = String::new();
    md.push_str("# E67 gate1=XNOR サマリー: u4ニブルヒストグラム二段ゲートパイプライン\n\n");
    md.push_str("## 実験設定\n\n");
    md.push_str("- **粒度**: u4 nibble ヒストグラム (16エントリ)\n");
    md.push_str("- **gate1**: XNOR (buggy ↔ gold_vocab → intermediate)\n");
    md.push_str("- **gate2**: 全8種 (AND/OR/XOR/NOR/NAND/AND_NOT/NOT_AND/XNOR)\n");
    md.push_str("- **ターゲット生成**: target = gate2(intermediate, gold_vocab)\n\n");

    md.push_str("## gap closure (> 0 = 正解方向)\n\n");
    md.push_str("| gate2 | 真理値表 | ascription | check-def | unsatisf | typeid | verbose | 平均 |\n");
    md.push_str("|-------|---------|-----------|----------|---------|--------|--------|------|\n");

    // E66参照行
    {
        let avg = E66_XNOR_GAP.iter().sum::<f64>() / E66_XNOR_GAP.len() as f64;
        md.push_str(&format!(
            "| *E66-XNOR(u8)* | *(参照/単段)* | {:+.3} | {:+.3} | {:+.3} | {:+.3} | {:+.3} | **{:+.3}** |\n",
            E66_XNOR_GAP[0], E66_XNOR_GAP[1], E66_XNOR_GAP[2], E66_XNOR_GAP[3], E66_XNOR_GAP[4], avg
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
    md.push_str("|-------|-----------|----------|---------|--------|--------|\n");
    for (oi, &op) in OPS.iter().enumerate() {
        let monos: Vec<f64> = table.iter().map(|row| row[oi].1).collect();
        let fmt = |v: f64| if v >= 1.0 { "1.00 ✓".to_string() } else { format!("{v:.2}") };
        md.push_str(&format!(
            "| {} | {} | {} | {} | {} | {} |\n",
            op, fmt(monos[0]), fmt(monos[1]), fmt(monos[2]), fmt(monos[3]), fmt(monos[4])
        ));
    }

    md.push_str("\n## super-hunk 数\n\n");
    md.push_str("| gate2 | ascription | check-def | unsatisf | typeid | verbose |\n");
    md.push_str("|-------|-----------|----------|---------|--------|--------|\n");
    for (oi, &op) in OPS.iter().enumerate() {
        let counts: Vec<usize> = table.iter().map(|row| row[oi].2).collect();
        md.push_str(&format!(
            "| {} | {} | {} | {} | {} | {} |\n",
            op, counts[0], counts[1], counts[2], counts[3], counts[4]
        ));
    }

    let sum_path = format!("{OUT_DIR}/summary.md");
    fs::write(&sum_path, &md).unwrap();
    println!("\n✓ summary → {sum_path}");
    println!("✓ E67 gate1=XNOR 完了");
}
