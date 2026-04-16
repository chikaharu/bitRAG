/// E64: 補集合虚構挿入理論
///
/// ユーザーの洞察:
///   「提案が存在しない虚空の穴を、トークンの組み合わせで最もらしいものを計算する
///    = 補集合、ORしてから NOT」
///
/// 設計:
///   1. gold_vocab_fp = 全 gold ファイルのバイト頻度 OR (leave-one-out)
///   2. complement_fp[b] = gold_vocab_fp[b]  (if buggy_fp[b] == 0)
///                       = 0                 (if buggy_fp[b] > 0)
///      = "gold に登場するが buggy には欠けているバイト"
///   3. fictional_target = buggy_fp + complement_fp  (虚空を補完)
///   4. super-hunk 探索を fictional_target で実行
///   5. 真の gold fingerprint との単調率を計測
///   6. E63 の gap closure と比較

use plotters::prelude::*;
use std::collections::HashSet;
use std::fs;

// ────────────────────────────────────────────────────────────────────────────
const DATASET:  &str = "artifacts/bitrag/experiment-38/rust_ui_dataset";
const GOLD_DIR: &str = "artifacts/bitrag/experiment-59/gold";
const OUT_DIR:  &str = "artifacts/bitrag/experiment-64/results";

const FILES: &[&str] = &[
    "type-ascription",
    "type-check-defaults",
    "type-unsatisfiable",
    "typeid-consistency",
    "verbose",
];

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
fn add_fp(a: &[i64; 256], b: &[i64; 256]) -> [i64; 256] {
    let mut r = [0i64; 256];
    for i in 0..256 { r[i] = a[i] + b[i]; }
    r
}

/// OR 演算: 各バイト位置の max を取る（union of presence）
fn or_fp(a: &[i64; 256], b: &[i64; 256]) -> [i64; 256] {
    let mut r = [0i64; 256];
    for i in 0..256 { r[i] = a[i].max(b[i]); }
    r
}

/// NOT(buggy) ∩ gold_vocab: buggy に存在しないが gold_vocab に存在するバイトの頻度
fn complement_fp(buggy: &[i64; 256], gold_vocab: &[i64; 256]) -> [i64; 256] {
    let mut r = [0i64; 256];
    for i in 0..256 {
        if buggy[i] == 0 { r[i] = gold_vocab[i]; }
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
// LCS diff + super-hunk (E62/E63 再利用)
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

fn super_hunk(ops: &[DiffOp], mut hunks: Vec<Vec<usize>>, target: &[i64; 256]) -> Vec<Vec<usize>> {
    loop {
        let states = states_from_hunks(ops, &hunks);
        let ds: Vec<f64> = states.iter().map(|s| l2_256(&u8_hist(s), target)).collect();
        let nm = ds.windows(2).position(|w| w[1] > w[0]);
        match nm {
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

// ────────────────────────────────────────────────────────────────────────────
// バイト存在マップ (0/1)
// ────────────────────────────────────────────────────────────────────────────
fn presence(fp: &[i64; 256]) -> [bool; 256] {
    let mut p = [false; 256];
    for i in 0..256 { p[i] = fp[i] > 0; }
    p
}

// ────────────────────────────────────────────────────────────────────────────
// プロット: super-hunk 軌跡 (vs true gold) + 参考線
// ────────────────────────────────────────────────────────────────────────────
fn plot_trajectory(
    filename: &str,
    buggy_d:  f64,
    compl_d:  f64,
    path_ds:  &[f64],
) -> Result<(), Box<dyn std::error::Error>> {
    let path = format!("{OUT_DIR}/{filename}_compl.png");
    let (w, h) = (900u32, 380u32);
    let margin = 40u32;
    let pw = w - margin*2; let ph = h - margin*2;

    let root = BitMapBackend::new(&path, (w, h)).into_drawing_area();
    root.fill(&WHITE)?;

    let max_y = path_ds.iter().cloned().fold(buggy_d.max(compl_d), f64::max) * 1.1 + 1.0;
    let n = path_ds.len();

    let px = |step: usize| -> i32 {
        margin as i32 + (step as f64 / (n.max(2)-1) as f64 * pw as f64) as i32
    };
    let py = |v: f64| -> i32 {
        (margin+ph) as i32 - (v/max_y * ph as f64) as i32
    };

    // 軸
    root.draw(&PathElement::new(vec![(margin as i32, margin as i32),(margin as i32,(margin+ph) as i32)], BLACK))?;
    root.draw(&PathElement::new(vec![(margin as i32,(margin+ph) as i32),((margin+pw) as i32,(margin+ph) as i32)], BLACK))?;

    // 参考線: buggy (赤破線)
    for x in (margin as i32..=(margin+pw) as i32).step_by(12) {
        root.draw(&PathElement::new(vec![(x, py(buggy_d)),(x+6, py(buggy_d))], RED.stroke_width(1)))?;
    }
    // 参考線: complement target (橙破線)
    for x in (margin as i32..=(margin+pw) as i32).step_by(12) {
        root.draw(&PathElement::new(vec![(x, py(compl_d)),(x+6, py(compl_d))], RGBColor(255,140,0).stroke_width(1)))?;
    }
    // gold = 0 (緑)
    root.draw(&PathElement::new(
        vec![(margin as i32, py(0.0)),((margin+pw) as i32, py(0.0))], GREEN.stroke_width(1)))?;

    // super-hunk 軌跡（青/赤）
    for i in 0..n.saturating_sub(1) {
        let (x0,y0) = (px(i),   py(path_ds[i]));
        let (x1,y1) = (px(i+1), py(path_ds[i+1]));
        let color = if path_ds[i+1] > path_ds[i] { &RED } else { &BLUE };
        root.draw(&PathElement::new(vec![(x0,y0),(x1,y1)], color.stroke_width(3)))?;
    }
    for (i, &d) in path_ds.iter().enumerate() {
        let is_nm = i > 0 && d > path_ds[i-1];
        root.draw(&Circle::new((px(i), py(d)), 5,
            if is_nm { RED.filled() } else { BLUE.filled() }))?;
    }

    root.present()?;
    println!("  → {path}");
    Ok(())
}

// ────────────────────────────────────────────────────────────────────────────
// バイト補集合の精度評価: complement ∩ true_gold (どれだけ当たっているか)
// ────────────────────────────────────────────────────────────────────────────
fn complement_accuracy(
    buggy_fp:      &[i64; 256],
    complement_fp: &[i64; 256],
    true_gold_fp:  &[i64; 256],
) -> (usize, usize, usize) {
    let pb = presence(buggy_fp);
    let pc = presence(complement_fp);
    let pg = presence(true_gold_fp);

    // complement に含まれるバイト数
    let n_complement = pc.iter().filter(|&&v| v).count();
    // complement ∩ true_gold (正解バイト)
    let n_correct = (0..256).filter(|&i| pc[i] && pg[i]).count();
    // true_gold に含まれるがbuggyにもある (buggyで既にカバー)
    let n_gold_in_buggy = (0..256).filter(|&i| pg[i] && pb[i]).count();
    (n_complement, n_correct, n_gold_in_buggy)
}

// ────────────────────────────────────────────────────────────────────────────
// メイン
// ────────────────────────────────────────────────────────────────────────────
fn main() {
    fs::create_dir_all(OUT_DIR).unwrap();

    // 全 gold ファイルの fingerprint を事前計算
    let gold_fps: Vec<(String, [i64; 256])> = FILES.iter().map(|&name| {
        let src = fs::read_to_string(format!("{GOLD_DIR}/{name}.rs")).unwrap_or_default();
        (name.to_string(), u8_hist(&src))
    }).collect();

    struct Row {
        name:        String,
        buggy_d:     f64,
        compl_d:     f64,
        gap_closure: f64,
        n_compl:     usize,
        n_correct:   usize,
        n_gold_bug:  usize,
        path_mono:   f64,
        path_nm:     usize,
        final_d:     f64,
        e63_gap:     f64,   // E63 の gap closure 比較用
    }
    let e63_gaps = [-0.014f64, -0.384, 0.0, 0.0, -0.110];
    let mut rows: Vec<Row> = Vec::new();

    for (fi, &name) in FILES.iter().enumerate() {
        println!("\n{}", "=".repeat(64));
        println!("FILE: {name}");
        println!("{}", "=".repeat(64));

        let buggy_raw = fs::read_to_string(format!("{DATASET}/{name}.rs")).unwrap_or_default();
        let buggy = strip_annotations(&buggy_raw);
        let true_gold = fs::read_to_string(format!("{GOLD_DIR}/{name}.rs")).unwrap_or_default();

        let buggy_fp    = u8_hist(&buggy);
        let true_gold_fp = u8_hist(&true_gold);

        // ── Leave-one-out gold vocab (OR = max per byte) ──────────────────
        let mut gold_vocab = [0i64; 256];
        for (i, (_, fp)) in gold_fps.iter().enumerate() {
            if i != fi {
                gold_vocab = or_fp(&gold_vocab, fp);
            }
        }
        // 当該 gold は除外したが、参考で OR 全体も計算
        let gold_vocab_all = gold_fps.iter().fold([0i64;256], |acc, (_,fp)| or_fp(&acc, fp));

        // ── 補集合: NOT(buggy) ∩ gold_vocab ──────────────────────────────
        let compl = complement_fp(&buggy_fp, &gold_vocab);

        // ── 虚構 gold target = buggy + complement ─────────────────────────
        let fictional_target = add_fp(&buggy_fp, &compl);

        // 距離計測
        let buggy_d  = l2_256(&buggy_fp,      &true_gold_fp);
        let compl_d  = l2_256(&fictional_target, &true_gold_fp);
        let gap_closure = 1.0 - compl_d / buggy_d.max(1.0);

        println!("  dist(buggy,  true_gold)  = {buggy_d:.1}");
        println!("  dist(target, true_gold)  = {compl_d:.1}");
        println!("  gap closure              = {:+.3}  (E63: {:+.3})", gap_closure, e63_gaps[fi]);

        // 補集合精度
        let (n_compl, n_correct, n_gold_bug) = complement_accuracy(&buggy_fp, &compl, &true_gold_fp);
        let precision = if n_compl > 0 { n_correct as f64 / n_compl as f64 } else { 0.0 };
        println!("  complement バイト数      = {n_compl}");
        println!("  そのうち true_gold と一致 = {n_correct}  (precision {precision:.2})");
        println!("  gold ∩ buggy (既カバー)  = {n_gold_bug}");

        // バイト分布可視化: どのバイトが補完されるか
        let compl_presence = presence(&compl);
        let compl_bytes: Vec<u8> = (0..256u16)
            .filter(|&i| compl_presence[i as usize])
            .map(|i| i as u8)
            .collect();
        let compl_printable: String = compl_bytes.iter()
            .filter(|&&b| b.is_ascii_graphic())
            .take(40)
            .map(|&b| b as char)
            .collect::<String>();
        if !compl_printable.is_empty() {
            println!("  補完される印字可能バイト  = {:?}", compl_printable);
        }

        // ── super-hunk 探索: fictional_target を目標 ───────────────────────
        // buggy → true_gold の diff (= super-hunk の候補は true gold への変換)
        let true_gold_lines: Vec<&str> = true_gold.lines().collect();
        let buggy_lines: Vec<&str>     = buggy.lines().collect();
        let ops   = lcs_diff(&buggy_lines, &true_gold_lines);
        let hunks = group_hunks(&ops);

        println!("  hunk 数 (raw diff→true)  = {}", hunks.len());

        // super-hunk を fictional_target で駆動
        let sh_hunks = super_hunk(&ops, hunks, &fictional_target);

        // 各ステップを true_gold 基準で評価
        let path_states = states_from_hunks(&ops, &sh_hunks);
        let path_dists: Vec<f64> = path_states.iter()
            .map(|s| l2_256(&u8_hist(s), &true_gold_fp))
            .collect();

        let path_mono = mono_ratio(&path_dists);
        let path_nm   = path_dists.windows(2).filter(|w| w[1] > w[0]).count();
        let final_d   = *path_dists.last().unwrap_or(&buggy_d);

        println!("  super-hunk 数 (merge後)  = {}", sh_hunks.len());
        println!("  パス単調率 (→true gold)   = {path_mono:.2}  非単調: {path_nm}");
        for (i, &d) in path_dists.iter().enumerate() {
            let mk = if i > 0 && d > path_dists[i-1] { " ↑NM" } else { "" };
            println!("    step {:>2}: {:.1}{mk}", i, d);
        }
        println!("  最終距離 (true_gold)      = {final_d:.1}  (buggy: {buggy_d:.1})");

        if let Err(e) = plot_trajectory(name, buggy_d, compl_d, &path_dists) {
            eprintln!("  plot error: {e}");
        }

        rows.push(Row {
            name: name.to_string(),
            buggy_d, compl_d, gap_closure,
            n_compl, n_correct, n_gold_bug,
            path_mono, path_nm, final_d,
            e63_gap: e63_gaps[fi],
        });
    }

    // ── 比較プロット: E63 vs E64 gap closure ──────────────────────────────
    {
        let path = format!("{OUT_DIR}/gap_closure_comparison.png");
        let (w, h) = (900u32, 400u32);
        let margin = 60u32;
        let pw = w - margin*2; let ph = h - margin*2;
        let root = BitMapBackend::new(&path, (w, h)).into_drawing_area();
        root.fill(&WHITE).unwrap();

        let n = rows.len();
        let bar_w = (pw / n as u32 / 3) as i32;
        let min_gc = rows.iter().map(|r| r.e63_gap.min(r.gap_closure)).fold(0.0f64, f64::min);
        let max_gc = rows.iter().map(|r| r.e63_gap.max(r.gap_closure)).fold(0.0f64, f64::max);
        let range = (max_gc - min_gc).max(0.5);
        let zero_y = (margin+ph) as i32 - ((-min_gc)/range * ph as f64) as i32;

        // zero line
        root.draw(&PathElement::new(
            vec![(margin as i32, zero_y),((margin+pw) as i32, zero_y)], BLACK)).unwrap();

        for (i, row) in rows.iter().enumerate() {
            let cx = margin as i32 + (i as f64 / n as f64 * pw as f64) as i32 + pw as i32/(2*n as i32);

            // E63 bar (灰色)
            let h63 = (row.e63_gap/range * ph as f64) as i32;
            let (y1, y2) = if h63 >= 0 { (zero_y - h63, zero_y) } else { (zero_y, zero_y - h63) };
            root.draw(&Rectangle::new(
                [(cx - bar_w - 2, y1),(cx - 2, y2)], RGBColor(160,160,160).filled())).unwrap();

            // E64 bar (青)
            let h64 = (row.gap_closure/range * ph as f64) as i32;
            let (y1, y2) = if h64 >= 0 { (zero_y - h64, zero_y) } else { (zero_y, zero_y - h64) };
            root.draw(&Rectangle::new(
                [(cx + 2, y1),(cx + bar_w + 2, y2)], BLUE.filled())).unwrap();
        }

        root.present().unwrap();
        println!("\n  → {path}");
    }

    // ── summary.md ────────────────────────────────────────────────────────
    let mut md = String::new();
    md.push_str("# E64 サマリー: 補集合虚構挿入理論\n\n");
    md.push_str("## gap closure 比較 (E63 vs E64)\n\n");
    md.push_str("| ファイル | E63 (rustc suggestion) | E64 (補集合) | 改善 | 単調率 | 最終d |\n");
    md.push_str("|---------|----------------------|------------|------|------|------|\n");
    for r in &rows {
        let gc = if r.gap_closure >= 0.0 { format!("+{:.3}", r.gap_closure) } else { format!("{:.3}", r.gap_closure) };
        let e63 = if r.e63_gap >= 0.0 { format!("+{:.3}", r.e63_gap) } else { format!("{:.3}", r.e63_gap) };
        let imp = if r.gap_closure > r.e63_gap { "✓" } else { "✗" };
        md.push_str(&format!(
            "| {} | {} | {} | {} | {:.2} | {:.1} |\n",
            r.name, e63, gc, imp, r.path_mono, r.final_d
        ));
    }
    md.push_str("\n## complement バイト精度\n\n");
    md.push_str("| ファイル | complement数 | 正解一致数 | precision | gold∩buggy |\n");
    md.push_str("|---------|------------|---------|----------|----------|\n");
    for r in &rows {
        let pr = if r.n_compl > 0 { r.n_correct as f64 / r.n_compl as f64 } else { 0.0 };
        md.push_str(&format!(
            "| {} | {} | {} | {:.2} | {} |\n",
            r.name, r.n_compl, r.n_correct, pr, r.n_gold_bug
        ));
    }
    let sum_path = format!("{OUT_DIR}/summary.md");
    fs::write(&sum_path, &md).unwrap();
    println!("✓ summary → {sum_path}");
    println!("✓ E64 完了");
}
