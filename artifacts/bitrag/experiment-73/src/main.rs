// 実験No.73: 虚構挿入 × Rust修正 (E9-E13 統合)
//
// E9:  Gram行列 G = S·Sᵀ  → 5 buggyファイル間の類似度構造
// E10: char-bitset + popcount → 高速 Jaccard (u64 bitmap)
// E11: interpolate(Gi, Gj, α) → buggy→gold 仮想中間状態
// E12: 虚構挿入点追跡 → corpus Rustファイルがどの α で挿入されるか
// E13: 仮想トークン対 → buggy固有 gram × gold固有 gram の共起なし対
//
// コーパス: experiment-36/github_corpus/ (35 .rs ファイル)
// buggy:   experiment-38/rust_ui_dataset/ (5 .rs ファイル)
// gold:    experiment-59/gold/            (5 .rs ファイル)

use std::collections::{BTreeSet, HashMap, HashSet};
use std::fs;
use std::io::Write;

use plotters::prelude::*;

// ─────────────────────────────────────────────────────────────────
// パス定数
// ─────────────────────────────────────────────────────────────────

const CORPUS_DIR: &str = "artifacts/bitrag/experiment-36/github_corpus";
const BUGGY_DIR:  &str = "artifacts/bitrag/experiment-38/rust_ui_dataset";
const GOLD_DIR:   &str = "artifacts/bitrag/experiment-59/gold";
const RESULTS:    &str = "artifacts/bitrag/experiment-73/results";

const PAIR_NAMES: &[&str] = &[
    "type-ascription",
    "type-check-defaults",
    "type-unsatisfiable",
    "typeid-consistency",
    "verbose",
];

// ─────────────────────────────────────────────────────────────────
// n-gram (char, n=2,3,4)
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

// ─────────────────────────────────────────────────────────────────
// IDF
// ─────────────────────────────────────────────────────────────────

fn build_idf(gram_lists: &[BTreeSet<String>]) -> HashMap<String, f64> {
    let n = gram_lists.len() as f64;
    let mut df: HashMap<String, usize> = HashMap::new();
    for gl in gram_lists {
        for g in gl { *df.entry(g.clone()).or_default() += 1; }
    }
    df.into_iter()
        .map(|(g, f)| (g, ((n + 1.0) / (f as f64 + 1.0)).ln() + 1.0))
        .collect()
}

// ─────────────────────────────────────────────────────────────────
// 転置インデックス
// ─────────────────────────────────────────────────────────────────

fn build_inv<'a>(gram_lists: &'a [BTreeSet<String>]) -> HashMap<&'a str, HashSet<usize>> {
    let mut inv: HashMap<&str, HashSet<usize>> = HashMap::new();
    for (i, gl) in gram_lists.iter().enumerate() {
        for g in gl { inv.entry(g.as_str()).or_default().insert(i); }
    }
    inv
}

// ─────────────────────────────────────────────────────────────────
// 補間 (E11 / E12 / E13)
// gi=buggy, gj=gold, α=0→1: IDF降順で sym から採用
// ─────────────────────────────────────────────────────────────────

fn interpolate(
    gi: &BTreeSet<String>,
    gj: &BTreeSet<String>,
    alpha: f64,
    idf: &HashMap<String, f64>,
) -> BTreeSet<String> {
    let inter: BTreeSet<String> = gi.intersection(gj).cloned().collect();
    let mut sym: Vec<(&String, f64)> = gi
        .symmetric_difference(gj)
        .map(|g| (g, idf.get(g).copied().unwrap_or(0.0)))
        .collect();
    sym.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap());
    let k = if alpha > 0.0 {
        ((sym.len() as f64 * alpha) as usize).max(1)
    } else {
        0
    };
    let mut gv = inter;
    for (g, _) in sym.iter().take(k) { gv.insert((*g).clone()); }
    gv
}

// ─────────────────────────────────────────────────────────────────
// IDF 重み付きスコア (E11)
// ─────────────────────────────────────────────────────────────────

fn score_doc(gv: &BTreeSet<String>, di: &BTreeSet<String>, idf: &HashMap<String, f64>) -> f64 {
    gv.intersection(di)
        .map(|g| idf.get(g).copied().unwrap_or(0.0))
        .sum()
}

// ─────────────────────────────────────────────────────────────────
// Jaccard (char bitset u64 — E10 方式)
// ─────────────────────────────────────────────────────────────────

fn char_bitmap(s: &BTreeSet<String>) -> [u64; 2] {
    // ASCII 0-127 を 2×u64 にマッピング
    let mut bm = [0u64; 2];
    for g in s {
        for c in g.chars() {
            let idx = (c as usize).min(127);
            bm[idx / 64] |= 1u64 << (idx % 64);
        }
    }
    bm
}

fn jaccard_bitmap(a: &[u64; 2], b: &[u64; 2]) -> f64 {
    let and_pc = (a[0] & b[0]).count_ones() + (a[1] & b[1]).count_ones();
    let or_pc  = (a[0] | b[0]).count_ones() + (a[1] | b[1]).count_ones();
    if or_pc == 0 { 0.0 } else { and_pc as f64 / or_pc as f64 }
}

// ─────────────────────────────────────────────────────────────────
// Gram行列 G = S·Sᵀ  (E9)
// S[i][j] = Jaccard(buggy_i, corpus_j)
// G[i][k] = Σ_j S[i][j] * S[k][j]
// ─────────────────────────────────────────────────────────────────

fn gram_matrix(
    buggy_grams: &[BTreeSet<String>],
    corpus_grams: &[BTreeSet<String>],
) -> Vec<Vec<f64>> {
    let nb = buggy_grams.len();
    let nc = corpus_grams.len();

    let buggy_bm: Vec<[u64; 2]> = buggy_grams.iter().map(char_bitmap).collect();
    let corp_bm:  Vec<[u64; 2]> = corpus_grams.iter().map(char_bitmap).collect();

    // S[i][j]
    let s: Vec<Vec<f64>> = (0..nb).map(|i|
        (0..nc).map(|j| jaccard_bitmap(&buggy_bm[i], &corp_bm[j])).collect()
    ).collect();

    // G = S·Sᵀ
    let mut g = vec![vec![0.0f64; nb]; nb];
    for i in 0..nb {
        for k in 0..nb {
            g[i][k] = (0..nc).map(|j| s[i][j] * s[k][j]).sum();
        }
    }
    g
}

// ─────────────────────────────────────────────────────────────────
// 仮想トークン対カウント (E13)
// gi_only × gj_only のうち corpus 内で共起しないペア
// ─────────────────────────────────────────────────────────────────

fn count_virtual_pairs(
    gv: &BTreeSet<String>,
    gi_only: &BTreeSet<String>,
    gj_only: &BTreeSet<String>,
    inv: &HashMap<&str, HashSet<usize>>,
) -> usize {
    let gv_w: Vec<&String> = gi_only.iter().filter(|g| gv.contains(*g)).collect();
    let gv_e: Vec<&String> = gj_only.iter().filter(|g| gv.contains(*g)).collect();

    let mut count = 0usize;
    for gw in &gv_w {
        let dw = inv.get(gw.as_str());
        for ge in &gv_e {
            let de = inv.get(ge.as_str());
            let is_virtual = match (dw, de) {
                (Some(a), Some(b)) => a.is_disjoint(b),
                _ => true,
            };
            if is_virtual { count += 1; }
        }
    }
    count
}

// ─────────────────────────────────────────────────────────────────
// ファイルロード
// ─────────────────────────────────────────────────────────────────

fn load_corpus(dir: &str) -> Vec<(String, BTreeSet<String>)> {
    let mut out = Vec::new();
    fn walk(dir: &str, out: &mut Vec<(String, BTreeSet<String>)>) {
        if let Ok(entries) = fs::read_dir(dir) {
            let mut paths: Vec<_> = entries.flatten().map(|e| e.path()).collect();
            paths.sort();
            for p in paths {
                if p.is_dir() {
                    walk(p.to_str().unwrap(), out);
                } else if p.extension().map(|e| e == "rs").unwrap_or(false) {
                    if let Ok(text) = fs::read_to_string(&p) {
                        out.push((p.to_string_lossy().to_string(), gram_set(&text)));
                    }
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
// PNG グラフ: gold coverage + corpus reach 曲線 (全5ペア)
// ─────────────────────────────────────────────────────────────────

fn draw_curves(
    path: &str,
    steps: &[f64],
    coverages: &[Vec<f64>],   // [pair][step]
    reaches:   &[Vec<f64>],   // [pair][step] (normalized 0-1)
) -> Result<(), Box<dyn std::error::Error>> {
    let root = BitMapBackend::new(path, (720, 320)).into_drawing_area();
    root.fill(&WHITE)?;

    let mut chart = ChartBuilder::on(&root)
        .margin(20)
        .x_label_area_size(0)
        .y_label_area_size(0)
        .build_cartesian_2d(0f64..1f64, 0f64..1f64)?;

    chart.configure_mesh().disable_mesh().draw()?;

    let palette = [RED, BLUE, GREEN, MAGENTA, CYAN];

    for (pair_idx, cov) in coverages.iter().enumerate() {
        let color = palette[pair_idx % palette.len()];
        let data: Vec<(f64, f64)> = steps.iter().zip(cov.iter()).map(|(&x, &y)| (x, y)).collect();
        chart.draw_series(LineSeries::new(data, color.stroke_width(2)))?;
    }

    // corpus reach (dashed style — dotted via point series every 4 steps)
    for (pair_idx, reach) in reaches.iter().enumerate() {
        let color = palette[pair_idx % palette.len()];
        let data: Vec<(f64, f64)> = steps.iter().step_by(4).zip(reach.iter().step_by(4))
            .map(|(&x, &y)| (x, y)).collect();
        chart.draw_series(PointSeries::of_element(
            data,
            3,
            color,
            &|c, s, st| EmptyElement::at(c) + Circle::new((0, 0), s, st.filled()),
        ))?;
    }

    root.present()?;
    Ok(())
}

// ─────────────────────────────────────────────────────────────────
// main
// ─────────────────────────────────────────────────────────────────

fn main() {
    fs::create_dir_all(RESULTS).unwrap();

    // コーパス読み込み
    let corpus = load_corpus(CORPUS_DIR);
    let corpus_grams: Vec<BTreeSet<String>> = corpus.iter().map(|(_, g)| g.clone()).collect();
    let corpus_names: Vec<&str> = corpus.iter().map(|(n, _)| n.as_str()).collect();

    // IDF はコーパスのみから構築
    let idf = build_idf(&corpus_grams);

    // 転置インデックス
    let inv = build_inv(&corpus_grams);

    // α ステップ
    let steps: Vec<f64> = (0..=50).map(|i| i as f64 * 0.02).collect();

    // 各ペアの結果蓄積
    let mut all_coverages: Vec<Vec<f64>> = Vec::new();
    let mut all_reaches:   Vec<Vec<f64>> = Vec::new();
    let mut buggy_grams:   Vec<BTreeSet<String>> = Vec::new();

    let mut report = String::new();
    report.push_str("# 実験No.73: 虚構挿入 × Rust修正 (E9-E13 統合)\n\n");
    report.push_str("## 概要\n");
    report.push_str("- E9:  Gram行列 G=S·Sᵀ  → 5 buggy ファイル間の潜在構造\n");
    report.push_str("- E10: char-bitset + popcount → 高速 Jaccard\n");
    report.push_str("- E11: interpolate(Gi, Gj, α) → buggy→gold 仮想中間状態\n");
    report.push_str("- E12: 虚構挿入点追跡 → corpus ファイルが挿入される α\n");
    report.push_str("- E13: 仮想トークン対 → buggy固有×gold固有 gram の共起なし対\n");
    report.push_str(&format!("- corpus: {} ファイル ({} gram種)\n", corpus.len(), idf.len()));
    report.push_str("\n---\n\n");

    for name in PAIR_NAMES {
        let buggy_path = format!("{}/{}.rs", BUGGY_DIR, name);
        let gold_path  = format!("{}/{}.rs", GOLD_DIR, name);

        let gi = match load_file(&buggy_path) {
            Some(g) => g,
            None => { eprintln!("buggy not found: {}", buggy_path); continue; }
        };
        let gj = match load_file(&gold_path) {
            Some(g) => g,
            None => { eprintln!("gold not found: {}", gold_path); continue; }
        };

        buggy_grams.push(gi.clone());

        let gi_only: BTreeSet<String> = gi.difference(&gj).cloned().collect();
        let gj_only: BTreeSet<String> = gj.difference(&gi).cloned().collect();

        report.push_str(&format!("## ペア: {}\n", name));
        report.push_str(&format!(
            "- |Gi| (buggy)={} |Gj| (gold)={} |Gi∩Gj|={} |Gi△Gj|={}\n",
            gi.len(), gj.len(),
            gi.intersection(&gj).count(),
            gi.symmetric_difference(&gj).count(),
        ));
        report.push_str(&format!(
            "- buggy固有 |Gi_only|={} gold固有 |Gj_only|={}\n",
            gi_only.len(), gj_only.len(),
        ));
        report.push_str("\n");

        // α 掃引
        let mut cov_curve:   Vec<f64> = Vec::new();
        let mut reach_curve: Vec<f64> = Vec::new();
        let mut vtok_curve:  Vec<usize> = Vec::new();

        let mut insertion_alpha: Vec<Option<f64>> = vec![None; corpus.len()];
        let mut alpha_opt   = 0f64;
        let mut cov_max     = 0f64;

        for &alpha in &steps {
            let gv = interpolate(&gi, &gj, alpha, &idf);

            // gold coverage
            let cov = if gj.is_empty() { 0.0 } else {
                gv.intersection(&gj).count() as f64 / gj.len() as f64
            };
            cov_curve.push(cov);
            if cov > cov_max { cov_max = cov; alpha_opt = alpha; }

            // corpus reach (E12)
            let mut reach = 0usize;
            for (i, cg) in corpus_grams.iter().enumerate() {
                if insertion_alpha[i].is_some() { reach += 1; continue; }
                if score_doc(&gv, cg, &idf) > 0.0 {
                    insertion_alpha[i] = Some(alpha);
                    reach += 1;
                }
            }
            reach_curve.push(reach as f64 / corpus.len() as f64);

            // virtual token pairs (E13)
            let vt = count_virtual_pairs(&gv, &gi_only, &gj_only, &inv);
            vtok_curve.push(vt);
        }

        // 虚構挿入点ランキング (先頭10件)
        let mut ins_order: Vec<(f64, usize)> = insertion_alpha.iter()
            .enumerate()
            .filter_map(|(i, a)| a.map(|aa| (aa, i)))
            .collect();
        ins_order.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());

        report.push_str("### α 掃引サマリ\n");
        report.push_str("| α | |Gv| | gold被覆率 | corpus挿入数 | 仮想トークン対 |\n");
        report.push_str("|---|---|---|---|---|\n");

        let gv_sizes: Vec<usize> = steps.iter().map(|&a| interpolate(&gi, &gj, a, &idf).len()).collect();

        for (idx, &alpha) in steps.iter().enumerate().step_by(5) {
            report.push_str(&format!(
                "| {:.2} | {} | {:.3} | {:.2} | {} |\n",
                alpha,
                gv_sizes[idx],
                cov_curve[idx],
                reach_curve[idx],
                vtok_curve[idx],
            ));
        }
        report.push_str("\n");

        report.push_str(&format!(
            "**α_opt={:.2}  gold_coverage_max={:.4}**\n",
            alpha_opt, cov_max,
        ));

        let vt_at_opt = vtok_curve[steps.iter()
            .position(|&a| (a - alpha_opt).abs() < 0.001).unwrap_or(0)];
        report.push_str(&format!(
            "- α_opt での仮想トークン対数: {}\n",
            vt_at_opt,
        ));

        // 虚構挿入点 先頭10件
        report.push_str("- 最初に挿入された corpus ファイル (先頭10件):\n");
        for (aa, i) in ins_order.iter().take(10) {
            let short: String = corpus_names[*i].chars().rev().take(40).collect::<String>()
                .chars().rev().collect();
            report.push_str(&format!("  - α={:.2}  {}\n", aa, short));
        }

        // 未到達
        let unreachable = insertion_alpha.iter().filter(|x| x.is_none()).count();
        if unreachable > 0 {
            report.push_str(&format!("- α=1.0 でも未挿入: {} ファイル\n", unreachable));
        }

        report.push_str("\n");
        all_coverages.push(cov_curve);
        all_reaches.push(reach_curve);
    }

    // ─────────────────────────────────────────────
    // Gram 行列 G = S·Sᵀ (E9)
    // ─────────────────────────────────────────────

    if buggy_grams.len() == PAIR_NAMES.len() {
        let g_mat = gram_matrix(&buggy_grams, &corpus_grams);

        report.push_str("## Gram 行列 G = S·Sᵀ (E9)\n");
        report.push_str("S[i][j] = Jaccard(buggy_i, corpus_j) (char-bitset E10)\n\n");

        // ヘッダ
        let head: Vec<&str> = PAIR_NAMES.iter().map(|n| n.split('-').last().unwrap_or(n)).collect();
        report.push_str(&format!("| | {} |\n", head.join(" | ")));
        report.push_str(&format!("|{}\n", "---|".repeat(PAIR_NAMES.len() + 1)));

        for (i, row) in g_mat.iter().enumerate() {
            let vals: Vec<String> = row.iter().map(|v| format!("{:.4}", v)).collect();
            report.push_str(&format!("| {} | {} |\n", head[i], vals.join(" | ")));
        }
        report.push_str("\n");

        // 対角要素の注記
        report.push_str("注: 対角要素 G[i][i] = Σ_j S[i][j]² (corpus 経由の自己内積)\n");
        report.push_str("非対角 G[i][k] はコーパスを媒介とした buggy ファイル間の構造的類似度\n\n");
    }

    // ─────────────────────────────────────────────
    // コーパス内 G² (2-hop)
    // ─────────────────────────────────────────────

    if buggy_grams.len() == PAIR_NAMES.len() {
        let g_mat = gram_matrix(&buggy_grams, &corpus_grams);
        let nb = g_mat.len();
        let mut g2 = vec![vec![0.0f64; nb]; nb];
        for i in 0..nb {
            for k in 0..nb {
                g2[i][k] = (0..nb).map(|m| g_mat[i][m] * g_mat[m][k]).sum();
            }
        }

        report.push_str("## G² = G·G (2-hop 伝播, E9)\n\n");
        let head: Vec<&str> = PAIR_NAMES.iter().map(|n| n.split('-').last().unwrap_or(n)).collect();
        report.push_str(&format!("| | {} |\n", head.join(" | ")));
        report.push_str(&format!("|{}\n", "---|".repeat(nb + 1)));
        for (i, row) in g2.iter().enumerate() {
            let vals: Vec<String> = row.iter().map(|v| format!("{:.4}", v)).collect();
            report.push_str(&format!("| {} | {} |\n", head[i], vals.join(" | ")));
        }
        report.push_str("\n");
    }

    // ─────────────────────────────────────────────
    // 総括
    // ─────────────────────────────────────────────

    report.push_str("## 総括\n\n");
    report.push_str("| ペア | α_opt | gold被覆率 |\n");
    report.push_str("|---|---|---|\n");

    for (i, name) in PAIR_NAMES.iter().enumerate() {
        if i < all_coverages.len() {
            let cov_max = all_coverages[i].iter().cloned().fold(f64::NEG_INFINITY, f64::max);
            let alpha_opt_idx = all_coverages[i].iter()
                .enumerate()
                .max_by(|a, b| a.1.partial_cmp(b.1).unwrap())
                .map(|(idx, _)| idx)
                .unwrap_or(0);
            report.push_str(&format!(
                "| {} | {:.2} | {:.4} |\n",
                name, steps[alpha_opt_idx], cov_max,
            ));
        }
    }
    report.push_str("\n");

    // ─────────────────────────────────────────────
    // PNG 出力
    // ─────────────────────────────────────────────

    let png_path = format!("{}/inflation_curve.png", RESULTS);
    if !all_coverages.is_empty() && !all_reaches.is_empty() {
        match draw_curves(&png_path, &steps, &all_coverages, &all_reaches) {
            Ok(_)  => {
                report.push_str(&format!("グラフ: `{}`\n", png_path));
                report.push_str("実線=gold被覆率 / 点=corpus reach比 (全5ペア)\n");
            }
            Err(e) => eprintln!("PNG error: {}", e),
        }
    }

    // result.md 書き込み
    let md_path = format!("{}/result.md", RESULTS);
    let mut f = fs::File::create(&md_path).unwrap();
    f.write_all(report.as_bytes()).unwrap();
    println!("{}", report);
    println!("=== 保存: {} ===", md_path);
}
