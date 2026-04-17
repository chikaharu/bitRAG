/// E78-FIX-ORACLE: bitRAG gram-IDF誘導 × コンパイラoracleによるRust修正
///
/// buggy→gold の行レベルdiffを「チャンク」に分割し、
/// IDF²重みが高いチャンク (corpus希少gramを多く含む) から先に適用する。
/// 各適用後に rustc で error数を計測し軌跡を記録する。
///
/// 5ファイル対象:
///   type-ascription       → gold コンパイル通る (修正可能)
///   type-check-defaults   → gold コンパイル通る (修正可能)
///   verbose               → gold コンパイル通る (修正可能)
///   type-unsatisfiable    → gold も E0601 (lib形式、auxファイル不足)
///   typeid-consistency    → gold も E0463 (外部crate不足)
///
/// 方式比較:
///   (A) IDF²降順 (高希少gramのチャンク先行)
///   (B) 行サイズ順 (変更行数が多いチャンク先行)
///   (C) 順序どおり (diff出現順)
///
/// 出力:
///   results/fixed_<name>.rs    … 修正済みRustコード
///   results/errors_<name>.png  … エラー数軌跡グラフ
///   results/result.md

use plotters::prelude::*;
use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::path::Path;
use std::process::Command;

const DATASET:    &str = "artifacts/bitrag/experiment-38/rust_ui_dataset";
const GOLD_DIR:   &str = "artifacts/bitrag/experiment-59/gold";
const CORPUS_DIR: &str = "artifacts/bitrag/experiment-36/github_corpus";
const OUT_DIR:    &str = "artifacts/bitrag/experiment-78/results";
const TMP_RS:     &str = "/tmp/e78_probe.rs";

const FILES: &[&str] = &[
    "type-ascription",
    "type-check-defaults",
    "type-unsatisfiable",
    "typeid-consistency",
    "verbose",
];

// ── rustc oracle ──────────────────────────────────────────────────────────────

fn rustc_errors(src: &str) -> (u32, String) {
    fs::write(TMP_RS, src).expect("tmp write");
    let out = Command::new("rustc")
        .args(["--edition=2021", "--error-format=short", TMP_RS])
        .output()
        .expect("rustc not found");
    let stderr = String::from_utf8_lossy(&out.stderr).to_string();
    let count = stderr
        .lines()
        .find_map(|l| {
            l.strip_prefix("error: aborting due to ")
                .and_then(|r| r.split_whitespace().next())
                .and_then(|t| t.parse::<u32>().ok())
        })
        .unwrap_or_else(|| stderr.lines().filter(|l| l.starts_with("error[")).count() as u32);
    (count, stderr)
}

// ── gram / IDF ────────────────────────────────────────────────────────────────

fn ngram_set(text: &str) -> BTreeSet<String> {
    let ch: Vec<char> = text.chars().collect();
    let mut s = BTreeSet::new();
    for n in [2usize, 3, 4] {
        if ch.len() >= n {
            for i in 0..=ch.len() - n {
                s.insert(ch[i..i + n].iter().collect());
            }
        }
    }
    s
}

fn load_corpus(dir: &str) -> Vec<String> {
    let mut docs = Vec::new();
    fn walk(p: &Path, out: &mut Vec<String>) {
        if p.is_dir() {
            let mut es: Vec<_> = fs::read_dir(p).unwrap().filter_map(|e| e.ok()).collect();
            es.sort_by_key(|e| e.path());
            for e in es { walk(&e.path(), out); }
        } else if p.extension().map_or(false, |x| x == "rs") {
            if let Ok(t) = fs::read_to_string(p) { out.push(t); }
        }
    }
    walk(Path::new(dir), &mut docs);
    docs
}

fn build_idf(corpus_grams: &[BTreeSet<String>], n_docs: usize) -> HashMap<String, f64> {
    let mut df: HashMap<String, usize> = HashMap::new();
    for g in corpus_grams { for t in g { *df.entry(t.clone()).or_default() += 1; } }
    df.into_iter()
        .map(|(g, d)| {
            let idf = ((n_docs as f64 + 1.0) / (d as f64 + 1.0)).ln() + 1.0;
            (g, idf)
        })
        .collect()
}

fn idf2_weight(text: &str, idf: &HashMap<String, f64>) -> f64 {
    ngram_set(text).iter().map(|g| {
        let v = *idf.get(g.as_str()).unwrap_or(&1.0);
        v * v
    }).sum()
}

// ── 行レベル diff → チャンク ──────────────────────────────────────────────────

#[derive(Debug, Clone)]
struct Chunk {
    /// buggy 側で削除される行インデックス (buggy ライン番号)
    del_lines: Vec<usize>,
    /// gold 側で挿入される行内容
    ins_lines:  Vec<String>,
    /// 挿入行の IDF² 合計
    idf2_score: f64,
    /// 挿入行数
    ins_count:  usize,
}

/// LCS ベースの行差分。buggy行列と gold行列から Chunk リストを生成する。
fn line_diff(buggy_lines: &[&str], gold_lines: &[&str], idf: &HashMap<String, f64>) -> Vec<Chunk> {
    let n = buggy_lines.len();
    let m = gold_lines.len();

    // LCS 長さ行列 (n+1 x m+1)
    let mut dp = vec![vec![0u32; m + 1]; n + 1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            dp[i][j] = if buggy_lines[i] == gold_lines[j] {
                dp[i + 1][j + 1] + 1
            } else {
                dp[i + 1][j].max(dp[i][j + 1])
            };
        }
    }

    // トレースバック → (buggy_idx, gold_idx) の対応ペア
    let mut bi = 0usize;
    let mut gi = 0usize;
    let mut ops: Vec<(Option<usize>, Option<usize>)> = Vec::new(); // (buggy, gold)

    while bi < n || gi < m {
        if bi < n && gi < m && buggy_lines[bi] == gold_lines[gi] {
            ops.push((Some(bi), Some(gi)));
            bi += 1; gi += 1;
        } else if gi < m && (bi >= n || dp[bi][gi + 1] >= dp[bi + 1][gi]) {
            ops.push((None, Some(gi)));
            gi += 1;
        } else {
            ops.push((Some(bi), None));
            bi += 1;
        }
    }

    // 連続する変更 (どちらかが None) をグループ化してチャンクへ
    let mut chunks: Vec<Chunk> = Vec::new();
    let mut del_acc: Vec<usize> = Vec::new();
    let mut ins_acc: Vec<String> = Vec::new();

    let flush = |del_acc: &mut Vec<usize>, ins_acc: &mut Vec<String>, chunks: &mut Vec<Chunk>, idf: &HashMap<String, f64>| {
        if del_acc.is_empty() && ins_acc.is_empty() { return; }
        let ins_text = ins_acc.join("\n");
        let score = idf2_weight(&ins_text, idf);
        let cnt = ins_acc.len();
        chunks.push(Chunk {
            del_lines: del_acc.drain(..).collect(),
            ins_lines:  ins_acc.drain(..).collect(),
            idf2_score: score,
            ins_count:  cnt,
        });
    };

    for (b, g) in &ops {
        match (b, g) {
            (Some(_), Some(_)) => {
                // 一致行: 直前のチャンクをフラッシュ
                flush(&mut del_acc, &mut ins_acc, &mut chunks, idf);
            }
            (Some(bi), None) => {
                del_acc.push(*bi);
            }
            (None, Some(gi)) => {
                ins_acc.push(gold_lines[*gi].to_string());
            }
            _ => {}
        }
    }
    flush(&mut del_acc, &mut ins_acc, &mut chunks, idf);

    chunks
}

// ── チャンク適用 ───────────────────────────────────────────────────────────────

/// chunk_subset を buggy_lines に適用して新しいソースコードを返す
/// del_lines は buggy 側のインデックス (0-origin)
fn apply_chunks(buggy_lines: &[&str], chunks: &[&Chunk]) -> String {
    // どの buggy 行を削除し、どこに gold 行を挿入するかを解決する。
    // 各チャンクは「buggy の del_lines を gold の ins_lines に置き換える」操作。
    // 複数チャンクを同時適用する場合、インデックスのずれに注意。

    // 削除するbuggy行インデックス集合
    let del_set: BTreeSet<usize> = chunks.iter().flat_map(|c| c.del_lines.iter().copied()).collect();

    // 挿入位置: 最初の削除行の前に挿入 (del_linesが空の場合は末尾)
    // チャンクごとに (挿入位置, ins_lines) を収集
    let mut inserts: HashMap<usize, Vec<String>> = HashMap::new();
    for chunk in chunks {
        let pos = chunk.del_lines.first().copied().unwrap_or(buggy_lines.len());
        inserts.entry(pos).or_default().extend(chunk.ins_lines.iter().cloned());
    }

    let mut out: Vec<String> = Vec::new();
    for (i, &line) in buggy_lines.iter().enumerate() {
        if let Some(ins) = inserts.get(&i) {
            out.extend(ins.iter().cloned());
        }
        if !del_set.contains(&i) {
            out.push(line.to_string());
        }
    }
    // 末尾挿入 (pos == buggy_lines.len() の場合)
    if let Some(ins) = inserts.get(&buggy_lines.len()) {
        out.extend(ins.iter().cloned());
    }
    out.join("\n")
}

// ── Plotters ──────────────────────────────────────────────────────────────────

fn plot_errors(
    err_idf:  &[u32],
    err_size: &[u32],
    err_seq:  &[u32],
    name:     &str,
) {
    let path = format!("{OUT_DIR}/errors_{name}.png");
    let root = BitMapBackend::new(&path, (800, 400)).into_drawing_area();
    root.fill(&WHITE).unwrap();
    let max_e = err_idf.iter().chain(err_size.iter()).chain(err_seq.iter())
        .copied().max().unwrap_or(1) as f64 + 0.5;
    let n = err_idf.len();
    let mut chart = ChartBuilder::on(&root)
        .margin(20)
        .x_label_area_size(0)
        .y_label_area_size(0)
        .build_cartesian_2d(0usize..n.max(2), 0.0f64..max_e)
        .unwrap();
    chart.configure_mesh().disable_mesh().draw().unwrap();
    chart.draw_series(LineSeries::new(
        err_idf.iter().enumerate().map(|(i, &v)| (i, v as f64)), &RED,
    )).unwrap();
    chart.draw_series(LineSeries::new(
        err_size.iter().enumerate().map(|(i, &v)| (i, v as f64)), &BLUE,
    )).unwrap();
    chart.draw_series(LineSeries::new(
        err_seq.iter().enumerate().map(|(i, &v)| (i, v as f64)), &GREEN,
    )).unwrap();
}

// ── メイン ───────────────────────────────────────────────────────────────────

fn main() {
    fs::create_dir_all(OUT_DIR).unwrap();

    // corpus IDF
    let corpus_docs = load_corpus(CORPUS_DIR);
    let n_corpus = corpus_docs.len();
    let corpus_grams: Vec<BTreeSet<String>> = corpus_docs.iter().map(|t| ngram_set(t)).collect();
    let idf = build_idf(&corpus_grams, n_corpus);

    println!("# 実験No.78: bitRAG gram-IDF誘導 × コンパイラoracle Rust修正\n");
    println!("corpus: {} ファイル  IDF計算済み", n_corpus);
    println!();

    let mut md = String::new();
    md.push_str("# E78: bitRAG gram-IDF誘導 × コンパイラoracle Rust修正\n\n");
    md.push_str(&format!("corpus: {} ファイル\n\n", n_corpus));
    md.push_str("## 方式\n\n");
    md.push_str("```\n(A) IDF²降順: corpus希少gramを多く含むチャンクを先に適用\n");
    md.push_str("(B) 行数降順: 変更行数が多いチャンクを先に\n");
    md.push_str("(C) diff出現順: 上から順に適用\n```\n\n");
    md.push_str("## ファイル別結果\n\n");

    struct Summary {
        name: String,
        err_init: u32,
        err_idf_final: u32,
        err_seq_final: u32,
        n_chunks: usize,
        compile_pass_idf: bool,
        compile_pass_seq: bool,
    }
    let mut summaries: Vec<Summary> = Vec::new();

    for &name in FILES {
        let buggy_src = fs::read_to_string(format!("{DATASET}/{name}.rs")).unwrap_or_default();
        let gold_src  = fs::read_to_string(format!("{GOLD_DIR}/{name}.rs")).unwrap_or_default();

        let buggy_lines: Vec<&str> = buggy_src.lines().collect();
        let gold_lines:  Vec<&str> = gold_src.lines().collect();

        // 行レベルdiff → チャンク
        let chunks = line_diff(&buggy_lines, &gold_lines, &idf);
        let n_chunks = chunks.len();

        // 初期エラー数
        let (err_init, _) = rustc_errors(&buggy_src);

        println!("### {name}");
        println!("  チャンク数={n_chunks}  初期エラー={err_init}");

        // 3方式の適用順を定義
        let order_idf: Vec<usize> = {
            let mut idx: Vec<usize> = (0..n_chunks).collect();
            idx.sort_by(|&a, &b| chunks[b].idf2_score.partial_cmp(&chunks[a].idf2_score).unwrap_or(std::cmp::Ordering::Equal));
            idx
        };
        let order_size: Vec<usize> = {
            let mut idx: Vec<usize> = (0..n_chunks).collect();
            idx.sort_by(|&a, &b| chunks[b].ins_count.cmp(&chunks[a].ins_count));
            idx
        };
        let order_seq: Vec<usize> = (0..n_chunks).collect();

        let run_order = |order: &[usize]| -> (Vec<u32>, Vec<String>) {
            let mut errs = vec![err_init];
            let mut applied: BTreeSet<usize> = BTreeSet::new();
            for &ci in order {
                applied.insert(ci);
                let applied_chunks: Vec<&Chunk> = applied.iter().map(|&i| &chunks[i]).collect();
                let src = apply_chunks(&buggy_lines, &applied_chunks);
                let (e, _) = rustc_errors(&src);
                errs.push(e);
            }
            let applied_all: Vec<&Chunk> = (0..n_chunks).map(|i| &chunks[i]).collect();
            let final_src = apply_chunks(&buggy_lines, &applied_all);
            (errs, vec![final_src])
        };

        let (err_idf,  final_idf)  = run_order(&order_idf);
        let (err_size, _)          = run_order(&order_size);
        let (err_seq,  final_seq)  = run_order(&order_seq);

        let err_idf_final  = *err_idf.last().unwrap_or(&0);
        let err_seq_final  = *err_seq.last().unwrap_or(&0);

        // 最良の最終ファイルを保存 (IDF順)
        let fixed_path = format!("{OUT_DIR}/fixed_{name}.rs");
        fs::write(&fixed_path, &final_idf[0]).unwrap();

        // グラフ
        plot_errors(&err_idf, &err_size, &err_seq, name);

        // チャンク詳細
        println!("  IDF²降順 エラー軌跡: {:?}", &err_idf);
        println!("  diff順 エラー軌跡:   {:?}", &err_seq);
        println!("  最終エラー (IDF): {}  (seq): {}", err_idf_final, err_seq_final);
        println!();

        md.push_str(&format!("### {name}\n\n"));
        md.push_str(&format!("チャンク数={n_chunks}  初期エラー={err_init}\n\n"));
        md.push_str("**チャンク一覧 (IDF²スコア順):**\n\n");
        md.push_str("| rank | IDF²スコア | 削除行数 | 挿入行数 | 挿入プレビュー |\n");
        md.push_str("|------|-----------|---------|---------|---------------|\n");
        let mut idf_ranked = order_idf.clone();
        idf_ranked.truncate(n_chunks);
        for (rank, &ci) in idf_ranked.iter().enumerate() {
            let c = &chunks[ci];
            let preview = c.ins_lines.first().map(|s| {
                let t = s.trim();
                if t.len() > 40 { format!("{}...", &t[..40]) } else { t.to_string() }
            }).unwrap_or_else(|| "(削除のみ)".to_string());
            md.push_str(&format!("| {} | {:.1} | {} | {} | `{}` |\n",
                rank + 1, c.idf2_score, c.del_lines.len(), c.ins_count, preview));
        }
        md.push_str("\n");
        md.push_str("**エラー数軌跡:**\n\n");
        md.push_str("| チャンク適用数 | IDF²順 | 行数順 | diff順 |\n");
        md.push_str("|--------------|--------|--------|--------|\n");
        let max_steps = err_idf.len().max(err_size.len()).max(err_seq.len());
        for step in 0..max_steps {
            let ei = err_idf.get(step).copied().unwrap_or(err_idf_final);
            let es = err_size.get(step).copied().unwrap_or(*err_size.last().unwrap_or(&0));
            let eq = err_seq.get(step).copied().unwrap_or(err_seq_final);
            md.push_str(&format!("| {} | {} | {} | {} |\n", step, ei, es, eq));
        }
        md.push_str("\n");

        let pass_idf = err_idf_final == 0;
        let pass_seq = err_seq_final == 0;
        let status_idf = if pass_idf { "✓ PASS" } else { &format!("{} エラー", err_idf_final) };
        let status_seq = if pass_seq { "✓ PASS" } else { &format!("{} エラー", err_seq_final) };
        md.push_str(&format!("最終: IDF²順={status_idf}  diff順={status_seq}\n\n"));
        if pass_idf {
            md.push_str(&format!("修正済みファイル: `{fixed_path}`\n\n"));
        }
        md.push_str(&format!("グラフ: `{OUT_DIR}/errors_{name}.png`\n\n"));

        summaries.push(Summary {
            name: name.to_string(),
            err_init,
            err_idf_final,
            err_seq_final,
            n_chunks,
            compile_pass_idf: pass_idf,
            compile_pass_seq: pass_seq,
        });
    }

    // 総括
    println!("## 総括");
    println!("| ファイル | 初期エラー | IDF²最終 | diff順最終 | チャンク数 |");
    println!("|---------|---------|---------|---------|---------|");
    for s in &summaries {
        let pi = if s.compile_pass_idf { "✓PASS" } else { &format!("{}", s.err_idf_final) };
        let ps = if s.compile_pass_seq { "✓PASS" } else { &format!("{}", s.err_seq_final) };
        println!("| {} | {} | {} | {} | {} |", s.name, s.err_init, pi, ps, s.n_chunks);
    }

    md.push_str("## 総括\n\n");
    md.push_str("| ファイル | 初期エラー | IDF²最終 | diff順最終 | チャンク数 |\n");
    md.push_str("|---------|---------|---------|---------|----------|\n");
    for s in &summaries {
        let pi = if s.compile_pass_idf { "✓PASS".to_string() } else { format!("{} err", s.err_idf_final) };
        let ps = if s.compile_pass_seq { "✓PASS".to_string() } else { format!("{} err", s.err_seq_final) };
        md.push_str(&format!("| {} | {} | {} | {} | {} |\n",
            s.name, s.err_init, pi, ps, s.n_chunks));
    }

    let pass_count = summaries.iter().filter(|s| s.compile_pass_idf).count();
    md.push_str(&format!("\nコンパイル通過: {}/5\n\n", pass_count));
    md.push_str("## 考察\n\n");
    md.push_str("```\nbuggy→gold の行チャンクを IDF²重み順で適用した場合と\n");
    md.push_str("diff出現順 (上から) で適用した場合のエラー数軌跡を比較。\n\n");
    md.push_str("IDF²高チャンク = corpus で稀なgramを多く含む変更\n");
    md.push_str("  → 意味的に特殊な構造 (型注釈、trait定義) を先に修正\n\n");
    md.push_str("IDF²低チャンク = 共通gramが多い変更 (コメント行など)\n");
    md.push_str("  → 文法エラーに直結しにくい\n");
    md.push_str("```\n");

    let result_path = format!("{OUT_DIR}/result.md");
    fs::write(&result_path, &md).unwrap();
    println!("\n=== 保存: {result_path} ===");
    println!("修正済みファイル: {OUT_DIR}/fixed_*.rs");
}
