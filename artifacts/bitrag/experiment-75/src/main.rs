// 実験No.75: 保存則の破裂点 — 4ビット演算ニブルによる全状態列挙
//
// 4ビット演算ニブル:
//   bit3 = L_del : 左(buggy固有)から削除
//   bit2 = R_del : 右(gold固有) から削除
//   bit1 = L_ins : 左(buggy固有)に挿入
//   bit0 = R_ins : 右(gold固有) に挿入
//
//   del_side = nibble[3:2] = (op >> 2) & 3
//   ins_side = nibble[1:0] = op & 3
//
// 保存則: popcount(del_side) == popcount(ins_side)
// 破裂点: popcount(del_side) != popcount(ins_side)
//
// 論理演算:
//   conserved = (del_side == ins_side)
//             OR (del_side != 0 AND del_side != 3 AND ins_side != 0 AND ins_side != 3)
//
// 全16状態を 5 ペア × 各状態でシミュレートし
// gold 被覆率軌跡・|Gv|変化・到達速度を比較する

use std::collections::{BTreeSet, HashMap, HashSet};
use std::fs;
use std::io::Write;

use plotters::prelude::*;

// ─────────────────────────────────────────────────────────────────
// ビット定数
// ─────────────────────────────────────────────────────────────────

const L_DEL: u8 = 0b1000;  // bit3
const R_DEL: u8 = 0b0100;  // bit2
const L_INS: u8 = 0b0010;  // bit1
const R_INS: u8 = 0b0001;  // bit0

fn op_name(op: u8) -> String {
    let mut parts = Vec::new();
    if op & L_DEL != 0 { parts.push("L_del"); }
    if op & R_DEL != 0 { parts.push("R_del"); }
    if op & L_INS != 0 { parts.push("L_ins"); }
    if op & R_INS != 0 { parts.push("R_ins"); }
    if parts.is_empty() { "no-op".to_string() } else { parts.join("+") }
}

fn size_delta(op: u8) -> i32 {
    let del = ((op >> 3) & 1) + ((op >> 2) & 1);
    let ins = ((op >> 1) & 1) + (op & 1);
    ins as i32 - del as i32
}

fn is_conserved(op: u8) -> bool {
    let del = (op >> 2) & 3u8;
    let ins = op & 3u8;
    del.count_ones() == ins.count_ones()
}

// 論理演算による保存則チェック (XOR + AND による閉形式)
fn is_conserved_logic(op: u8) -> bool {
    let del = (op >> 2) & 3u8;
    let ins = op & 3u8;
    // conserved ↔ (del == ins) OR (del ∉ {0,3} AND ins ∉ {0,3})
    (del == ins) || (del != 0 && del != 3 && ins != 0 && ins != 3)
}

// ─────────────────────────────────────────────────────────────────
// パス定数
// ─────────────────────────────────────────────────────────────────

const CORPUS_DIR: &str = "artifacts/bitrag/experiment-36/github_corpus";
const BUGGY_DIR:  &str = "artifacts/bitrag/experiment-38/rust_ui_dataset";
const GOLD_DIR:   &str = "artifacts/bitrag/experiment-59/gold";
const RESULTS:    &str = "artifacts/bitrag/experiment-75/results";

const PAIR_NAMES: &[&str] = &[
    "type-ascription",
    "type-check-defaults",
    "type-unsatisfiable",
    "typeid-consistency",
    "verbose",
];

// ─────────────────────────────────────────────────────────────────
// n-gram
// ─────────────────────────────────────────────────────────────────

fn gram_set(text: &str) -> BTreeSet<String> {
    let ch: Vec<char> = text.chars().collect();
    let mut g = BTreeSet::new();
    for n in [2usize, 3, 4] {
        if ch.len() >= n {
            for i in 0..=ch.len() - n {
                g.insert(ch[i..i + n].iter().collect::<String>());
            }
        }
    }
    g
}

fn build_idf(gram_lists: &[BTreeSet<String>]) -> HashMap<String, f64> {
    let n = gram_lists.len() as f64;
    let mut df: HashMap<String, usize> = HashMap::new();
    for gl in gram_lists { for g in gl { *df.entry(g.clone()).or_default() += 1; } }
    df.into_iter()
        .map(|(g, f)| (g, ((n + 1.0) / (f as f64 + 1.0)).ln() + 1.0))
        .collect()
}

fn sorted_idf_desc(grams: &BTreeSet<String>, idf: &HashMap<String, f64>) -> Vec<String> {
    let mut v: Vec<(&String, f64)> = grams.iter()
        .map(|g| (g, idf.get(g).copied().unwrap_or(0.0)))
        .collect();
    v.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap());
    v.into_iter().map(|(g, _)| g.clone()).collect()
}

fn gold_coverage(gv: &BTreeSet<String>, gj: &BTreeSet<String>) -> f64 {
    if gj.is_empty() { return 0.0; }
    gv.intersection(gj).count() as f64 / gj.len() as f64
}

// ─────────────────────────────────────────────────────────────────
// ファイルロード
// ─────────────────────────────────────────────────────────────────

fn load_corpus(dir: &str) -> Vec<BTreeSet<String>> {
    let mut out = Vec::new();
    fn walk(dir: &str, out: &mut Vec<BTreeSet<String>>) {
        if let Ok(entries) = fs::read_dir(dir) {
            let mut paths: Vec<_> = entries.flatten().map(|e| e.path()).collect();
            paths.sort();
            for p in paths {
                if p.is_dir() { walk(p.to_str().unwrap(), out); }
                else if p.extension().map(|e| e == "rs").unwrap_or(false) {
                    if let Ok(t) = fs::read_to_string(&p) { out.push(gram_set(&t)); }
                }
            }
        }
    }
    walk(dir, &mut out);
    out
}

fn load_file(path: &str) -> Option<BTreeSet<String>> {
    fs::read_to_string(path).ok().map(|t| gram_set(&t))
}

// ─────────────────────────────────────────────────────────────────
// シミュレーション: 1ペア × 1op状態
// 最大 SIM_STEPS ステップで del_seq / ins_seq をサイクル消費
// ─────────────────────────────────────────────────────────────────

const SIM_STEPS: usize = 600;

struct SimResult {
    cov_at_end:    f64,
    gv_size_at_end: usize,
    steps_to_full: Option<usize>, // gold coverage == 1.0 に達した最小ステップ
    cov_curve:     Vec<f64>,      // step ごとの gold coverage
    gv_curve:      Vec<i64>,      // step ごとの |Gv| (delta from start)
}

fn simulate(
    op: u8,
    gi: &BTreeSet<String>,
    gj: &BTreeSet<String>,
    del_seq: &[String],  // L_del 候補 (buggy固有 IDF降順)
    ins_seq: &[String],  // R_ins 候補 (gold固有 IDF降順)
    del_seq_r: &[String],// R_del 候補 (gold固有 → 削除方向; IDF降順)
    ins_seq_l: &[String],// L_ins 候補 (buggy固有 → 戻し方向; IDF降順)
) -> SimResult {
    let init_size = gi.len() as i64;
    let mut gv: BTreeSet<String> = gi.clone();

    let mut ldel_ptr = 0usize;
    let mut rdel_ptr = 0usize;
    let mut lins_ptr = 0usize;
    let mut rins_ptr = 0usize;

    let mut cov_curve = vec![gold_coverage(&gv, gj)];
    let mut gv_curve  = vec![0i64];
    let mut steps_to_full: Option<usize> = None;

    for step in 0..SIM_STEPS {
        // L_del: buggy固有を削除
        if op & L_DEL != 0 && ldel_ptr < del_seq.len() {
            gv.remove(&del_seq[ldel_ptr]);
            ldel_ptr += 1;
        }
        // R_del: gold固有を削除 (逆方向)
        if op & R_DEL != 0 && rdel_ptr < del_seq_r.len() {
            gv.remove(&del_seq_r[rdel_ptr]);
            rdel_ptr += 1;
        }
        // L_ins: buggy固有を再挿入 (逆方向)
        if op & L_INS != 0 && lins_ptr < ins_seq_l.len() {
            gv.insert(ins_seq_l[lins_ptr].clone());
            lins_ptr += 1;
        }
        // R_ins: gold固有を挿入
        if op & R_INS != 0 && rins_ptr < ins_seq.len() {
            gv.insert(ins_seq[rins_ptr].clone());
            rins_ptr += 1;
        }

        let cov = gold_coverage(&gv, gj);
        cov_curve.push(cov);
        gv_curve.push(gv.len() as i64 - init_size);

        if steps_to_full.is_none() && cov >= 1.0 {
            steps_to_full = Some(step + 1);
        }
    }

    SimResult {
        cov_at_end:     *cov_curve.last().unwrap(),
        gv_size_at_end: gv.len(),
        steps_to_full,
        cov_curve,
        gv_curve,
    }
}

// ─────────────────────────────────────────────────────────────────
// PNG: gold coverage 軌跡 (選択した op 状態の比較)
// ─────────────────────────────────────────────────────────────────

fn draw_trajectories(
    path: &str,
    curves: &[(u8, Vec<f64>)],
    max_steps: usize,
) -> Result<(), Box<dyn std::error::Error>> {
    let root = BitMapBackend::new(path, (800, 360)).into_drawing_area();
    root.fill(&WHITE)?;

    let x_max = max_steps.min(SIM_STEPS + 1) as f64;
    let mut chart = ChartBuilder::on(&root)
        .margin(20)
        .x_label_area_size(0)
        .y_label_area_size(0)
        .build_cartesian_2d(0f64..x_max, 0f64..1.05f64)?;

    chart.configure_mesh().disable_mesh().draw()?;

    let palette: &[RGBColor] = &[RED, BLUE, GREEN, MAGENTA, CYAN,
                                  RGBColor(255,128,0), RGBColor(128,0,255),
                                  RGBColor(0,128,0), RGBColor(128,128,0)];

    for (i, (_, curve)) in curves.iter().enumerate() {
        let color = palette[i % palette.len()];
        let data: Vec<(f64, f64)> = curve.iter().enumerate()
            .take(max_steps + 1)
            .map(|(x, &y)| (x as f64, y))
            .collect();
        chart.draw_series(LineSeries::new(data, color.stroke_width(2)))?;
    }

    root.present()?;
    Ok(())
}

// ─────────────────────────────────────────────────────────────────
// main
// ─────────────────────────────────────────────────────────────────

fn main() {
    fs::create_dir_all(RESULTS).unwrap();

    let corpus_grams = load_corpus(CORPUS_DIR);
    let idf = build_idf(&corpus_grams);

    let mut report = String::new();
    report.push_str("# 実験No.75: 保存則の破裂点 — 4ビット演算ニブル全状態列挙\n\n");

    // ─────────────────────────────────────────────
    // Section 1: 16状態の論理分類表
    // ─────────────────────────────────────────────

    report.push_str("## Section 1: 16状態の論理分類\n\n");
    report.push_str("```\n");
    report.push_str("4ビット演算ニブル: [L_del | R_del | L_ins | R_ins]\n");
    report.push_str("                    bit3    bit2    bit1    bit0\n");
    report.push_str("del_side = (op >> 2) & 3\n");
    report.push_str("ins_side = op & 3\n");
    report.push_str("保存則:  popcount(del_side) == popcount(ins_side)\n");
    report.push_str("論理式:  (del_side == ins_side)\n");
    report.push_str("      OR (del_side ∉ {00,11} AND ins_side ∉ {00,11})\n");
    report.push_str("```\n\n");

    report.push_str("| op | 2進 | 操作 | Δ|Gv| | 保存則 | 論理式 |\n");
    report.push_str("|---|---|---|---|---|---|\n");

    for op in 0u8..16 {
        let conserved   = is_conserved(op);
        let conserved_l = is_conserved_logic(op);
        let delta = size_delta(op);
        let mark = if conserved { "✓" } else { "破裂" };
        let delta_str = if delta == 0 { "0".to_string() }
                        else if delta > 0 { format!("+{}", delta) }
                        else { delta.to_string() };
        // 論理式の一致確認
        assert_eq!(conserved, conserved_l, "op={}", op);
        report.push_str(&format!(
            "| {:X}h | {:04b} | {} | {} | {} | ✓ |\n",
            op, op, op_name(op), delta_str, mark,
        ));
    }
    report.push_str("\n");

    // ─────────────────────────────────────────────
    // Section 2: 各ペアで全16状態をシミュレート
    // ─────────────────────────────────────────────

    report.push_str("## Section 2: ペア別シミュレーション (全16状態)\n\n");

    // 特に注目する op 状態
    let highlight_ops: &[u8] = &[
        0b1001, // E74: L_del + R_ins (保存, 正方向)
        0b0110, // 逆保存: R_del + L_ins
        0b0001, // R_ins only (挿入のみ破裂)
        0b1000, // L_del only (削除のみ破裂)
        0b0011, // 両挿入 (成長破裂)
        0b1100, // 両削除 (収縮破裂)
        0b1111, // 全操作 (保存, 全方向)
        0b1010, // L_del + L_ins (同側保存)
        0b0101, // R_del + R_ins (同側保存)
    ];

    for pair_name in PAIR_NAMES {
        let buggy_path = format!("{}/{}.rs", BUGGY_DIR, pair_name);
        let gold_path  = format!("{}/{}.rs", GOLD_DIR, pair_name);
        let gi = match load_file(&buggy_path) { Some(g) => g, None => continue };
        let gj = match load_file(&gold_path)  { Some(g) => g, None => continue };

        let gi_only: BTreeSet<String> = gi.difference(&gj).cloned().collect();
        let gj_only: BTreeSet<String> = gj.difference(&gi).cloned().collect();

        // スワップ列
        let del_seq   = sorted_idf_desc(&gi_only, &idf); // L_del用
        let ins_seq   = sorted_idf_desc(&gj_only, &idf); // R_ins用
        let del_seq_r = sorted_idf_desc(&gj_only, &idf); // R_del用 (gold固有を削除)
        let ins_seq_l = sorted_idf_desc(&gi_only, &idf); // L_ins用 (buggy固有を戻す)

        report.push_str(&format!("### ペア: {}\n", pair_name));
        report.push_str(&format!(
            "|Gi_only|={} |Gj_only|={} 初期gold被覆={:.4}\n\n",
            gi_only.len(), gj_only.len(),
            gold_coverage(&gi, &gj),
        ));

        report.push_str("| op | 操作 | 保存則 | Δ|Gv|/step | 最終gold被覆 | k*(到達step) |\n");
        report.push_str("|---|---|---|---|---|---|\n");

        let mut plot_curves: Vec<(u8, Vec<f64>)> = Vec::new();

        for op in highlight_ops {
            let r = simulate(*op, &gi, &gj, &del_seq, &ins_seq, &del_seq_r, &ins_seq_l);
            let conserved = is_conserved(*op);
            let delta = size_delta(*op);
            let delta_str = if delta == 0 { "0".to_string() }
                            else if delta > 0 { format!("+{}", delta) }
                            else { delta.to_string() };
            let k_str = match r.steps_to_full {
                Some(k) => format!("{}", k),
                None => format!("未達({:.3})", r.cov_at_end),
            };
            report.push_str(&format!(
                "| {:04b} | {} | {} | {} | {:.4} | {} |\n",
                op, op_name(*op),
                if conserved { "✓" } else { "破裂" },
                delta_str,
                r.cov_at_end,
                k_str,
            ));
            plot_curves.push((*op, r.cov_curve));
        }
        report.push_str("\n");

        // PNG
        let png_path = format!("{}/rupture_{}.png", RESULTS, pair_name);
        let max_plot_steps = {
            // 最も早く到達するものに合わせる
            let min_k = highlight_ops.iter().filter_map(|&op| {
                let r = simulate(op, &gi, &gj, &del_seq, &ins_seq, &del_seq_r, &ins_seq_l);
                r.steps_to_full
            }).min().unwrap_or(SIM_STEPS);
            (min_k * 3).min(SIM_STEPS)
        };
        match draw_trajectories(&png_path, &plot_curves, max_plot_steps) {
            Ok(_)  => { report.push_str(&format!("グラフ: `{}`\n\n", png_path)); }
            Err(e) => eprintln!("PNG error: {}", e),
        }
    }

    // ─────────────────────────────────────────────
    // Section 3: 全ペア × 全16状態 熱地図サマリ
    // ─────────────────────────────────────────────

    report.push_str("## Section 3: 全ペア × 全16状態 gold被覆率(最終)\n\n");
    report.push_str("| op | 操作 | 保存 | Δ |");
    for p in PAIR_NAMES { report.push_str(&format!(" {} |", &p[..5])); }
    report.push_str("\n");
    report.push_str("|---|---|---|---|");
    for _ in PAIR_NAMES { report.push_str("---|"); }
    report.push_str("\n");

    for op in 0u8..16 {
        let conserved = is_conserved(op);
        let delta = size_delta(op);
        let delta_str = if delta == 0 { "=".to_string() }
                        else if delta > 0 { format!("+{}", delta) }
                        else { delta.to_string() };

        report.push_str(&format!("| {:04b} | {} | {} | {} |",
            op, op_name(op),
            if conserved { "✓" } else { "×" },
            delta_str,
        ));

        for pair_name in PAIR_NAMES {
            let buggy_path = format!("{}/{}.rs", BUGGY_DIR, pair_name);
            let gold_path  = format!("{}/{}.rs", GOLD_DIR, pair_name);
            if let (Some(gi), Some(gj)) = (load_file(&buggy_path), load_file(&gold_path)) {
                let gi_only: BTreeSet<String> = gi.difference(&gj).cloned().collect();
                let gj_only: BTreeSet<String> = gj.difference(&gi).cloned().collect();
                let del_seq   = sorted_idf_desc(&gi_only, &idf);
                let ins_seq   = sorted_idf_desc(&gj_only, &idf);
                let del_seq_r = sorted_idf_desc(&gj_only, &idf);
                let ins_seq_l = sorted_idf_desc(&gi_only, &idf);
                let r = simulate(op, &gi, &gj, &del_seq, &ins_seq, &del_seq_r, &ins_seq_l);
                let k = match r.steps_to_full {
                    Some(k) => format!("k={}", k),
                    None    => format!("{:.2}", r.cov_at_end),
                };
                report.push_str(&format!(" {} |", k));
            } else {
                report.push_str(" - |");
            }
        }
        report.push_str("\n");
    }
    report.push_str("\n");

    // ─────────────────────────────────────────────
    // Section 4: 保存則 vs 破裂点の gold 到達能力まとめ
    // ─────────────────────────────────────────────

    report.push_str("## Section 4: 考察\n\n");
    report.push_str("### 論理演算による保存則\n");
    report.push_str("```\n");
    report.push_str("del = (op >> 2) & 3        // 上位2bit = 削除側\n");
    report.push_str("ins = op & 3               // 下位2bit = 挿入側\n");
    report.push_str("\n");
    report.push_str("conserved = (del == ins)\n");
    report.push_str("          | (del != 0 & del != 3 & ins != 0 & ins != 3)\n");
    report.push_str("\n");
    report.push_str("// 等価: del.count_ones() == ins.count_ones()\n");
    report.push_str("// 等価: popcount(op >> 2) == popcount(op & 3)\n");
    report.push_str("```\n\n");

    report.push_str("### 破裂点の種類\n");
    report.push_str("| 種別 | op例 | Δ|Gv| | 意味 |\n");
    report.push_str("|---|---|---|---|\n");
    report.push_str("| 挿入のみ破裂 | 0001 (R_ins) | +1 | gold gram が追加され続ける。|Gv|は無制限成長 |\n");
    report.push_str("| 削除のみ破裂 | 1000 (L_del) | -1 | buggy gram が消える。|Gv|は収縮し最終的に∩のみ |\n");
    report.push_str("| 両挿入破裂   | 0011 (両ins) | +2 | 最速成長。gold 被覆が最速だが |Gv| が肥大 |\n");
    report.push_str("| 両削除破裂   | 1100 (両del) | -2 | 最速収縮。gram が枯渇 |\n");
    report.push_str("| 逆保存       | 0110         |  0 | |Gv|一定だが gold から遠ざかる |\n\n");

    let md_path = format!("{}/result.md", RESULTS);
    let mut f = fs::File::create(&md_path).unwrap();
    f.write_all(report.as_bytes()).unwrap();
    println!("{}", report);
    println!("=== 保存: {} ===", md_path);
}
