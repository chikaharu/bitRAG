// 実験No.74: 保存則化虚構挿入 — 挿入と削除を同時
//
// 保存則: |Gv(k)| = |Gi| = const (buggy gram 数を保持)
// 各ステップ k で:
//   del: Gi_only から IDF 降順で 1 gram 削除 (MBS: 最も buggy 固有な gram を優先)
//   ins: Gj_only から IDF 降順で 1 gram 挿入 (LBS: 最も gold 固有な gram を優先)
//
// E73 との違い:
//   E73: |Gv| が α と共に増大 (補間で gram が追加されるだけ)
//   E74: |Gv| = const, buggy gram が gold gram に「変換」される
//
// 測定:
//   - gold 被覆率: |Gv ∩ Gj| / |Gj|  (E11/E12)
//   - 仮想トークン対: buggy固有×gold固有 の共起なし対 (E13)
//   - corpus reach: corpus ファイルが Gv にスコアを持つか (E12)
//   - 臨界スワップ k*: gold 被覆率が最大に達する最小 k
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
const RESULTS:    &str = "artifacts/bitrag/experiment-74/results";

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
// gold 被覆率
// ─────────────────────────────────────────────────────────────────

fn gold_coverage(gv: &BTreeSet<String>, gj: &BTreeSet<String>) -> f64 {
    if gj.is_empty() { return 0.0; }
    gv.intersection(gj).count() as f64 / gj.len() as f64
}

// ─────────────────────────────────────────────────────────────────
// IDF 重み付きスコア (corpus reach 用)
// ─────────────────────────────────────────────────────────────────

fn score_doc(gv: &BTreeSet<String>, di: &BTreeSet<String>, idf: &HashMap<String, f64>) -> f64 {
    gv.intersection(di)
        .map(|g| idf.get(g).copied().unwrap_or(0.0))
        .sum()
}

// ─────────────────────────────────────────────────────────────────
// 仮想トークン対カウント (E13)
// ─────────────────────────────────────────────────────────────────

fn count_virtual_pairs(
    gv: &BTreeSet<String>,
    gi_only: &[String],          // buggy 固有 gram (IDF 降順)
    gj_only_set: &BTreeSet<String>,
    inv: &HashMap<&str, HashSet<usize>>,
) -> usize {
    let gv_w: Vec<&str> = gi_only.iter()
        .filter(|g| gv.contains(*g))
        .map(|g| g.as_str())
        .collect();
    let gv_e: Vec<&str> = gj_only_set.iter()
        .filter(|g| gv.contains(*g))
        .map(|g| g.as_str())
        .collect();

    let mut count = 0usize;
    for &gw in &gv_w {
        let dw = inv.get(gw);
        for &ge in &gv_e {
            let de = inv.get(ge);
            let virtual_pair = match (dw, de) {
                (Some(a), Some(b)) => a.is_disjoint(b),
                _ => true,
            };
            if virtual_pair { count += 1; }
        }
    }
    count
}

// ─────────────────────────────────────────────────────────────────
// 保存則スワップ列の生成
//
// del_seq: Gi_only を IDF 降順ソート → 順番に削除
// ins_seq: Gj_only を IDF 降順ソート → 順番に挿入
// steps = min(|Gi_only|, |Gj_only|)
// ─────────────────────────────────────────────────────────────────

fn sorted_by_idf_desc(grams: &BTreeSet<String>, idf: &HashMap<String, f64>) -> Vec<String> {
    let mut v: Vec<(&String, f64)> = grams.iter()
        .map(|g| (g, idf.get(g).copied().unwrap_or(0.0)))
        .collect();
    v.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap());
    v.into_iter().map(|(g, _)| g.clone()).collect()
}

// ─────────────────────────────────────────────────────────────────
// corpus ファイルロード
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
// PNG: gold 被覆率曲線 (全5ペア, x=正規化スワップ比率 0-1)
// ─────────────────────────────────────────────────────────────────

fn draw_coverage(
    path: &str,
    curves: &[(String, Vec<(f64, f64)>)], // (label, [(x,y)])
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
    for (i, (_, data)) in curves.iter().enumerate() {
        let color = palette[i % palette.len()];
        chart.draw_series(LineSeries::new(data.clone(), color.stroke_width(2)))?;
    }

    root.present()?;
    Ok(())
}

// ─────────────────────────────────────────────────────────────────
// main
// ─────────────────────────────────────────────────────────────────

fn main() {
    fs::create_dir_all(RESULTS).unwrap();

    let corpus = load_corpus(CORPUS_DIR);
    let corpus_grams: Vec<BTreeSet<String>> = corpus.iter().map(|(_, g)| g.clone()).collect();
    let idf = build_idf(&corpus_grams);
    let inv = build_inv(&corpus_grams);

    let mut report = String::new();
    report.push_str("# 実験No.74: 保存則化虚構挿入\n\n");
    report.push_str("**保存則**: |Gv(k)| = |Gi| = const\n");
    report.push_str("各ステップ k: Gi_only から IDF 降順で 1 gram 削除 → Gj_only から IDF 降順で 1 gram 挿入\n\n");
    report.push_str(&format!("corpus: {} ファイル / IDF 語彙: {} 種\n\n---\n\n", corpus.len(), idf.len()));

    let mut all_curves: Vec<(String, Vec<(f64, f64)>)> = Vec::new();

    for name in PAIR_NAMES {
        let buggy_path = format!("{}/{}.rs", BUGGY_DIR, name);
        let gold_path  = format!("{}/{}.rs", GOLD_DIR, name);

        let gi = match load_file(&buggy_path) {
            Some(g) => g, None => { eprintln!("missing: {}", buggy_path); continue; }
        };
        let gj = match load_file(&gold_path) {
            Some(g) => g, None => { eprintln!("missing: {}", gold_path); continue; }
        };

        // 固有 gram
        let gi_only: BTreeSet<String> = gi.difference(&gj).cloned().collect();
        let gj_only: BTreeSet<String> = gj.difference(&gi).cloned().collect();

        // IDF 降順ソート済みスワップ列
        let del_seq = sorted_by_idf_desc(&gi_only, &idf); // 削除列
        let ins_seq = sorted_by_idf_desc(&gj_only, &idf); // 挿入列

        let max_swaps = del_seq.len().min(ins_seq.len());

        report.push_str(&format!("## ペア: {}\n", name));
        report.push_str(&format!(
            "- |Gi|={} |Gj|={} |∩|={} |Gi_only|={} |Gj_only|={}\n",
            gi.len(), gj.len(),
            gi.intersection(&gj).count(),
            gi_only.len(), gj_only.len(),
        ));
        report.push_str(&format!("- 最大スワップ数: {}\n", max_swaps));
        report.push_str(&format!(
            "- 保存則: |Gv| = {} (= |Gi|) を全ステップで維持\n\n",
            gi.len(),
        ));

        // 初期状態 (k=0, Gv = Gi)
        let mut gv: BTreeSet<String> = gi.clone();

        // 各ステップの記録
        let mut cov_curve: Vec<f64>   = Vec::new();
        let mut vtok_curve: Vec<usize> = Vec::new();
        let mut reach_curve: Vec<f64>  = Vec::new();
        let mut gv_size_check: Vec<usize> = Vec::new();

        // corpus reach 追跡 (E12)
        let mut insertion_alpha: Vec<Option<usize>> = vec![None; corpus.len()];
        let reach0 = corpus_grams.iter().filter(|cg| score_doc(&gv, cg, &idf) > 0.0).count();
        for (i, cg) in corpus_grams.iter().enumerate() {
            if score_doc(&gv, cg, &idf) > 0.0 { insertion_alpha[i] = Some(0); }
        }
        reach_curve.push(reach0 as f64 / corpus.len() as f64);

        cov_curve.push(gold_coverage(&gv, &gj));
        vtok_curve.push(count_virtual_pairs(&gv, &del_seq, &gj_only, &inv));
        gv_size_check.push(gv.len());

        let mut k_star = None; // gold被覆率が最大に達した最小 k

        for k in 0..max_swaps {
            // 保存則スワップ
            gv.remove(&del_seq[k]);
            gv.insert(ins_seq[k].clone());

            // |Gv| の不変性チェック
            gv_size_check.push(gv.len());

            // gold 被覆率
            let cov = gold_coverage(&gv, &gj);
            cov_curve.push(cov);
            if cov >= 1.0 && k_star.is_none() { k_star = Some(k + 1); }

            // 仮想トークン対
            vtok_curve.push(count_virtual_pairs(&gv, &del_seq, &gj_only, &inv));

            // corpus reach
            let mut reach = insertion_alpha.iter().filter(|x| x.is_some()).count();
            for (i, cg) in corpus_grams.iter().enumerate() {
                if insertion_alpha[i].is_none() && score_doc(&gv, cg, &idf) > 0.0 {
                    insertion_alpha[i] = Some(k + 1);
                    reach += 1;
                }
            }
            reach_curve.push(reach as f64 / corpus.len() as f64);
        }

        let max_cov = cov_curve.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
        let max_steps = max_swaps.max(1);

        // 報告
        report.push_str("### スワップ経路サマリ\n");
        report.push_str("| k | k/max | |Gv| | gold被覆率 | corpus reach | 仮想トークン対 |\n");
        report.push_str("|---|---|---|---|---|---|\n");

        let print_steps: Vec<usize> = {
            let mut s = vec![0];
            let stride = (max_swaps / 10).max(1);
            let mut i = stride;
            while i <= max_swaps { s.push(i); i += stride; }
            if s.last().copied() != Some(max_swaps) && max_swaps > 0 { s.push(max_swaps); }
            s.dedup();
            s
        };

        for &k in &print_steps {
            if k < cov_curve.len() {
                let inv_gv_size = gv_size_check[k];
                report.push_str(&format!(
                    "| {} | {:.2} | {} | {:.4} | {:.3} | {} |\n",
                    k,
                    k as f64 / max_steps as f64,
                    inv_gv_size,
                    cov_curve[k],
                    reach_curve[k],
                    vtok_curve[k],
                ));
            }
        }
        report.push_str("\n");

        // 保存則検証
        let all_preserved = gv_size_check.iter().all(|&s| s == gi.len());
        report.push_str(&format!(
            "**保存則検証**: |Gv| = {} を全ステップ維持 → {}\n\n",
            gi.len(),
            if all_preserved { "✓ 成立" } else { "✗ 破綻" }
        ));

        report.push_str(&format!(
            "**gold 被覆率 最大値**: {:.4}  |  **臨界スワップ k***: {}\n\n",
            max_cov,
            match k_star {
                Some(k) => format!("{} / {} ({:.1}% 完了時点)", k, max_swaps,
                    k as f64 / max_steps as f64 * 100.0),
                None => format!("未達 (最大 {:.4})", max_cov),
            }
        ));

        // 削除列・挿入列 先頭5件
        report.push_str("**削除列 (del_seq, IDF降順) 先頭5件**:\n");
        for (i, g) in del_seq.iter().take(5).enumerate() {
            report.push_str(&format!(
                "  {}. `{}` (IDF={:.3})\n",
                i + 1, g, idf.get(g.as_str()).copied().unwrap_or(0.0)
            ));
        }
        report.push_str("\n**挿入列 (ins_seq, IDF降順) 先頭5件**:\n");
        for (i, g) in ins_seq.iter().take(5).enumerate() {
            report.push_str(&format!(
                "  {}. `{}` (IDF={:.3})\n",
                i + 1, g, idf.get(g.as_str()).copied().unwrap_or(0.0)
            ));
        }
        report.push_str("\n");

        // 未到達 corpus ファイル
        let unreachable = insertion_alpha.iter().filter(|x| x.is_none()).count();
        if unreachable > 0 {
            report.push_str(&format!(
                "**corpus 未到達 (全スワップ後)**: {} ファイル\n\n",
                unreachable
            ));
        }

        // グラフ用データ (x=正規化スワップ比率)
        let curve_data: Vec<(f64, f64)> = cov_curve.iter().enumerate()
            .map(|(k, &c)| (k as f64 / max_steps as f64, c))
            .collect();
        all_curves.push((name.to_string(), curve_data));
    }

    // ─────────────────────────────────────────────
    // 総括
    // ─────────────────────────────────────────────

    report.push_str("## 総括\n\n");
    report.push_str("| ペア | |Gi_only| | |Gj_only| | 最大スワップ | gold被覆率max | k* |\n");
    report.push_str("|---|---|---|---|---|---|\n");

    for name in PAIR_NAMES {
        let buggy_path = format!("{}/{}.rs", BUGGY_DIR, name);
        let gold_path  = format!("{}/{}.rs", GOLD_DIR, name);
        if let (Some(gi), Some(gj)) = (load_file(&buggy_path), load_file(&gold_path)) {
            let gi_only: BTreeSet<String> = gi.difference(&gj).cloned().collect();
            let gj_only: BTreeSet<String> = gj.difference(&gi).cloned().collect();
            let del_seq = sorted_by_idf_desc(&gi_only, &idf);
            let ins_seq = sorted_by_idf_desc(&gj_only, &idf);
            let max_sw = del_seq.len().min(ins_seq.len());

            // 再スワップして k* を求める
            let mut gv2 = gi.clone();
            let mut k_star2 = None;
            for k in 0..max_sw {
                gv2.remove(&del_seq[k]);
                gv2.insert(ins_seq[k].clone());
                if gold_coverage(&gv2, &gj) >= 1.0 && k_star2.is_none() {
                    k_star2 = Some(k + 1);
                }
            }
            let cov_final = gold_coverage(&gv2, &gj);

            report.push_str(&format!(
                "| {} | {} | {} | {} | {:.4} | {} |\n",
                name, gi_only.len(), gj_only.len(), max_sw, cov_final,
                match k_star2 {
                    Some(k) => format!("{}", k),
                    None => "未達".to_string(),
                }
            ));
        }
    }
    report.push_str("\n");

    // ─────────────────────────────────────────────
    // PNG
    // ─────────────────────────────────────────────

    let png_path = format!("{}/conserv_coverage.png", RESULTS);
    match draw_coverage(&png_path, &all_curves) {
        Ok(_)  => { report.push_str(&format!("グラフ: `{}`\n", png_path)); }
        Err(e) => eprintln!("PNG error: {}", e),
    }

    let md_path = format!("{}/result.md", RESULTS);
    let mut f = fs::File::create(&md_path).unwrap();
    f.write_all(report.as_bytes()).unwrap();
    println!("{}", report);
    println!("=== 保存: {} ===", md_path);
}
