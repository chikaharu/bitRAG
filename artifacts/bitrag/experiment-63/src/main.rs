/// E63: 虚構挿入理論 — rustc suggestion から gold fingerprint を近似構築
///
/// 設計:
///   1. rustc --error-format=json でバグコードをコンパイルし suggestion を収集
///   2. suggestion 適用 → 「虚構 gold コード」を生成
///      (suggestion なし → fallback: エラースパン行をコメントアウト)
///   3. 虚構 gold fingerprint vs 真の gold fingerprint の距離を計測
///   4. super-hunk 探索を虚構 gold で実行し、真の gold への収束を評価
///
/// 出力: results/summary.md  results/<file>_fiction.png

use plotters::prelude::*;
use serde::Deserialize;
use std::collections::HashSet;
use std::fs;
use std::process::{Command, Stdio};

// ────────────────────────────────────────────────────────────────────────────
// 定数
// ────────────────────────────────────────────────────────────────────────────
const DATASET:  &str = "artifacts/bitrag/experiment-38/rust_ui_dataset";
const GOLD_DIR: &str = "artifacts/bitrag/experiment-59/gold";
const AUX_DIR:  &str = "artifacts/bitrag/experiment-38/rust_ui_dataset/auxiliary";
const OUT_DIR:  &str = "artifacts/bitrag/experiment-63/results";

const FILES: &[&str] = &[
    "type-ascription",
    "type-check-defaults",
    "type-unsatisfiable",
    "typeid-consistency",
    "verbose",
];

// ────────────────────────────────────────────────────────────────────────────
// rustc JSON 診断パーサ
// ────────────────────────────────────────────────────────────────────────────
#[derive(Debug, Deserialize)]
struct Diagnostic {
    level:    String,
    message:  String,
    spans:    Vec<Span>,
    children: Vec<Diagnostic>,
}

#[derive(Debug, Deserialize, Clone)]
struct Span {
    byte_start:              usize,
    byte_end:                usize,
    line_start:              usize,
    line_end:                usize,
    is_primary:              bool,
    suggested_replacement:   Option<String>,
    suggestion_applicability: Option<String>,
}

fn run_rustc_json(code: &str, extra_flags: &[String]) -> Vec<Diagnostic> {
    let pid = std::process::id();
    let tmp = format!("/tmp/e63_{pid}.rs");
    let meta = format!("/tmp/e63_{pid}.meta");
    fs::write(&tmp, code).unwrap();

    let mut cmd = Command::new("rustc");
    cmd.args([
        "--edition", "2021",
        "--error-format", "json",
        "--crate-type", "lib",
        "--cap-lints", "allow",
        "--emit=metadata",
        "-o", &meta,
    ]);
    for f in extra_flags { cmd.arg(f); }
    cmd.arg(&tmp).stdout(Stdio::null());

    let output = cmd.output().unwrap_or_else(|_| {
        std::process::Output { status: Default::default(), stdout: vec![], stderr: vec![] }
    });

    let _ = fs::remove_file(&tmp);
    let _ = fs::remove_file(&meta);

    let stderr = String::from_utf8_lossy(&output.stderr);
    stderr.lines()
        .filter_map(|line| serde_json::from_str::<Diagnostic>(line).ok())
        .filter(|d| d.level == "error")
        .collect()
}

// ────────────────────────────────────────────────────────────────────────────
// 虚構 gold 生成
// ────────────────────────────────────────────────────────────────────────────

/// Strategy A: MachineApplicable な suggested_replacement を適用
/// Strategy B (fallback): エラースパン行をコメントアウト
fn build_fictional_gold(
    buggy: &str,
    diagnostics: &[Diagnostic],
) -> (String, FictionStrategy) {
    // 全診断（子含む）からスパンを収集
    let mut suggestions: Vec<Span> = Vec::new();
    fn collect_spans(diags: &[Diagnostic], out: &mut Vec<Span>) {
        for d in diags {
            for sp in &d.spans {
                if sp.suggested_replacement.is_some() {
                    if matches!(sp.suggestion_applicability.as_deref(),
                                Some("MachineApplicable") | Some("MaybeIncorrect")) {
                        out.push(sp.clone());
                    }
                }
            }
            collect_spans(&d.children, out);
        }
    }
    collect_spans(diagnostics, &mut suggestions);

    if !suggestions.is_empty() {
        // 後ろから適用（バイト位置がずれないよう降順）
        suggestions.sort_by(|a, b| b.byte_start.cmp(&a.byte_start));
        let bytes = buggy.as_bytes().to_vec();
        let mut result: Vec<u8> = bytes;
        for sp in &suggestions {
            let rep = sp.suggested_replacement.as_ref().unwrap().as_bytes();
            let start = sp.byte_start.min(result.len());
            let end   = sp.byte_end.min(result.len());
            result.splice(start..end, rep.iter().cloned());
        }
        let code = String::from_utf8_lossy(&result).to_string();
        (code, FictionStrategy::Suggestion(suggestions.len()))
    } else {
        // Fallback: エラースパン行をコメントアウト
        let error_lines: HashSet<usize> = diagnostics.iter()
            .flat_map(|d| d.spans.iter().filter(|s| s.is_primary))
            .flat_map(|s| s.line_start..=s.line_end)
            .collect();

        if error_lines.is_empty() {
            return (buggy.to_string(), FictionStrategy::NoChange);
        }

        let result = buggy.lines().enumerate()
            .map(|(i, line)| {
                if error_lines.contains(&(i + 1)) {
                    format!("// [FICTION_REMOVED] {line}")
                } else {
                    line.to_string()
                }
            })
            .collect::<Vec<_>>()
            .join("\n");
        (result, FictionStrategy::CommentOut(error_lines.len()))
    }
}

#[derive(Debug)]
enum FictionStrategy {
    Suggestion(usize),   // N 個の suggestion を適用
    CommentOut(usize),   // N 行をコメントアウト
    NoChange,
}

impl std::fmt::Display for FictionStrategy {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Suggestion(n) => write!(f, "suggestion×{n}"),
            Self::CommentOut(n) => write!(f, "comment-out×{n}行"),
            Self::NoChange      => write!(f, "変化なし"),
        }
    }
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
// LCS diff + super-hunk (E62 から再利用)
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

fn super_hunk(ops: &[DiffOp], mut hunks: Vec<Vec<usize>>, target_u8: &[i64; 256]) -> Vec<Vec<usize>> {
    loop {
        let states = states_from_hunks(ops, &hunks);
        let ds: Vec<f64> = states.iter().map(|s| l2_256(&u8_hist(s), target_u8)).collect();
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

// ────────────────────────────────────────────────────────────────────────────
// u8 fingerprint
// ────────────────────────────────────────────────────────────────────────────
fn u8_hist(code: &str) -> [i64; 256] {
    let mut h = [0i64; 256];
    for b in code.bytes() { h[b as usize] += 1; }
    h
}
fn l2_256(a: &[i64; 256], b: &[i64; 256]) -> f64 {
    a.iter().zip(b.iter()).map(|(x,y)| (*x-*y).pow(2) as f64).sum::<f64>().sqrt()
}
fn mono_ratio(vals: &[f64]) -> f64 {
    if vals.len() < 2 { return 1.0; }
    vals.windows(2).filter(|w| w[1] <= w[0]).count() as f64 / (vals.len()-1) as f64
}

// ────────────────────────────────────────────────────────────────────────────
// Plotters: buggy / fictional / true_gold の3点 + super-hunk 軌跡
// ────────────────────────────────────────────────────────────────────────────
fn plot_fiction(
    filename:       &str,
    buggy_d:        f64,   // dist(buggy, true_gold)
    fiction_d:      f64,   // dist(fictional, true_gold)
    path_dists:     &[f64],// super-hunk 軌跡（vs true_gold）
    mono:           f64,
) -> Result<(), Box<dyn std::error::Error>> {
    let out_path = format!("{OUT_DIR}/{filename}_fiction.png");
    let (w, h) = (900u32, 380u32);
    let margin = 40u32;
    let plot_w = w - margin*2;
    let plot_h = h - margin*2;

    let root = BitMapBackend::new(&out_path, (w, h)).into_drawing_area();
    root.fill(&WHITE)?;

    let max_y = path_dists.iter().cloned().fold(buggy_d.max(fiction_d), f64::max) * 1.1;
    let n = path_dists.len();

    let to_px = |step: usize, val: f64| -> (i32, i32) {
        let x = margin as i32 + (step as f64 / (n.max(2)-1) as f64 * plot_w as f64) as i32;
        let y = (margin+plot_h) as i32 - (val/max_y * plot_h as f64) as i32;
        (x, y)
    };

    // 軸
    root.draw(&PathElement::new(
        vec![(margin as i32, margin as i32),(margin as i32,(margin+plot_h) as i32)], BLACK))?;
    root.draw(&PathElement::new(
        vec![(margin as i32,(margin+plot_h) as i32),((margin+plot_w) as i32,(margin+plot_h) as i32)], BLACK))?;

    // 水平線: buggy_d (赤破線ふう)
    let (_, yb) = to_px(0, buggy_d);
    for x in (margin as i32..=(margin+plot_w) as i32).step_by(12) {
        root.draw(&PathElement::new(vec![(x, yb),(x+6, yb)], RED.stroke_width(1)))?;
    }
    // 水平線: fiction_d (橙)
    let (_, yf) = to_px(0, fiction_d);
    for x in (margin as i32..=(margin+plot_w) as i32).step_by(12) {
        root.draw(&PathElement::new(vec![(x, yf),(x+6, yf)], RGBColor(255,140,0).stroke_width(1)))?;
    }
    // gold = 0 (緑)
    let (_, yg) = to_px(0, 0.0);
    root.draw(&PathElement::new(
        vec![(margin as i32, yg),((margin+plot_w) as i32, yg)], GREEN.stroke_width(1)))?;

    // super-hunk 軌跡（青）
    for i in 0..n.saturating_sub(1) {
        let (x0,y0) = to_px(i,   path_dists[i]);
        let (x1,y1) = to_px(i+1, path_dists[i+1]);
        let color = if path_dists[i+1] > path_dists[i] { &RED } else { &BLUE };
        root.draw(&PathElement::new(vec![(x0,y0),(x1,y1)], color.stroke_width(3)))?;
    }
    for (i, &d) in path_dists.iter().enumerate() {
        let (cx,cy) = to_px(i, d);
        let is_nm = i > 0 && path_dists[i] > path_dists[i-1];
        root.draw(&Circle::new((cx,cy), 5, if is_nm { RED.filled() } else { BLUE.filled() }))?;
    }

    root.present()?;
    println!("  → {out_path}");
    Ok(())
}

// ────────────────────────────────────────────────────────────────────────────
// aux rlibs (typeid-consistency 用)
// ────────────────────────────────────────────────────────────────────────────
fn build_aux_rlibs() -> Vec<String> {
    let out_dir = format!("/tmp/e63_aux_{}", std::process::id());
    fs::create_dir_all(&out_dir).unwrap();
    let a1s = format!("{AUX_DIR}/typeid-consistency-aux1.rs");
    let a1r = format!("{out_dir}/libtypeid_consistency_aux1.rlib");
    let a2s = format!("{AUX_DIR}/typeid-consistency-aux2.rs");
    let a2r = format!("{out_dir}/libtypeid_consistency_aux2.rlib");
    let ok1 = Command::new("rustc")
        .args(["--edition","2021","--crate-type","lib","--cap-lints","allow","-o",&a1r,&a1s])
        .stdout(Stdio::null()).stderr(Stdio::null()).status().map(|s| s.success()).unwrap_or(false);
    let ok2 = Command::new("rustc")
        .args(["--edition","2021","--crate-type","lib","--cap-lints","allow",
               "-L",&out_dir,"--extern",&format!("typeid_consistency_aux1={a1r}"),"-o",&a2r,&a2s])
        .stdout(Stdio::null()).stderr(Stdio::null()).status().map(|s| s.success()).unwrap_or(false);
    if ok1 && ok2 {
        vec![format!("-L"),format!("{out_dir}"),
             format!("--extern"),format!("typeid_consistency_aux1={a1r}"),
             format!("--extern"),format!("typeid_consistency_aux2={a2r}")]
    } else { vec![] }
}

// ────────────────────────────────────────────────────────────────────────────
// メイン
// ────────────────────────────────────────────────────────────────────────────
fn main() {
    fs::create_dir_all(OUT_DIR).unwrap();
    let aux_flags = build_aux_rlibs();

    struct Row {
        name:          String,
        strategy:      String,
        buggy_d:       f64,
        fiction_d:     f64,
        gap_closure:   f64,
        path_mono:     f64,
        path_nm:       usize,
        path_steps:    usize,
        n_suggestions: usize,
    }
    let mut rows: Vec<Row> = Vec::new();

    for &name in FILES {
        println!("\n{}", "=".repeat(62));
        println!("FILE: {name}");
        println!("{}", "=".repeat(62));

        let buggy_raw = fs::read_to_string(format!("{DATASET}/{name}.rs")).unwrap_or_default();
        let buggy = strip_annotations(&buggy_raw);
        let true_gold = fs::read_to_string(format!("{GOLD_DIR}/{name}.rs")).unwrap_or_default();

        // aux flags
        let extra: &[String] = if name == "typeid-consistency" { &aux_flags } else { &[] };

        // 1. rustc で diagnostics を取得
        let diags = run_rustc_json(&buggy, extra);
        println!("  rustc エラー数: {}", diags.len());
        for d in &diags {
            let n_sugg: usize = d.children.iter().flat_map(|c| &c.spans)
                .filter(|s| s.suggested_replacement.is_some()).count();
            let n_sugg_main: usize = d.spans.iter().filter(|s| s.suggested_replacement.is_some()).count();
            let spans_err: Vec<_> = d.spans.iter().filter(|s| s.is_primary).collect();
            let loc = spans_err.first().map(|s| format!("L{}", s.line_start)).unwrap_or_default();
            println!("    [{loc}] {}  (suggestion: {})", &d.message[..d.message.len().min(60)], n_sugg+n_sugg_main);
        }

        // 2. 虚構 gold 構築
        let (fictional_gold, strategy) = build_fictional_gold(&buggy, &diags);
        let strategy_str = strategy.to_string();
        println!("  虚構挿入戦略: {strategy_str}");

        // 3. fingerprint 距離計測
        let true_gold_u8 = u8_hist(&true_gold);
        let buggy_d    = l2_256(&u8_hist(&buggy),         &true_gold_u8);
        let fiction_d  = l2_256(&u8_hist(&fictional_gold), &true_gold_u8);
        let gap_closure = 1.0 - fiction_d / buggy_d.max(1.0);

        println!("  dist(buggy,  true_gold) = {buggy_d:.1}");
        println!("  dist(fictgold,true_gold) = {fiction_d:.1}");
        println!("  gap closure             = {gap_closure:+.3}  (>0 = 正解方向)");

        // 4. super-hunk パス (buggy → fictional_gold)、真の gold との距離で単調性評価
        let fic_lines: Vec<&str> = fictional_gold.lines().collect();
        let bug_lines: Vec<&str> = buggy.lines().collect();
        let ops    = lcs_diff(&bug_lines, &fic_lines);
        let hunks  = group_hunks(&ops);
        let fic_u8 = u8_hist(&fictional_gold);
        let sh_hunks = super_hunk(&ops, hunks, &fic_u8);

        // 各ステップの状態を true_gold との距離で評価
        let path_states = states_from_hunks(&ops, &sh_hunks);
        let path_dists: Vec<f64> = path_states.iter()
            .map(|s| l2_256(&u8_hist(s), &true_gold_u8))
            .collect();

        let path_mono = mono_ratio(&path_dists);
        let path_nm   = path_dists.windows(2).filter(|w| w[1] > w[0]).count();

        println!("  super-hunk ステップ数: {}", sh_hunks.len());
        println!("  パス単調率 (→true gold): {path_mono:.2}  非単調: {path_nm}");
        for (i, &d) in path_dists.iter().enumerate() {
            let mk = if i > 0 && d > path_dists[i-1] { " ↑ 非単調!" } else { "" };
            println!("    step {:>2}: d={:.1}{mk}", i, d);
        }

        let n_sug = match &strategy { FictionStrategy::Suggestion(n) => *n, _ => 0 };

        if let Err(e) = plot_fiction(name, buggy_d, fiction_d, &path_dists, path_mono) {
            eprintln!("  plot error: {e}");
        }

        rows.push(Row {
            name: name.to_string(),
            strategy: strategy_str,
            buggy_d, fiction_d, gap_closure,
            path_mono, path_nm,
            path_steps: sh_hunks.len(),
            n_suggestions: n_sug,
        });
    }

    // ── summary.md ──────────────────────────────────────────────────────────
    let mut md = String::new();
    md.push_str("# E63 サマリー: 虚構挿入理論の検証\n\n");
    md.push_str("## 虚構 gold fingerprint の精度\n\n");
    md.push_str("| ファイル | 戦略 | buggy距離 | fiction距離 | gap closure | パス単調率 | 非単調数 |\n");
    md.push_str("|---------|------|---------|-----------|------------|----------|--------|\n");
    for r in &rows {
        let gc = if r.gap_closure >= 0.0 { format!("+{:.3}", r.gap_closure) } else { format!("{:.3}", r.gap_closure) };
        md.push_str(&format!(
            "| {} | {} | {:.1} | {:.1} | {} | {:.2} | {} |\n",
            r.name, r.strategy, r.buggy_d, r.fiction_d, gc, r.path_mono, r.path_nm
        ));
    }
    md.push_str("\n## 解釈\n\n");
    md.push_str("- **gap closure > 0**: 虚構 gold が真の gold 方向に移動している（有効な虚構挿入）\n");
    md.push_str("- **gap closure < 0**: 虚構 gold が逆方向（虚構挿入が失敗）\n");
    md.push_str("- **パス単調率 = 1.00**: 虚構 gold を目標に super-hunk 探索しても真の gold に向かう\n");

    let sum_path = format!("{OUT_DIR}/summary.md");
    fs::write(&sum_path, &md).unwrap();
    println!("\n✓ summary → {sum_path}");
    println!("✓ E63 完了");
}
