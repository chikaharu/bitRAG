/// E59: LLM-less 到達可能性分析 + u4/u8/u16 gram 比較
///
/// gold fix を 1 ステップずつ適用しながら、各粒度の fingerprint 距離軌跡を計測。
/// 出力: results/<file>_trajectory.png + results/summary.md

use plotters::prelude::*;
use std::collections::HashMap;
use std::fs;
use std::process::{Command, Stdio};

// ────────────────────────────────────────────────────────────────────────────
// ファイルパス定数
// ────────────────────────────────────────────────────────────────────────────
const DATASET:  &str = "artifacts/bitrag/experiment-38/rust_ui_dataset";
const GOLD_DIR: &str = "artifacts/bitrag/experiment-59/gold";
const AUX_DIR:  &str = "artifacts/bitrag/experiment-38/rust_ui_dataset/auxiliary";
const OUT_DIR:  &str = "artifacts/bitrag/experiment-59/results";

const FILES: &[&str] = &[
    "type-ascription",
    "type-check-defaults",
    "type-unsatisfiable",
    "typeid-consistency",
    "verbose",
];

// ────────────────────────────────────────────────────────────────────────────
// アノテーション除去
// ────────────────────────────────────────────────────────────────────────────
fn strip_annotations(src: &str) -> String {
    src.lines()
        .filter(|l| {
            let t = l.trim();
            !t.starts_with("//@")
                && !t.starts_with("//~")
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
// 行単位 LCS ベースの diff
// DiffOp::Keep(line) / Delete(line) / Insert(line) のシーケンスを返す
// ────────────────────────────────────────────────────────────────────────────
#[derive(Debug, Clone)]
enum DiffOp {
    Keep(String),
    Delete(String),
    Insert(String),
}

fn lcs_diff(old: &[&str], new: &[&str]) -> Vec<DiffOp> {
    let m = old.len();
    let n = new.len();
    // DP table (LCS lengths)
    let mut dp = vec![vec![0usize; n + 1]; m + 1];
    for i in (0..m).rev() {
        for j in (0..n).rev() {
            dp[i][j] = if old[i] == new[j] {
                dp[i + 1][j + 1] + 1
            } else {
                dp[i + 1][j].max(dp[i][j + 1])
            };
        }
    }
    // trace back
    let mut ops = Vec::new();
    let (mut i, mut j) = (0, 0);
    while i < m || j < n {
        if i < m && j < n && old[i] == new[j] {
            ops.push(DiffOp::Keep(old[i].to_string()));
            i += 1; j += 1;
        } else if j < n && (i >= m || dp[i][j + 1] >= dp[i + 1][j]) {
            ops.push(DiffOp::Insert(new[j].to_string()));
            j += 1;
        } else {
            ops.push(DiffOp::Delete(old[i].to_string()));
            i += 1;
        }
    }
    ops
}

/// 変更操作（Keep以外）を N ステップに分割した中間状態リストを生成。
/// state[0] = buggy, state[n_changes] = gold
fn generate_states(ops: &[DiffOp]) -> Vec<String> {
    // まず全変更インデックスを収集
    let change_indices: Vec<usize> = ops.iter().enumerate()
        .filter(|(_, op)| !matches!(op, DiffOp::Keep(_)))
        .map(|(i, _)| i)
        .collect();

    let total_changes = change_indices.len();
    let mut states = Vec::with_capacity(total_changes + 1);

    for step in 0..=total_changes {
        // step 個の変更を適用した状態を生成
        let applied: std::collections::HashSet<usize> =
            change_indices[..step].iter().cloned().collect();

        let lines: Vec<&str> = ops.iter().enumerate().filter_map(|(idx, op)| {
            match op {
                DiffOp::Keep(l)   => Some(l.as_str()),
                DiffOp::Insert(l) => {
                    if applied.contains(&idx) { Some(l.as_str()) } else { None }
                }
                DiffOp::Delete(_) => {
                    if applied.contains(&idx) { None } else {
                        // まだ削除していないのでそのまま残す
                        if let DiffOp::Delete(l) = op { Some(l.as_str()) } else { None }
                    }
                }
            }
        }).collect();

        states.push(lines.join("\n"));
    }
    states
}

// ────────────────────────────────────────────────────────────────────────────
// Fingerprint 計算
// ────────────────────────────────────────────────────────────────────────────

/// u4 gram: nibble bigram → 256-bin ヒストグラム
fn u4_hist(code: &str) -> [i64; 256] {
    let mut hist = [0i64; 256];
    let nibbles: Vec<u8> = code.bytes().flat_map(|b| [b >> 4, b & 0x0f]).collect();
    for w in nibbles.windows(2) {
        hist[(w[0] as usize) * 16 + (w[1] as usize)] += 1;
    }
    hist
}

/// u8 gram: byte unigram → 256-bin ヒストグラム
fn u8_hist(code: &str) -> [i64; 256] {
    let mut hist = [0i64; 256];
    for b in code.bytes() {
        hist[b as usize] += 1;
    }
    hist
}

/// u16 gram: byte bigram → sparse ヒストグラム (u16 key)
fn u16_hist(code: &str) -> HashMap<u16, i64> {
    let mut hist: HashMap<u16, i64> = HashMap::new();
    let bytes = code.as_bytes();
    for w in bytes.windows(2) {
        let key = ((w[0] as u16) << 8) | (w[1] as u16);
        *hist.entry(key).or_insert(0) += 1;
    }
    hist
}

fn l2_dist_256(a: &[i64; 256], b: &[i64; 256]) -> f64 {
    let sum: f64 = a.iter().zip(b.iter()).map(|(x, y)| (*x - *y).pow(2) as f64).sum();
    sum.sqrt()
}

fn l2_dist_sparse(a: &HashMap<u16, i64>, b: &HashMap<u16, i64>) -> f64 {
    let mut keys: std::collections::HashSet<u16> =
        a.keys().cloned().collect();
    keys.extend(b.keys());
    let sum: f64 = keys.iter().map(|k| {
        let av = *a.get(k).unwrap_or(&0);
        let bv = *b.get(k).unwrap_or(&0);
        ((av - bv).pow(2)) as f64
    }).sum();
    sum.sqrt()
}

// ────────────────────────────────────────────────────────────────────────────
// コンパイル検証
// ────────────────────────────────────────────────────────────────────────────
fn compile_check(code: &str, extra_flags: &[String]) -> bool {
    let tmp = format!("/tmp/e59_{}.rs", std::process::id());
    fs::write(&tmp, code).unwrap();

    let meta = format!("{}.meta", tmp);
    let mut cmd = Command::new("rustc");
    cmd.args([
        "--edition", "2021",
        "--crate-type", "lib",
        "--cap-lints", "allow",
        "--emit=metadata",
        "-o", &meta,
    ]);
    for f in extra_flags { cmd.arg(f); }
    cmd.arg(&tmp)
       .stdout(Stdio::null())
       .stderr(Stdio::null());

    let ok = cmd.status().map(|s| s.success()).unwrap_or(false);
    let _ = fs::remove_file(&tmp);
    let _ = fs::remove_file(&meta);
    ok
}

/// typeid-consistency 用の aux rlibs を事前ビルド。
/// 返り値: rustc に渡す extra_flags のリスト
fn build_aux_rlibs() -> Vec<String> {
    let out_dir = format!("/tmp/e59_aux_{}", std::process::id());
    fs::create_dir_all(&out_dir).unwrap();

    let aux1_src  = format!("{AUX_DIR}/typeid-consistency-aux1.rs");
    let aux1_rlib = format!("{out_dir}/libtypeid_consistency_aux1.rlib");
    let aux2_src  = format!("{AUX_DIR}/typeid-consistency-aux2.rs");
    let aux2_rlib = format!("{out_dir}/libtypeid_consistency_aux2.rlib");

    let ok1 = Command::new("rustc")
        .args(["--edition","2021","--crate-type","lib","--cap-lints","allow","-o",&aux1_rlib,&aux1_src])
        .stdout(Stdio::null()).stderr(Stdio::null())
        .status().map(|s| s.success()).unwrap_or(false);
    let ok2 = Command::new("rustc")
        .args(["--edition","2021","--crate-type","lib","--cap-lints","allow",
               "-L",&out_dir,"--extern",&format!("typeid_consistency_aux1={aux1_rlib}"),
               "-o",&aux2_rlib,&aux2_src])
        .stdout(Stdio::null()).stderr(Stdio::null())
        .status().map(|s| s.success()).unwrap_or(false);

    if ok1 && ok2 {
        println!("  [aux] rlibs built → {out_dir}");
        vec![
            format!("-L"),
            format!("{out_dir}"),
            format!("--extern"),
            format!("typeid_consistency_aux1={aux1_rlib}"),
            format!("--extern"),
            format!("typeid_consistency_aux2={aux2_rlib}"),
        ]
    } else {
        eprintln!("  [aux] build failed!");
        vec![]
    }
}

// ────────────────────────────────────────────────────────────────────────────
// 単調減少率 (monotonicity ratio)
// ────────────────────────────────────────────────────────────────────────────
fn monotonicity_ratio(vals: &[f64]) -> f64 {
    if vals.len() < 2 { return 1.0; }
    let decreasing = vals.windows(2).filter(|w| w[1] <= w[0]).count();
    decreasing as f64 / (vals.len() - 1) as f64
}

// ────────────────────────────────────────────────────────────────────────────
// Plotters 可視化
// ────────────────────────────────────────────────────────────────────────────
/// ビットマップに直接描画（フォント不要）
fn plot_trajectory(
    filename: &str,
    u4_dists:  &[f64],
    u8_dists:  &[f64],
    u16_dists: &[f64],
    compile_flags: &[bool],
) -> Result<(), Box<dyn std::error::Error>> {
    let out_path = format!("{OUT_DIR}/{filename}_trajectory.png");
    let (w, h): (u32, u32) = (900, 500);
    let margin = 40u32;
    let plot_w = w - margin * 2;
    let plot_h = h - margin * 2;

    let root = BitMapBackend::new(&out_path, (w, h)).into_drawing_area();
    root.fill(&WHITE)?;

    let n = u4_dists.len();
    if n < 2 {
        root.present()?;
        return Ok(());
    }
    let max_y = u4_dists.iter().chain(u8_dists.iter()).chain(u16_dists.iter())
        .cloned().fold(1.0f64, f64::max) * 1.1;

    // 座標変換クロージャ
    let to_px = |step: usize, val: f64| -> (i32, i32) {
        let x = margin as i32 + (step as f64 / (n - 1) as f64 * plot_w as f64) as i32;
        let y = (margin as i32 + plot_h as i32) - (val / max_y * plot_h as f64) as i32;
        (x, y)
    };

    // コンパイル通過列を薄緑で塗る
    for (i, &ok) in compile_flags.iter().enumerate() {
        if ok {
            let (x0, _) = to_px(i, 0.0);
            let (x1, _) = to_px(i + 1, 0.0);
            let y_top   = margin as i32;
            let y_bot   = (margin + plot_h) as i32;
            root.draw(&Rectangle::new(
                [(x0, y_top), (x1.min(w as i32 - margin as i32), y_bot)],
                RGBAColor(0, 200, 0, 0.20).filled(),
            ))?;
        }
    }

    // 軸ライン（黒）
    root.draw(&PathElement::new(
        vec![(margin as i32, margin as i32), (margin as i32, (margin + plot_h) as i32)],
        BLACK,
    ))?;
    root.draw(&PathElement::new(
        vec![(margin as i32, (margin + plot_h) as i32), ((margin + plot_w) as i32, (margin + plot_h) as i32)],
        BLACK,
    ))?;

    // u4 (赤)
    for i in 0..n - 1 {
        let (x0, y0) = to_px(i,     u4_dists[i]);
        let (x1, y1) = to_px(i + 1, u4_dists[i + 1]);
        root.draw(&PathElement::new(vec![(x0, y0), (x1, y1)], RED.stroke_width(2)))?;
    }

    // u8 (青)
    for i in 0..n - 1 {
        let (x0, y0) = to_px(i,     u8_dists[i]);
        let (x1, y1) = to_px(i + 1, u8_dists[i + 1]);
        root.draw(&PathElement::new(vec![(x0, y0), (x1, y1)], BLUE.stroke_width(2)))?;
    }

    // u16 (緑)
    for i in 0..n - 1 {
        let (x0, y0) = to_px(i,     u16_dists[i]);
        let (x1, y1) = to_px(i + 1, u16_dists[i + 1]);
        root.draw(&PathElement::new(vec![(x0, y0), (x1, y1)], GREEN.stroke_width(2)))?;
    }

    // コンパイル通過点 (u8 曲線上に黒丸)
    for (i, &ok) in compile_flags.iter().enumerate() {
        if ok {
            let (cx, cy) = to_px(i, u8_dists[i]);
            root.draw(&Circle::new((cx, cy), 5, BLACK.filled()))?;
        }
    }

    root.present()?;
    println!("  → {out_path}");
    Ok(())
}

// ────────────────────────────────────────────────────────────────────────────
// メイン
// ────────────────────────────────────────────────────────────────────────────
fn main() {
    fs::create_dir_all(OUT_DIR).unwrap();

    // typeid-consistency の aux rlibs を事前ビルド
    let aux_flags = build_aux_rlibs();

    let mut summary_rows: Vec<(String, usize, f64, f64, f64, usize)> = Vec::new();

    for &name in FILES {
        println!("\n{}", "=".repeat(55));
        println!("FILE: {name}");
        println!("{}", "=".repeat(55));

        // buggy コード（アノテーション除去済み）
        let buggy_raw = fs::read_to_string(format!("{DATASET}/{name}.rs"))
            .unwrap_or_default();
        let buggy = strip_annotations(&buggy_raw);

        // gold fix コード
        let gold = fs::read_to_string(format!("{GOLD_DIR}/{name}.rs"))
            .unwrap_or_default();

        let buggy_lines: Vec<&str> = buggy.lines().collect();
        let gold_lines:  Vec<&str> = gold.lines().collect();

        // diff → 中間状態列
        let ops    = lcs_diff(&buggy_lines, &gold_lines);
        let states = generate_states(&ops);

        let n_steps = states.len();
        let n_changes = n_steps - 1;
        println!("  steps: {n_steps}  (changes: {n_changes})");

        // gold fingerprint (距離の基準)
        let gold_u4  = u4_hist(&gold);
        let gold_u8  = u8_hist(&gold);
        let gold_u16 = u16_hist(&gold);

        // extra flags (typeid-consistency のみ aux rlibs を使用)
        let extra: &[String] = if name == "typeid-consistency" { &aux_flags } else { &[] };

        let mut u4_dists  = Vec::with_capacity(n_steps);
        let mut u8_dists  = Vec::with_capacity(n_steps);
        let mut u16_dists = Vec::with_capacity(n_steps);
        let mut compiles  = Vec::with_capacity(n_steps);

        for (step, code) in states.iter().enumerate() {
            let d4  = l2_dist_256(&u4_hist(code),  &gold_u4);
            let d8  = l2_dist_256(&u8_hist(code),  &gold_u8);
            let d16 = l2_dist_sparse(&u16_hist(code), &gold_u16);
            let ok  = compile_check(code, extra);

            u4_dists.push(d4);
            u8_dists.push(d8);
            u16_dists.push(d16);
            compiles.push(ok);

            let label = if ok { "✓" } else { "✗" };
            println!("  step {:>3}/{}: u4={:>8.1}  u8={:>8.1}  u16={:>9.1}  compile={label}", step, n_changes, d4, d8, d16);
        }

        // 最終ステップ（= gold）は距離 ≈ 0 のはず
        println!("  final(gold): u4={:.1}  u8={:.1}  u16={:.1}", 
            u4_dists.last().unwrap_or(&0.0),
            u8_dists.last().unwrap_or(&0.0),
            u16_dists.last().unwrap_or(&0.0));

        // 単調減少率
        let mono_u4  = monotonicity_ratio(&u4_dists);
        let mono_u8  = monotonicity_ratio(&u8_dists);
        let mono_u16 = monotonicity_ratio(&u16_dists);
        let n_compile = compiles.iter().filter(|&&c| c).count();

        println!("  monotonicity: u4={:.2}  u8={:.2}  u16={:.2}", mono_u4, mono_u8, mono_u16);
        println!("  compile passes: {n_compile}/{n_steps}");

        summary_rows.push((name.to_string(), n_changes, mono_u4, mono_u8, mono_u16, n_compile));

        // プロット
        if let Err(e) = plot_trajectory(name, &u4_dists, &u8_dists, &u16_dists, &compiles) {
            eprintln!("  plot error: {e}");
        }
    }

    // ─── summary.md 出力 ─────────────────────────────────────────────────
    let mut md = String::new();
    md.push_str("# E59 サマリー: fingerprint 粒度別 到達可能性\n\n");
    md.push_str("## 軌跡の単調減少率（1.0 = 完全単調、LLM-less 到達可能）\n\n");
    md.push_str("| ファイル | 変更数 | u4 mono | u8 mono | u16 mono | コンパイル通過数 |\n");
    md.push_str("|---------|--------|---------|---------|----------|------------------|\n");

    for (name, n_ch, m4, m8, m16, nc) in &summary_rows {
        let n_steps = n_ch + 1;
        md.push_str(&format!("| {name} | {n_ch} | {m4:.2} | {m8:.2} | {m16:.2} | {nc}/{n_steps} |\n"));
    }

    md.push_str("\n## 解釈\n\n");
    md.push_str("- **単調減少率 = 1.0**: その粒度なら gradient descent で正解に到達可能\n");
    md.push_str("- **< 1.0**: 局所最適点が存在し、LLM-less 探索は途中で止まる可能性あり\n");
    md.push_str("- **コンパイル通過数**: 正解経路上に存在するコンパイル可能な中間状態の数\n");
    md.push_str("\n## グラフ\n\n");
    for (name, ..) in &summary_rows {
        md.push_str(&format!("![{name}](/{name}_trajectory.png)\n\n"));
    }

    let sum_path = format!("{OUT_DIR}/summary.md");
    fs::write(&sum_path, &md).unwrap();
    println!("\n✓ summary → {sum_path}");
    println!("✓ E59 完了");
}
