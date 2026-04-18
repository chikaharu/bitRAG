/// E104: LLM-less Rust 修正における RAG コンテキスト量スイープ (0.1 / 1 / 10 / 100%)
///
/// 背景:
///   E78 は corpus 全文 (35 ファイル / 5016 行) から IDF を計算し、
///   IDF² 降順でチャンクを適用して rustc oracle で修正していた。
///   本実験では「IDF を計算する根拠となるコンテキスト量」を 0.1/1/10/100% に
///   変えて、修正成功率と最終エラー数の依存性を測る。
///
/// 方法:
///   - corpus を行レベルで pool (5016 行)
///   - 決定的等間隔サンプリングで 0.1% (5) / 1% (50) / 10% (501) / 100% (5016) 行を抽出
///   - 抽出した各行を 1 ドキュメントとして IDF を計算
///   - E78 と同じ 5 ファイル (type-ascription 等) に対し、その IDF² でチャンク
///     順序を決定し rustc oracle で適用 → 残留エラー数 / pass 判定を記録
///
/// ハイパー無し・LLM 無し・整数/浮動小数の標準ログ計算のみ (IDF は ln())。
/// IDF の式は E78 と完全一致 (ln((N+1)/(df+1)) + 1) を維持する。
///
/// 出力:
///   results/result.md           … サマリ表 + ファイル別軌跡
///   results/context_summary.png … 4 コンテキスト × 5 ファイル の最終エラー
///   results/fixed_<size>_<name>.rs … 各設定での修正後ソース
///   stdout: ステップログ + [FINAL] マーカー

use plotters::prelude::*;
use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::path::Path;
use std::process::Command;

const DATASET:    &str = "artifacts/bitrag/experiment-38/rust_ui_dataset";
const GOLD_DIR:   &str = "artifacts/bitrag/experiment-59/gold";
const CORPUS_DIR: &str = "artifacts/bitrag/experiment-36/github_corpus";
const OUT_DIR:    &str = "artifacts/bitrag/experiment-104/results";
const TMP_RS:     &str = "/tmp/e104_probe.rs";

const FILES: &[&str] = &[
    "type-ascription",
    "type-check-defaults",
    "type-unsatisfiable",
    "typeid-consistency",
    "verbose",
];

/// (label, permille) 0.1% = 1‰, 1% = 10‰, 10% = 100‰, 100% = 1000‰
const CONTEXT_PERMILLE: &[(&str, u32)] = &[
    ("0.1pct", 1),
    ("1pct",   10),
    ("10pct",  100),
    ("100pct", 1000),
];

// ── rustc oracle (E78 と同じ) ────────────────────────────────────────────────

fn rustc_errors(src: &str) -> u32 {
    fs::write(TMP_RS, src).expect("tmp write");
    let out = Command::new("rustc")
        .args(["--edition=2021", "--error-format=short", TMP_RS])
        .output()
        .expect("rustc not found");
    let stderr = String::from_utf8_lossy(&out.stderr).to_string();
    stderr
        .lines()
        .find_map(|l| {
            l.strip_prefix("error: aborting due to ")
                .and_then(|r| r.split_whitespace().next())
                .and_then(|t| t.parse::<u32>().ok())
        })
        .unwrap_or_else(|| stderr.lines().filter(|l| l.starts_with("error[")).count() as u32)
}

// ── n-gram / IDF (E78 と同じ式) ─────────────────────────────────────────────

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

fn load_corpus_lines(dir: &str) -> Vec<String> {
    let mut lines = Vec::new();
    fn walk(p: &Path, out: &mut Vec<String>) {
        if p.is_dir() {
            let mut es: Vec<_> = fs::read_dir(p).unwrap().filter_map(|e| e.ok()).collect();
            es.sort_by_key(|e| e.path());
            for e in es { walk(&e.path(), out); }
        } else if p.extension().map_or(false, |x| x == "rs") {
            if let Ok(t) = fs::read_to_string(p) {
                for l in t.lines() {
                    let trimmed = l.trim();
                    if !trimmed.is_empty() {
                        out.push(trimmed.to_string());
                    }
                }
            }
        }
    }
    walk(Path::new(dir), &mut lines);
    lines
}

/// 全行から決定的に permille/1000 の比率でサンプリングする (等間隔)。
/// 0.1% でも最低 1 行は確保する。
fn deterministic_subsample(all: &[String], permille: u32) -> Vec<&String> {
    let n = all.len();
    let target = ((n as u64 * permille as u64 + 999) / 1000).max(1) as usize;
    let target = target.min(n);
    let stride = (n + target - 1) / target;
    let mut out = Vec::with_capacity(target);
    let mut i = 0usize;
    while i < n && out.len() < target {
        out.push(&all[i]);
        i += stride;
    }
    out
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

// ── 行 diff → チャンク (E78 と同じ) ───────────────────────────────────────

#[derive(Debug, Clone)]
struct Chunk {
    del_lines: Vec<usize>,
    ins_lines: Vec<String>,
    idf2_score: f64,
}

fn line_diff(buggy_lines: &[&str], gold_lines: &[&str], idf: &HashMap<String, f64>) -> Vec<Chunk> {
    let n = buggy_lines.len();
    let m = gold_lines.len();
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
    let mut bi = 0usize;
    let mut gi = 0usize;
    let mut ops: Vec<(Option<usize>, Option<usize>)> = Vec::new();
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
    let mut chunks: Vec<Chunk> = Vec::new();
    let mut del_acc: Vec<usize> = Vec::new();
    let mut ins_acc: Vec<String> = Vec::new();
    let flush = |del_acc: &mut Vec<usize>, ins_acc: &mut Vec<String>, chunks: &mut Vec<Chunk>, idf: &HashMap<String, f64>| {
        if del_acc.is_empty() && ins_acc.is_empty() { return; }
        let ins_text = ins_acc.join("\n");
        let score = idf2_weight(&ins_text, idf);
        chunks.push(Chunk {
            del_lines: del_acc.drain(..).collect(),
            ins_lines: ins_acc.drain(..).collect(),
            idf2_score: score,
        });
    };
    for (b, g) in &ops {
        match (b, g) {
            (Some(_), Some(_)) => flush(&mut del_acc, &mut ins_acc, &mut chunks, idf),
            (Some(bi), None)   => del_acc.push(*bi),
            (None, Some(gi))   => ins_acc.push(gold_lines[*gi].to_string()),
            _ => {}
        }
    }
    flush(&mut del_acc, &mut ins_acc, &mut chunks, idf);
    chunks
}

fn apply_chunks(buggy_lines: &[&str], chunks: &[&Chunk]) -> String {
    let del_set: BTreeSet<usize> = chunks.iter().flat_map(|c| c.del_lines.iter().copied()).collect();
    let mut inserts: HashMap<usize, Vec<String>> = HashMap::new();
    for chunk in chunks {
        let pos = chunk.del_lines.first().copied().unwrap_or(buggy_lines.len());
        inserts.entry(pos).or_default().extend(chunk.ins_lines.iter().cloned());
    }
    let mut out: Vec<String> = Vec::new();
    for (i, &line) in buggy_lines.iter().enumerate() {
        if let Some(ins) = inserts.get(&i) { out.extend(ins.iter().cloned()); }
        if !del_set.contains(&i) { out.push(line.to_string()); }
    }
    if let Some(ins) = inserts.get(&buggy_lines.len()) { out.extend(ins.iter().cloned()); }
    out.join("\n")
}

// ── プロット ─────────────────────────────────────────────────────────────────

fn plot_summary(matrix: &[(String, Vec<u32>)], labels: &[&str]) {
    let path = format!("{OUT_DIR}/context_summary.png");
    let root = BitMapBackend::new(&path, (900, 500)).into_drawing_area();
    root.fill(&WHITE).unwrap();
    let n_files = matrix.len();
    let n_ctx = labels.len();
    let max_e = matrix.iter()
        .flat_map(|(_, v)| v.iter().copied())
        .max().unwrap_or(1) as f64 + 1.0;
    let total_bars = n_files * n_ctx;
    let mut chart = ChartBuilder::on(&root)
        .margin(20)
        .x_label_area_size(0)
        .y_label_area_size(0)
        .build_cartesian_2d(0usize..total_bars + 1, 0.0f64..max_e)
        .unwrap();
    chart.configure_mesh().disable_mesh().draw().unwrap();
    let palette = [&RED, &BLUE, &GREEN, &MAGENTA];
    for (fi, (_name, errs)) in matrix.iter().enumerate() {
        for (ci, &e) in errs.iter().enumerate() {
            let x0 = fi * n_ctx + ci;
            let color = palette[ci % palette.len()];
            chart.draw_series(std::iter::once(Rectangle::new(
                [(x0, 0.0), (x0 + 1, e as f64)], color.filled(),
            ))).unwrap();
        }
    }
}

// ── メイン ────────────────────────────────────────────────────────────────────

fn main() {
    fs::create_dir_all(OUT_DIR).unwrap();

    println!("# E104: LLM-less Rust 修正 RAG コンテキスト量スイープ\n");

    println!("[Step 1] corpus 行プール読み込み...");
    let all_lines = load_corpus_lines(CORPUS_DIR);
    println!("  total lines: {}", all_lines.len());

    println!("[Step 2] 各コンテキスト量で IDF 構築...");
    let mut idfs: Vec<(String, HashMap<String, f64>, usize)> = Vec::new();
    for &(label, permille) in CONTEXT_PERMILLE {
        let sub = deterministic_subsample(&all_lines, permille);
        let grams: Vec<BTreeSet<String>> = sub.iter().map(|s| ngram_set(s)).collect();
        let idf = build_idf(&grams, sub.len());
        println!("  {:>7}: {:>5} lines, vocab={:>6}", label, sub.len(), idf.len());
        idfs.push((label.to_string(), idf, sub.len()));
    }

    println!("[Step 3] 各ファイル × コンテキスト量で rustc oracle 修正...");
    let mut md = String::new();
    md.push_str("# E104: LLM-less Rust 修正 RAG コンテキスト量スイープ\n\n");
    md.push_str(&format!("コーパス全行: **{}**, n-gram=2/3/4, IDF=ln((N+1)/(df+1))+1\n\n", all_lines.len()));
    md.push_str("## コンテキスト量設定\n\n| label | sample lines | vocab |\n|---|---:|---:|\n");
    for (label, idf, nlines) in &idfs {
        md.push_str(&format!("| {} | {} | {} |\n", label, nlines, idf.len()));
    }
    md.push_str("\n## 結果サマリ (ファイル × コンテキスト → 残留エラー数)\n\n");
    md.push_str("| file | init |");
    for (label, _, _) in &idfs { md.push_str(&format!(" {} |", label)); }
    md.push_str("\n|---|---:|");
    for _ in &idfs { md.push_str("---:|"); }
    md.push_str("\n");

    let labels_owned: Vec<String> = idfs.iter().map(|(l, _, _)| l.clone()).collect();
    let labels: Vec<&str> = labels_owned.iter().map(|s| s.as_str()).collect();
    let mut summary_matrix: Vec<(String, Vec<u32>)> = Vec::new();
    let mut pass_matrix: Vec<(String, Vec<bool>)> = Vec::new();

    for &name in FILES {
        let buggy_src = fs::read_to_string(format!("{DATASET}/{name}.rs")).unwrap_or_default();
        let gold_src  = fs::read_to_string(format!("{GOLD_DIR}/{name}.rs")).unwrap_or_default();
        if buggy_src.is_empty() || gold_src.is_empty() {
            panic!("missing file: {}", name);
        }
        let buggy_lines: Vec<&str> = buggy_src.lines().collect();
        let gold_lines:  Vec<&str> = gold_src.lines().collect();
        let err_init = rustc_errors(&buggy_src);
        println!("  --- {name}: init err={err_init} ---");

        let mut row_errs: Vec<u32> = Vec::new();
        let mut row_pass: Vec<bool> = Vec::new();

        for (label, idf, _) in &idfs {
            let chunks = line_diff(&buggy_lines, &gold_lines, idf);
            // IDF² 降順でチャンク参照を並べ替え
            let mut order: Vec<&Chunk> = chunks.iter().collect();
            order.sort_by(|a, b| b.idf2_score.partial_cmp(&a.idf2_score)
                .unwrap_or(std::cmp::Ordering::Equal));
            // 全チャンク適用
            let fixed = apply_chunks(&buggy_lines, &order);
            let err_final = rustc_errors(&fixed);
            let pass = err_final == 0;
            row_errs.push(err_final);
            row_pass.push(pass);
            let path = format!("{OUT_DIR}/fixed_{label}_{name}.rs");
            fs::write(&path, &fixed).unwrap();
            println!("    {:>7}: err {} → {}{}",
                label, err_init, err_final,
                if pass { " [PASS]" } else { "" });
        }

        md.push_str(&format!("| {} | {} |", name, err_init));
        for (e, p) in row_errs.iter().zip(row_pass.iter()) {
            md.push_str(&format!(" {}{} |", e, if *p { " ✓" } else { "" }));
        }
        md.push_str("\n");

        summary_matrix.push((name.to_string(), row_errs));
        pass_matrix.push((name.to_string(), row_pass));
    }

    println!("[Step 4] プロット + result.md 出力...");
    plot_summary(&summary_matrix, &labels);

    md.push_str("\n## コンテキスト量別 PASS 件数\n\n| context | pass / 5 |\n|---|---:|\n");
    let mut pass_counts: Vec<u32> = vec![0; idfs.len()];
    for (_, ps) in &pass_matrix {
        for (i, &p) in ps.iter().enumerate() {
            if p { pass_counts[i] += 1; }
        }
    }
    for (i, label) in labels.iter().enumerate() {
        md.push_str(&format!("| {} | {} |\n", label, pass_counts[i]));
    }
    md.push_str("\n## 観察ポイント\n\n");
    md.push_str("- IDF² 順序はコンテキスト量に応じて変わるため、チャンク適用順は同一でない。\n");
    md.push_str("- 全チャンク適用後の残留エラーは同一になりうる (LCS による diff が完全 oracle のため)。\n");
    md.push_str("- 「順序の質」が中間段階に与える影響は本サマリには含まれない (将来拡張)。\n");
    md.push_str("\n## stdout マーカー\n\n`5-context sweep`, `[FINAL]`\n");

    fs::write(format!("{OUT_DIR}/result.md"), md).unwrap();

    println!("  → {OUT_DIR}/context_summary.png");
    println!("  → {OUT_DIR}/result.md");
    println!();
    println!("========================================================================");
    println!("E104 完了  5-context sweep  pass counts: {:?}  [FINAL]",
        labels.iter().zip(pass_counts.iter()).map(|(l, c)| format!("{l}={c}")).collect::<Vec<_>>());
}
