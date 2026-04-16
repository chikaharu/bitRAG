/// E67: u4ニブルヒストグラム + 二段ゲートパイプライン
///
/// 粒度: u4（ニブル, 上位4bit / 下位4bit 各別カウント → 計16エントリ）
///
/// パイプライン:
///   gate1 = NOR(buggy_pres, gold_vocab_pres) → 中間フィンガープリント M
///   gate2 ∈ {AND, OR, XOR, NOR, NAND, AND_NOT, NOT_AND, XNOR}
///       target = gate2(M_pres, gold_pres) → 最終ターゲット
///
/// 評価: super_hunk_algo の gap_closure と mono_ratio を 5ファイル × 8gate2 で計測
///
/// 参照: E66 (u8, 単段ゲート) は全演算が負の gap_closure
///       u4粒度での二段パイプラインが改善をもたらすか検証

use std::collections::HashSet;
use std::fs;

// ────────────────────────────────────────────────────────────────────────────
const DATASET:  &str = "artifacts/bitrag/experiment-38/rust_ui_dataset";
const GOLD_DIR: &str = "artifacts/bitrag/experiment-59/gold";
const OUT_DIR:  &str = "artifacts/bitrag/experiment-67/gate1-NOR/results";

const FILES: &[&str] = &[
    "type-ascription",
    "type-check-defaults",
    "type-unsatisfiable",
    "typeid-consistency",
    "verbose",
];

// E66参照値 (u8, 単段)
const E66_NOR_GC: &[f64] = &[-1.396, -5.067, -2.324, -3.511, -0.315];

// ────────────────────────────────────────────────────────────────────────────
// u4 ヒストグラム: 各バイトの上位4bit + 下位4bit を別々にカウント
// 合計16エントリ (ニブル値 0..=15)
// ────────────────────────────────────────────────────────────────────────────
fn u4_hist(code: &str) -> [i64; 16] {
    let mut h = [0i64; 16];
    for b in code.bytes() {
        let hi = (b >> 4) as usize;   // 上位4bit
        let lo = (b & 0x0F) as usize; // 下位4bit
        h[hi] += 1;
        h[lo] += 1;
    }
    h
}

fn l2_16(a: &[i64; 16], b: &[i64; 16]) -> f64 {
    a.iter().zip(b.iter()).map(|(x, y)| (*x - *y).pow(2) as f64).sum::<f64>().sqrt()
}

fn or_max16(a: &[i64; 16], b: &[i64; 16]) -> [i64; 16] {
    let mut r = [0i64; 16];
    for i in 0..16 { r[i] = a[i].max(b[i]); }
    r
}

// ────────────────────────────────────────────────────────────────────────────
// ビット演算: presence(0/1) を演算し、1の位置に freq = max(A,B) を割り当て
// NOR/NAND の場合は freq=1 (両者不在)
// ────────────────────────────────────────────────────────────────────────────
fn bitop16(a: &[i64; 16], b: &[i64; 16], op: &str) -> [i64; 16] {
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
// LCS diff + super-hunk (u4対応版)
// ────────────────────────────────────────────────────────────────────────────
#[derive(Debug, Clone)]
enum DiffOp { Keep(String), Delete(String), Insert(String) }

fn lcs_diff(old: &[&str], new: &[&str]) -> Vec<DiffOp> {
    let m = old.len(); let n = new.len();
    let mut dp = vec![vec![0usize; n+1]; m+1];
    for i in (0..m).rev() {
        for j in (0..n).rev() {
            dp[i][j] = if old[i] == new[j] { dp[i+1][j+1]+1 } else { dp[i+1][j].max(dp[i][j+1]) };
        }
    }
    let (mut i, mut j) = (0, 0);
    let mut ops = Vec::new();
    while i < m || j < n {
        if i < m && j < n && old[i] == new[j] {
            ops.push(DiffOp::Keep(old[i].to_string())); i+=1; j+=1;
        } else if j < n && (i >= m || dp[i][j+1] >= dp[i+1][j]) {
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

// u4 対応 super_hunk_algo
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

fn gap_closure16(buggy: &[i64; 16], target: &[i64; 16], gold: &[i64; 16]) -> f64 {
    let d_b = l2_16(buggy, gold);
    let d_t = l2_16(target, gold);
    1.0 - d_t / d_b.max(1.0)
}

// ────────────────────────────────────────────────────────────────────────────
const GATE2_OPS: &[&str] = &["AND", "OR", "XOR", "NOR", "NAND", "AND_NOT", "NOT_AND", "XNOR"];

fn main() {
    fs::create_dir_all(OUT_DIR).unwrap();

    // gold フィンガープリント (u4)
    let gold_fps: Vec<(String, [i64; 16])> = FILES.iter().map(|&name| {
        let src = fs::read_to_string(format!("{GOLD_DIR}/{name}.rs")).unwrap_or_default();
        (name.to_string(), u4_hist(&src))
    }).collect();

    // 結果テーブル: [file][gate2_op] → (gap_closure, mono_ratio, sh_count)
    let mut table: Vec<Vec<(f64, f64, usize)>> = Vec::new();

    for (fi, &name) in FILES.iter().enumerate() {
        println!("\n{}", "=".repeat(68));
        println!("FILE: {name}");
        println!("{}", "=".repeat(68));

        let buggy_raw  = fs::read_to_string(format!("{DATASET}/{name}.rs")).unwrap_or_default();
        let buggy      = strip_annotations(&buggy_raw);
        let true_gold  = fs::read_to_string(format!("{GOLD_DIR}/{name}.rs")).unwrap_or_default();

        let buggy_fp     = u4_hist(&buggy);
        let true_gold_fp = gold_fps[fi].1;

        // gold_vocab: leave-one-out OR (他ファイルの gold u4 histの max)
        let gold_vocab: [i64; 16] = gold_fps.iter().enumerate()
            .filter(|(i, _)| *i != fi)
            .fold([0i64; 16], |acc, (_, (_, fp))| or_max16(&acc, fp));

        // diff & hunk
        let gold_lines:  Vec<&str> = true_gold.lines().collect();
        let buggy_lines: Vec<&str> = buggy.lines().collect();
        let ops_diff = lcs_diff(&buggy_lines, &gold_lines);
        let hunks    = group_hunks(&ops_diff);
        let n_raw    = hunks.len();

        let buggy_d = l2_16(&buggy_fp, &true_gold_fp);
        println!("  [ref] dist_u4(buggy,gold)={buggy_d:.1}  raw_hunks={n_raw}");
        println!("  [ref] E66-NOR gc={:+.3}", E66_NOR_GC[fi]);

        // ── gate1 = NOR ──────────────────────────────────────────────────
        // 中間フィンガープリント M: NOR(buggy_pres, gold_vocab_pres)
        let mid_fp = bitop16(&buggy_fp, &gold_vocab, "NOR");
        let mid_pres = mid_fp.iter().filter(|&&v| v > 0).count();
        println!("  [gate1=NOR] mid_pres={mid_pres}/16");

        let mut row: Vec<(f64, f64, usize)> = Vec::new();

        for &gate2 in GATE2_OPS {
            // gate2: target = gate2(M_pres, gold_vocab_pres)
            // NOTE: true_gold_fp is evaluation-only (gap_closure/l2 distance); never used in target synthesis
            let target = bitop16(&mid_fp, &gold_vocab, gate2);
            let gc     = gap_closure16(&buggy_fp, &target, &true_gold_fp);
            let n_pres = target.iter().filter(|&&v| v > 0).count();

            // super-hunk (u4)
            let sh      = super_hunk_algo_u4(&ops_diff, hunks.clone(), &target);
            let path_st = states_from_hunks(&ops_diff, &sh);
            let path_ds: Vec<f64> = path_st.iter()
                .map(|s| l2_16(&u4_hist(s), &true_gold_fp))
                .collect();
            let mono   = mono_ratio(&path_ds);
            let nm_cnt = path_ds.windows(2).filter(|w| w[1] > w[0]).count();
            let nm_mark = if nm_cnt > 0 { format!("NM={nm_cnt}") } else { "OK".to_string() };

            println!("    gate2={:8}  gc={:+.3}  pres={:2}/16  sh={:>2}  mono={:.2}  {}",
                     gate2, gc, n_pres, sh.len(), mono, nm_mark);

            row.push((gc, mono, sh.len()));
        }

        table.push(row);
    }

    // ── summary.md ────────────────────────────────────────────────────────
    let mut md = String::new();
    md.push_str("# E67 gate1=NOR サマリー: u4ニブルヒストグラム二段ゲートパイプライン\n\n");
    md.push_str("## 実験設定\n\n");
    md.push_str("- **粒度**: u4（ニブル, 16エントリ）\n");
    md.push_str("- **gate1**: NOR(buggy_pres, gold_vocab_pres) → 中間フィンガープリント M\n");
    md.push_str("- **gate2**: 全8種 → 最終ターゲット T\n");
    md.push_str("- **評価**: l2距離(u4) による gap_closure と super_hunk_algo の mono_ratio\n\n");

    md.push_str("## gap closure (> 0 = 正解方向)\n\n");
    md.push_str("| gate2 | ascription | check-def | unsatisf | typeid | verbose | 平均 |\n");
    md.push_str("|-------|-----------|----------|---------|--------|--------|------|\n");

    // E66-NOR 参照行
    {
        let avg = E66_NOR_GC.iter().sum::<f64>() / E66_NOR_GC.len() as f64;
        md.push_str(&format!(
            "| *E66-NOR(u8,単段)* | {:+.3} | {:+.3} | {:+.3} | {:+.3} | {:+.3} | *{:+.3}* |\n",
            E66_NOR_GC[0], E66_NOR_GC[1], E66_NOR_GC[2], E66_NOR_GC[3], E66_NOR_GC[4], avg
        ));
        md.push_str("|---|---|---|---|---|---|---|\n");
    }

    for (oi, &op) in GATE2_OPS.iter().enumerate() {
        let gcs: Vec<f64> = table.iter().map(|row| row[oi].0).collect();
        let avg = gcs.iter().sum::<f64>() / gcs.len() as f64;
        md.push_str(&format!(
            "| **{}** | {:+.3} | {:+.3} | {:+.3} | {:+.3} | {:+.3} | **{:+.3}** |\n",
            op, gcs[0], gcs[1], gcs[2], gcs[3], gcs[4], avg
        ));
    }

    md.push_str("\n## super-hunk 単調率\n\n");
    md.push_str("| gate2 | ascription | check-def | unsatisf | typeid | verbose |\n");
    md.push_str("|-------|-----------|----------|---------|--------|--------|\n");
    for (oi, &op) in GATE2_OPS.iter().enumerate() {
        let monos: Vec<f64> = table.iter().map(|row| row[oi].1).collect();
        let fmt = |v: f64| if v >= 1.0 { "1.00 ✓".to_string() } else { format!("{v:.2}") };
        md.push_str(&format!(
            "| {} | {} | {} | {} | {} | {} |\n",
            op, fmt(monos[0]), fmt(monos[1]), fmt(monos[2]), fmt(monos[3]), fmt(monos[4])
        ));
    }

    // 最良ゲート組み合わせ
    md.push_str("\n## 最良 gate2 (平均 gap_closure 降順)\n\n");
    md.push_str("| rank | gate2 | avg_gc |\n");
    md.push_str("|------|-------|--------|\n");
    let mut ranked: Vec<(usize, f64)> = GATE2_OPS.iter().enumerate().map(|(oi, _)| {
        let avg = table.iter().map(|row| row[oi].0).sum::<f64>() / table.len() as f64;
        (oi, avg)
    }).collect();
    ranked.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap());
    for (rank, (oi, avg)) in ranked.iter().enumerate() {
        md.push_str(&format!("| {} | {} | {:+.3} |\n", rank+1, GATE2_OPS[*oi], avg));
    }

    let sum_path = format!("{OUT_DIR}/summary.md");
    fs::write(&sum_path, &md).unwrap();
    println!("\n✓ summary → {sum_path}");
    println!("✓ E67 gate1=NOR 完了");
}
