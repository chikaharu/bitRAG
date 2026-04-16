/// E65: NOT(補集合) 虚構挿入理論
///
/// ユーザー洞察:「結果をNOTすればいい」
///
/// E64: target = buggy + (NOT(buggy) ∩ gold_vocab)   = 虚空を gold で埋める
/// E65: target = buggy ∩ gold_vocab                  = buggy固有のバイトを除去
///    = NOT(E64 の補集合演算) の方向
///
/// 組み合わせ:
///   E64 操作: ADD missing gold bytes
///   E65 操作: REMOVE extra buggy-only bytes
///   E64 + E65 = buggy ∩ gold_vocab + (NOT(buggy) ∩ gold_vocab) = gold_vocab
///             → pure gold_vocab もターゲット候補として加える
///
/// 実験: 4ターゲットを比較
///   T1: E63 (rustc suggestion, 参考値)
///   T2: E64 complement   = buggy + (NOT(buggy) ∩ gold_vocab)
///   T3: E65 NOT_compl    = buggy ∩ gold_vocab  (← 今回の新ターゲット)
///   T4: gold_vocab       = T2 ∩ T3 の "合成"

use plotters::prelude::*;
use std::collections::HashSet;
use std::fs;

// ────────────────────────────────────────────────────────────────────────────
const DATASET:  &str = "artifacts/bitrag/experiment-38/rust_ui_dataset";
const GOLD_DIR: &str = "artifacts/bitrag/experiment-59/gold";
const OUT_DIR:  &str = "artifacts/bitrag/experiment-65/results";

const FILES: &[&str] = &[
    "type-ascription",
    "type-check-defaults",
    "type-unsatisfiable",
    "typeid-consistency",
    "verbose",
];

// E63 の gap closure (参照用)
const E63_GAP: &[f64] = &[-0.014, -0.384, 0.0, 0.0, -0.110];
// E64 の gap closure (参照用)
const E64_GAP: &[f64] = &[-0.382, -7.233, -0.618, -0.002, -4.393];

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
fn or_fp(a: &[i64; 256], b: &[i64; 256]) -> [i64; 256] {
    let mut r = [0i64; 256];
    for i in 0..256 { r[i] = a[i].max(b[i]); }
    r
}

/// E64: complement_fp  = NOT(buggy) ∩ gold_vocab
/// バイト b が buggy にない かつ gold_vocab にある → gold_vocab の値を足す
fn e64_complement(buggy: &[i64; 256], gold_vocab: &[i64; 256]) -> [i64; 256] {
    let mut r = *buggy;
    for i in 0..256 {
        if buggy[i] == 0 { r[i] = gold_vocab[i]; }  // 虚空を補完
    }
    r
}

/// E65: NOT_complement  = buggy ∩ gold_vocab
/// バイト b が gold_vocab にある → そのまま保持
/// バイト b が gold_vocab にない（buggy固有）→ 0 に（除去方向）
fn e65_not_complement(buggy: &[i64; 256], gold_vocab: &[i64; 256]) -> [i64; 256] {
    let mut r = [0i64; 256];
    for i in 0..256 {
        if gold_vocab[i] > 0 { r[i] = buggy[i]; }  // gold にあるバイトだけ保持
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
// LCS diff + super-hunk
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

// ────────────────────────────────────────────────────────────────────────────
// 統計: target vs true_gold の方向性評価
// ────────────────────────────────────────────────────────────────────────────
fn gap_closure(buggy_fp: &[i64; 256], target_fp: &[i64; 256], gold_fp: &[i64; 256]) -> f64 {
    let d_buggy  = l2_256(buggy_fp, gold_fp);
    let d_target = l2_256(target_fp, gold_fp);
    1.0 - d_target / d_buggy.max(1.0)
}

// ────────────────────────────────────────────────────────────────────────────
// バイト変化量の分析
// ────────────────────────────────────────────────────────────────────────────
fn byte_analysis(buggy: &[i64; 256], target: &[i64; 256], gold: &[i64; 256]) -> (usize, usize, usize) {
    let mut correct = 0usize; // target が gold に向かうバイト数
    let mut wrong   = 0usize; // target が gold から遠ざかるバイト数
    let mut neutral = 0usize; // 変化なし
    for i in 0..256 {
        let db = (buggy[i] - gold[i]).abs();
        let dt = (target[i] - gold[i]).abs();
        if dt < db { correct += 1; }
        else if dt > db { wrong += 1; }
        else { neutral += 1; }
    }
    (correct, wrong, neutral)
}

// ────────────────────────────────────────────────────────────────────────────
// プロット: 4ターゲットの super-hunk 軌跡比較
// ────────────────────────────────────────────────────────────────────────────
fn plot_4way(
    filename: &str,
    buggy_d:  f64,
    paths: &[(&str, Vec<f64>, RGBColor)],
) -> Result<(), Box<dyn std::error::Error>> {
    let out = format!("{OUT_DIR}/{filename}_4way.png");
    let (w, h) = (960u32, 420u32);
    let margin = 48u32;
    let pw = w - margin*2; let ph = h - margin*2;
    let root = BitMapBackend::new(&out, (w, h)).into_drawing_area();
    root.fill(&WHITE)?;

    let max_y = paths.iter()
        .flat_map(|(_, ds, _)| ds.iter())
        .cloned().fold(buggy_d, f64::max) * 1.15 + 1.0;

    let max_steps = paths.iter().map(|(_, ds, _)| ds.len()).max().unwrap_or(2);
    let px = |step: usize| -> i32 {
        margin as i32 + (step as f64 / (max_steps.max(2)-1) as f64 * pw as f64) as i32
    };
    let py = |v: f64| -> i32 {
        (margin+ph) as i32 - (v/max_y * ph as f64) as i32
    };

    // 軸
    root.draw(&PathElement::new(
        vec![(margin as i32, margin as i32),(margin as i32,(margin+ph) as i32)], BLACK))?;
    root.draw(&PathElement::new(
        vec![(margin as i32,(margin+ph) as i32),((margin+pw) as i32,(margin+ph) as i32)], BLACK))?;

    // buggy 基準線（赤破線）
    let yb = py(buggy_d);
    for x in (margin as i32..=(margin+pw) as i32).step_by(12) {
        root.draw(&PathElement::new(vec![(x,yb),(x+6,yb)], RED.stroke_width(1)))?;
    }
    // gold = 0 線（緑）
    root.draw(&PathElement::new(
        vec![(margin as i32, py(0.0)),((margin+pw) as i32, py(0.0))], GREEN.stroke_width(1)))?;

    // 各ターゲットの軌跡
    for (_, ds, color) in paths {
        let n = ds.len();
        for i in 0..n.saturating_sub(1) {
            root.draw(&PathElement::new(
                vec![(px(i), py(ds[i])),(px(i+1), py(ds[i+1]))],
                color.stroke_width(2)))?;
        }
        for (i, &d) in ds.iter().enumerate() {
            root.draw(&Circle::new((px(i), py(d)), 4, color.filled()))?;
        }
    }

    root.present()?;
    println!("  → {out}");
    Ok(())
}

// ────────────────────────────────────────────────────────────────────────────
// プロット: gap closure 比較バー (E63/E64/E65a/E65b)
// ────────────────────────────────────────────────────────────────────────────
fn plot_gap_bars(rows: &[SummaryRow]) -> Result<(), Box<dyn std::error::Error>> {
    let out = format!("{OUT_DIR}/gap_closure_all.png");
    let (w, h) = (1100u32, 480u32);
    let margin = 60u32;
    let pw = w - margin*2; let ph = h - margin*2;
    let root = BitMapBackend::new(&out, (w, h)).into_drawing_area();
    root.fill(&WHITE)?;

    let n_files = rows.len();
    let n_methods = 4usize;
    let group_w = pw / n_files as u32;
    let bar_w = (group_w / (n_methods as u32 + 2)) as i32;

    let min_gc = rows.iter().flat_map(|r| [r.gc_e63, r.gc_e64, r.gc_e65a, r.gc_e65b])
        .fold(0.0f64, f64::min);
    let max_gc = rows.iter().flat_map(|r| [r.gc_e63, r.gc_e64, r.gc_e65a, r.gc_e65b])
        .fold(0.1f64, f64::max);
    let range = (max_gc - min_gc).max(0.5);
    let zero_y = (margin+ph) as i32 - ((-min_gc)/range * ph as f64) as i32;

    root.draw(&PathElement::new(
        vec![(margin as i32, zero_y),((margin+pw) as i32, zero_y)], BLACK))?;

    let colors = [
        RGBColor(160,160,160), // E63 灰
        RGBColor(255,140,0),   // E64 橙
        RGBColor(30,144,255),  // E65a 青
        RGBColor(50,205,50),   // E65b 緑
    ];

    for (fi, row) in rows.iter().enumerate() {
        let cx = margin as i32 + (fi as f64 / n_files as f64 * pw as f64) as i32 + group_w as i32/2;
        for (mi, &gc) in [row.gc_e63, row.gc_e64, row.gc_e65a, row.gc_e65b].iter().enumerate() {
            let bx = cx + (mi as i32 - n_methods as i32/2) * (bar_w + 2);
            let bh = (gc / range * ph as f64) as i32;
            let (y1, y2) = if bh >= 0 { (zero_y - bh, zero_y) } else { (zero_y, zero_y - bh) };
            root.draw(&Rectangle::new([(bx, y1),(bx+bar_w, y2)], colors[mi].filled()))?;
        }
    }

    root.present()?;
    println!("  → {out}");
    Ok(())
}

struct SummaryRow {
    name:    String,
    gc_e63:  f64,
    gc_e64:  f64,
    gc_e65a: f64,  // NOT_complement = buggy ∩ gold_vocab
    gc_e65b: f64,  // gold_vocab = E64 ∪ E65a
    mono_e65a: f64,
    mono_e65b: f64,
    n_correct_e65a: usize,
    n_wrong_e65a: usize,
}

// ────────────────────────────────────────────────────────────────────────────
// メイン
// ────────────────────────────────────────────────────────────────────────────
fn main() {
    fs::create_dir_all(OUT_DIR).unwrap();

    // 全 gold fingerprint 事前計算
    let gold_fps: Vec<(String, [i64; 256])> = FILES.iter().map(|&name| {
        let src = fs::read_to_string(format!("{GOLD_DIR}/{name}.rs")).unwrap_or_default();
        (name.to_string(), u8_hist(&src))
    }).collect();

    let mut rows: Vec<SummaryRow> = Vec::new();

    for (fi, &name) in FILES.iter().enumerate() {
        println!("\n{}", "=".repeat(66));
        println!("FILE: {name}");
        println!("{}", "=".repeat(66));

        let buggy_raw = fs::read_to_string(format!("{DATASET}/{name}.rs")).unwrap_or_default();
        let buggy = strip_annotations(&buggy_raw);
        let true_gold = fs::read_to_string(format!("{GOLD_DIR}/{name}.rs")).unwrap_or_default();

        let buggy_fp    = u8_hist(&buggy);
        let true_gold_fp = u8_hist(&true_gold);

        // Leave-one-out gold vocab
        let gold_vocab: [i64; 256] = gold_fps.iter().enumerate()
            .filter(|(i, _)| *i != fi)
            .fold([0i64; 256], |acc, (_, (_, fp))| or_fp(&acc, fp));

        // ── 4 ターゲット fingerprint ───────────────────────────────────────
        let t_e64  = e64_complement(&buggy_fp, &gold_vocab);
        let t_e65a = e65_not_complement(&buggy_fp, &gold_vocab);
        let t_e65b = or_fp(&t_e64, &t_e65a);  // = gold_vocab

        let buggy_d = l2_256(&buggy_fp, &true_gold_fp);

        let gc_e63  = E63_GAP[fi];
        let gc_e64  = E64_GAP[fi];
        let gc_e65a = gap_closure(&buggy_fp, &t_e65a, &true_gold_fp);
        let gc_e65b = gap_closure(&buggy_fp, &t_e65b, &true_gold_fp);

        println!("  dist(buggy, true_gold)    = {buggy_d:.1}");
        println!("  gap_closure:");
        println!("    E63 (rustc suggestion)  = {:+.3}", gc_e63);
        println!("    E64 (complement)        = {:+.3}", gc_e64);
        println!("    E65a (NOT_complement)   = {:+.3}", gc_e65a);
        println!("    E65b (gold_vocab=E64∪a) = {:+.3}", gc_e65b);

        // バイトレベルの方向性
        let (c65a, w65a, _) = byte_analysis(&buggy_fp, &t_e65a, &true_gold_fp);
        let (c65b, w65b, _) = byte_analysis(&buggy_fp, &t_e65b, &true_gold_fp);
        println!("  byte analysis (→gold方向):");
        println!("    E65a: correct={c65a}, wrong={w65a}");
        println!("    E65b: correct={c65b}, wrong={w65b}");

        // buggy固有バイト（削除対象）の数
        let n_buggy_only: usize = (0..256).filter(|&b|
            buggy_fp[b] > 0 && gold_vocab[b] == 0).count();
        let n_gold_only: usize = (0..256).filter(|&b|
            buggy_fp[b] == 0 && gold_vocab[b] > 0).count();
        println!("  buggy固有バイト数 (削除対象): {n_buggy_only}");
        println!("  gold固有バイト数 (追加対象):  {n_gold_only}");

        // ── diff(buggy, true_gold) → super-hunk ───────────────────────────
        let gold_lines: Vec<&str>  = true_gold.lines().collect();
        let buggy_lines: Vec<&str> = buggy.lines().collect();
        let ops   = lcs_diff(&buggy_lines, &gold_lines);
        let hunks = group_hunks(&ops);
        let n_raw = hunks.len();

        // E65a: NOT_complement target で super-hunk
        let sh_e65a = super_hunk(&ops, hunks.clone(), &t_e65a);
        let path_e65a = states_from_hunks(&ops, &sh_e65a);
        let dists_e65a: Vec<f64> = path_e65a.iter()
            .map(|s| l2_256(&u8_hist(s), &true_gold_fp)).collect();
        let mono_e65a = mono_ratio(&dists_e65a);
        let nm_e65a   = dists_e65a.windows(2).filter(|w| w[1]>w[0]).count();

        // E65b: gold_vocab target で super-hunk
        let sh_e65b = super_hunk(&ops, hunks.clone(), &t_e65b);
        let path_e65b = states_from_hunks(&ops, &sh_e65b);
        let dists_e65b: Vec<f64> = path_e65b.iter()
            .map(|s| l2_256(&u8_hist(s), &true_gold_fp)).collect();
        let mono_e65b = mono_ratio(&dists_e65b);
        let nm_e65b   = dists_e65b.windows(2).filter(|w| w[1]>w[0]).count();

        println!("  super-hunk 比較 (raw hunk数 = {n_raw}):");
        println!("    E65a: sh={}, mono={:.2}, NM={}", sh_e65a.len(), mono_e65a, nm_e65a);
        for (i, &d) in dists_e65a.iter().enumerate() {
            let mk = if i>0 && d>dists_e65a[i-1] { " ↑NM" } else { "" };
            println!("      step {:>2}: {:.1}{}", i, d, mk);
        }
        println!("    E65b: sh={}, mono={:.2}, NM={}", sh_e65b.len(), mono_e65b, nm_e65b);
        for (i, &d) in dists_e65b.iter().enumerate() {
            let mk = if i>0 && d>dists_e65b[i-1] { " ↑NM" } else { "" };
            println!("      step {:>2}: {:.1}{}", i, d, mk);
        }

        // プロット
        let colors = [
            RGBColor(30,144,255),  // E65a 青
            RGBColor(50,205,50),   // E65b 緑
        ];
        let _ = plot_4way(name, buggy_d, &[
            ("E65a NOT_compl", dists_e65a.clone(), colors[0]),
            ("E65b gold_vocab", dists_e65b.clone(), colors[1]),
        ]);

        rows.push(SummaryRow {
            name: name.to_string(),
            gc_e63, gc_e64, gc_e65a, gc_e65b,
            mono_e65a, mono_e65b,
            n_correct_e65a: c65a,
            n_wrong_e65a:   w65a,
        });
    }

    let _ = plot_gap_bars(&rows);

    // ── summary.md ────────────────────────────────────────────────────────
    let mut md = String::new();
    md.push_str("# E65 サマリー: NOT(補集合) 虚構挿入理論\n\n");
    md.push_str("## gap closure 比較 (4方式)\n\n");
    md.push_str("| ファイル | E63(rustc) | E64(compl) | E65a(NOT) | E65b(vocab) |\n");
    md.push_str("|---------|-----------|-----------|---------|------------|\n");
    for r in &rows {
        let fmt = |v: f64| if v >= 0.0 { format!("+{:.3}", v) } else { format!("{:.3}", v) };
        md.push_str(&format!(
            "| {} | {} | {} | {} | {} |\n",
            r.name, fmt(r.gc_e63), fmt(r.gc_e64), fmt(r.gc_e65a), fmt(r.gc_e65b)
        ));
    }
    md.push_str("\n## super-hunk 単調率 (E65a/E65b)\n\n");
    md.push_str("| ファイル | E65a mono | E65b mono | byte correct/wrong |\n");
    md.push_str("|---------|---------|---------|-------------------|\n");
    for r in &rows {
        md.push_str(&format!(
            "| {} | {:.2} | {:.2} | +{}/{} |\n",
            r.name, r.mono_e65a, r.mono_e65b, r.n_correct_e65a, r.n_wrong_e65a
        ));
    }

    let sum_path = format!("{OUT_DIR}/summary.md");
    fs::write(&sum_path, &md).unwrap();
    println!("\n✓ summary → {sum_path}");
    println!("✓ E65 完了");
}
