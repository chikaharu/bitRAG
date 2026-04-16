/// E67: u4ニブル二段ゲートパイプライン解析
///
/// gate1 = NAND: buggy_nibble_presence と gold_vocab_nibble_presence から
///              中間フィンガープリントを生成
/// gate2 = 全8種: 中間フィンガープリントと gold_vocab_nibble_presence から
///              最終ターゲットを生成
///
/// u4ヒストグラム: 各バイトを上位4bit(高ニブル)と下位4bit(低ニブル)に分割し
///                16エントリのヒストグラムを構築する
///
/// E66では全ゲートが負のgap closureだったが、u4粒度＋二段パイプラインでの改善を検証する

use std::collections::HashSet;
use std::fs;

const DATASET:  &str = "artifacts/bitrag/experiment-38/rust_ui_dataset";
const GOLD_DIR: &str = "artifacts/bitrag/experiment-59/gold";
const OUT_DIR:  &str = "artifacts/bitrag/experiment-67/gate1-NAND/results";

const FILES: &[&str] = &[
    "type-ascription",
    "type-check-defaults",
    "type-unsatisfiable",
    "typeid-consistency",
    "verbose",
];

const OPS: &[&str] = &["AND", "OR", "XOR", "NOR", "NAND", "AND_NOT", "NOT_AND", "XNOR"];

// ────────────────────────────────────────────────────────────────────────────
// u4 ヒストグラム (16エントリ)
// 各バイトを高ニブル(bits7-4)と低ニブル(bits3-0)に分割してカウント
// ────────────────────────────────────────────────────────────────────────────
fn u4_hist(code: &str) -> [i64; 16] {
    let mut h = [0i64; 16];
    for b in code.bytes() {
        h[(b >> 4) as usize]  += 1;
        h[(b & 0x0F) as usize] += 1;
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
// ビット演算ヘルパー
// ────────────────────────────────────────────────────────────────────────────
fn apply_gate(pa: bool, pb: bool, op: &str) -> bool {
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

// NOR と NAND は両方不在の場合も選択するため freq=1 を割り当てる
// XNOR は (1,1) と (0,0) を選ぶが、max(A,B) が 0 になる(0,0)ケースは
// E66 と整合させ max(A,B) = 0 のままにする（E66 の bitop_target と同仕様）
fn is_nor_like(op: &str) -> bool {
    op == "NOR" || op == "NAND"
}

// gate1=NAND: buggy と gold_vocab から中間フィンガープリントを生成
fn gate1_nand(buggy: &[i64; 16], gold_vocab: &[i64; 16]) -> [i64; 16] {
    let mut r = [0i64; 16];
    for i in 0..16 {
        let pa = buggy[i] > 0;
        let pb = gold_vocab[i] > 0;
        if apply_gate(pa, pb, "NAND") {
            r[i] = if is_nor_like("NAND") { 1 } else { buggy[i].max(gold_vocab[i]) };
        }
    }
    r
}

// gate2: 中間フィンガープリントと gold_vocab から最終ターゲットを生成
fn gate2_target(inter: &[i64; 16], gold_vocab: &[i64; 16], op: &str) -> [i64; 16] {
    let mut r = [0i64; 16];
    for i in 0..16 {
        let pa = inter[i] > 0;
        let pb = gold_vocab[i] > 0;
        if apply_gate(pa, pb, op) {
            r[i] = if is_nor_like(op) { 1 } else { inter[i].max(gold_vocab[i]) };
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
// LCS diff + super-hunk (u4用)
// ────────────────────────────────────────────────────────────────────────────
#[derive(Debug, Clone)]
enum DiffOp { Keep(String), Delete(String), Insert(String) }

fn lcs_diff(old: &[&str], new: &[&str]) -> Vec<DiffOp> {
    let m = old.len(); let n = new.len();
    let mut dp = vec![vec![0usize; n+1]; m+1];
    for i in (0..m).rev() {
        for j in (0..n).rev() {
            dp[i][j] = if old[i]==new[j] { dp[i+1][j+1]+1 }
                       else { dp[i+1][j].max(dp[i][j+1]) };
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

// super_hunk_algo: u4ヒストグラムを使用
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

    // gold fingerprints (u4)
    let gold_fps: Vec<(String, [i64; 16])> = FILES.iter().map(|&name| {
        let src = fs::read_to_string(format!("{GOLD_DIR}/{name}.rs")).unwrap_or_default();
        (name.to_string(), u4_hist(&src))
    }).collect();

    // 結果テーブル: [file][op] → (gap_closure, mono_ratio, sh_count)
    let mut table: Vec<Vec<(f64, f64, usize)>> = Vec::new();

    for (fi, &name) in FILES.iter().enumerate() {
        println!("\n{}", "=".repeat(68));
        println!("FILE: {name}");
        println!("{}", "=".repeat(68));

        let buggy_raw = fs::read_to_string(format!("{DATASET}/{name}.rs")).unwrap_or_default();
        let buggy     = strip_annotations(&buggy_raw);
        let true_gold = fs::read_to_string(format!("{GOLD_DIR}/{name}.rs")).unwrap_or_default();

        let buggy_fp      = u4_hist(&buggy);
        let true_gold_fp  = u4_hist(&true_gold);

        // gold_vocab: leave-one-out OR-max
        let gold_vocab: [i64; 16] = gold_fps.iter().enumerate()
            .filter(|(i, _)| *i != fi)
            .fold([0i64; 16], |acc, (_, (_, fp))| or_max_16(&acc, fp));

        let gold_lines:  Vec<&str> = true_gold.lines().collect();
        let buggy_lines: Vec<&str> = buggy.lines().collect();
        let ops_diff = lcs_diff(&buggy_lines, &gold_lines);
        let hunks    = group_hunks(&ops_diff);
        let n_raw    = hunks.len();

        let buggy_d = l2_16(&buggy_fp, &true_gold_fp);
        println!("  dist(buggy,gold)={buggy_d:.1}  raw_hunks={n_raw}");

        // gate1=NAND: 中間フィンガープリント
        let inter_fp = gate1_nand(&buggy_fp, &gold_vocab);
        let inter_pres = inter_fp.iter().filter(|&&v| v > 0).count();
        println!("  [gate1=NAND] intermediate presence={inter_pres}/16");

        let mut row: Vec<(f64, f64, usize)> = Vec::new();

        for &op in OPS {
            let target = gate2_target(&inter_fp, &gold_vocab, op);
            let gc     = gap_closure(&buggy_fp, &target, &true_gold_fp);
            let n_pres = target.iter().filter(|&&v| v > 0).count();

            // super-hunk with u4 distances
            let sh      = super_hunk_algo(&ops_diff, hunks.clone(), &target);
            let path_st = states_from_hunks(&ops_diff, &sh);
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
    md.push_str("# E67 サマリー: u4ニブル二段ゲートパイプライン (gate1=NAND)\n\n");
    md.push_str("## 実験設定\n\n");
    md.push_str("- **粒度**: u4（ニブル）ヒストグラム 16エントリ\n");
    md.push_str("- **gate1**: NAND — buggy_nibble_presence ∧̄ gold_vocab_nibble_presence → 中間フィンガープリント\n");
    md.push_str("- **gate2**: 全8種 — 中間フィンガープリント ×  gold_vocab → 最終ターゲット\n");
    md.push_str("- **距離関数**: L2(u4_hist(state), u4_hist(true_gold))\n\n");

    md.push_str("## gap closure (> 0 = 正解方向)\n\n");
    md.push_str("| gate2演算 | 真理値表 | ascription | check-def | unsatisf | typeid | verbose | 平均 |\n");
    md.push_str("|----------|---------|-----------|----------|---------|--------|--------|------|\n");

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
    md.push_str("| gate2演算 | ascription | check-def | unsatisf | typeid | verbose | 平均 |\n");
    md.push_str("|----------|-----------|----------|---------|--------|--------|------|\n");
    for (oi, &op) in OPS.iter().enumerate() {
        let monos: Vec<f64> = table.iter().map(|row| row[oi].1).collect();
        let avg = monos.iter().sum::<f64>() / monos.len() as f64;
        let fmt = |v: f64| if v >= 1.0 { "1.00 ✓".to_string() } else { format!("{v:.2}") };
        md.push_str(&format!(
            "| {} | {} | {} | {} | {} | {} | {:.2} |\n",
            op, fmt(monos[0]), fmt(monos[1]), fmt(monos[2]), fmt(monos[3]), fmt(monos[4]), avg
        ));
    }

    md.push_str("\n## super-hunk 数\n\n");
    md.push_str("| gate2演算 | ascription | check-def | unsatisf | typeid | verbose |\n");
    md.push_str("|----------|-----------|----------|---------|--------|--------|\n");
    for (oi, &op) in OPS.iter().enumerate() {
        let shs: Vec<usize> = table.iter().map(|row| row[oi].2).collect();
        md.push_str(&format!(
            "| {} | {} | {} | {} | {} | {} |\n",
            op, shs[0], shs[1], shs[2], shs[3], shs[4]
        ));
    }

    md.push_str("\n## E66比較\n\n");
    md.push_str("E66 (u8, 単段ゲート) では全8演算で平均 gap closure が負（最良 -2.485）。\n");
    md.push_str("本実験 E67 (u4, gate1=NAND + gate2) の結果との差異を上表で確認すること。\n\n");

    let sum_path = format!("{OUT_DIR}/summary.md");
    fs::write(&sum_path, &md).unwrap();
    println!("\n✓ summary → {sum_path}");
    println!("✓ E67/gate1-NAND 完了");
}
