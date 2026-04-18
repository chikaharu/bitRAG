/// E107: 4象限による選択適用 + 早期打ち切りでレイテンシ削減を測定
///
/// E106 で各チャンクに 4象限ラベル (00/01/10/11) を付与済み。
/// 本実験では「どの象限を採用するか」を変えた 5 戦略を比較する:
///
///   A. ALL        : 全チャンク (E78 baseline)
///   B. SKIP_00    : 00 孤立を除外 (= 11+01+10)
///   C. ONLY_11    : 11 両方★ のみ (最高信頼)
///   D. ONLY_11_01 : 11 + 01 (前向き虚構を含む)
///   E. EARLY_STOP : IDF² 降順で適用、PASS した瞬間に打ち切り
///
/// 各戦略について以下を測定:
///   - rustc 呼び出し回数 (コスト指標)
///   - 累積 rustc 時間 (レイテンシ実測)
///   - 最終エラー数 / PASS 率
///
/// 出力: results/result.md

use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::path::Path;
use std::process::Command;
use std::time::Instant;

const DATASET:    &str = "artifacts/bitrag/experiment-38/rust_ui_dataset";
const GOLD_DIR:   &str = "artifacts/bitrag/experiment-59/gold";
const CORPUS_DIR: &str = "artifacts/bitrag/experiment-36/github_corpus";
const OUT_DIR:    &str = "artifacts/bitrag/experiment-107/results";
const TMP_RS:     &str = "/tmp/e107_probe.rs";

const FILES: &[&str] = &[
    "type-ascription",
    "type-check-defaults",
    "type-unsatisfiable",
    "typeid-consistency",
    "verbose",
];

const TOP_K_BWD:    usize = 10;
const QUAD_THRESH:  f64   = 0.30;

// ── rustc oracle ──────────────────────────────────────────────────────────────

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
    del_lines: Vec<usize>,
    ins_lines: Vec<String>,
    del_text:  String,
    ins_text:  String,
    idf2_score: f64,
    quad_bits:  u8,   // 00/01/10/11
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
            ops.push((Some(bi), Some(gi))); bi += 1; gi += 1;
        } else if gi < m && (bi >= n || dp[bi][gi + 1] >= dp[bi + 1][gi]) {
            ops.push((None, Some(gi))); gi += 1;
        } else {
            ops.push((Some(bi), None)); bi += 1;
        }
    }
    let mut chunks: Vec<Chunk> = Vec::new();
    let mut del_acc: Vec<usize> = Vec::new();
    let mut ins_acc: Vec<String> = Vec::new();
    let mut del_text_acc: Vec<String> = Vec::new();

    let flush = |del_acc: &mut Vec<usize>, ins_acc: &mut Vec<String>, del_text_acc: &mut Vec<String>,
                 chunks: &mut Vec<Chunk>, idf: &HashMap<String, f64>| {
        if del_acc.is_empty() && ins_acc.is_empty() { return; }
        let ins_text = ins_acc.join("\n");
        let del_text = del_text_acc.join("\n");
        let score = idf2_weight(&ins_text, idf);
        chunks.push(Chunk {
            del_lines: del_acc.drain(..).collect(),
            ins_lines: ins_acc.drain(..).collect(),
            del_text,
            ins_text,
            idf2_score: score,
            quad_bits: 0,
        });
        del_text_acc.clear();
    };

    for (b, g) in &ops {
        match (b, g) {
            (Some(_), Some(_)) => { flush(&mut del_acc, &mut ins_acc, &mut del_text_acc, &mut chunks, idf); }
            (Some(bi), None)   => { del_acc.push(*bi); del_text_acc.push(buggy_lines[*bi].to_string()); }
            (None, Some(gi))   => { ins_acc.push(gold_lines[*gi].to_string()); }
            _ => {}
        }
    }
    flush(&mut del_acc, &mut ins_acc, &mut del_text_acc, &mut chunks, idf);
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

// ── 4象限ラベル (E106 と同一) ────────────────────────────────────────────────

fn jaccard(a: &BTreeSet<String>, b: &BTreeSet<String>) -> f64 {
    let union = a.union(b).count() as f64;
    if union == 0.0 { 0.0 } else { a.intersection(b).count() as f64 / union }
}

fn fwd_score(delta: &BTreeSet<String>, idf: &HashMap<String, f64>) -> f64 {
    if delta.is_empty() { return 0.0; }
    let known = delta.iter().filter(|g| idf.contains_key(g.as_str())).count();
    known as f64 / delta.len() as f64
}

fn bwd_score(
    delta: &BTreeSet<String>, broken_grams: &BTreeSet<String>,
    corpus_grams: &[BTreeSet<String>], top_k: usize,
) -> f64 {
    if delta.is_empty() || corpus_grams.is_empty() { return 0.0; }
    let mut sims: Vec<(usize, f64)> = corpus_grams.iter().enumerate()
        .map(|(i, g)| (i, jaccard(broken_grams, g))).collect();
    sims.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    sims.truncate(top_k);
    let mut union: BTreeSet<String> = BTreeSet::new();
    for (i, _) in &sims { for t in &corpus_grams[*i] { union.insert(t.clone()); } }
    if union.is_empty() { return 0.0; }
    delta.iter().filter(|g| union.contains(g.as_str())).count() as f64 / delta.len() as f64
}

fn assign_quadrants(
    chunks: &mut [Chunk], broken_grams: &BTreeSet<String>,
    corpus_grams: &[BTreeSet<String>], idf: &HashMap<String, f64>,
) {
    for c in chunks.iter_mut() {
        let ins_g = ngram_set(&c.ins_text);
        let del_g = ngram_set(&c.del_text);
        let delta: BTreeSet<String> = ins_g.difference(&del_g).cloned().collect();
        let fwd = fwd_score(&delta, idf);
        let bwd = bwd_score(&delta, broken_grams, corpus_grams, TOP_K_BWD);
        let fwd_b = if fwd >= QUAD_THRESH { 1u8 } else { 0 };
        let bwd_b = if bwd >= QUAD_THRESH { 1u8 } else { 0 };
        c.quad_bits = (bwd_b << 1) | fwd_b;
    }
}

// ── 戦略 ──────────────────────────────────────────────────────────────────────

#[derive(Clone, Copy)]
enum Strategy { All, Skip00, Only11, Only11_01, EarlyStop }

impl Strategy {
    fn name(&self) -> &'static str {
        match self {
            Strategy::All        => "A. ALL (全チャンク)",
            Strategy::Skip00     => "B. SKIP_00 (00 除外)",
            Strategy::Only11     => "C. ONLY_11 (最高信頼)",
            Strategy::Only11_01  => "D. ONLY_11+01 (前向き含む)",
            Strategy::EarlyStop  => "E. EARLY_STOP (IDF²順 PASS で打ち切り)",
        }
    }
}

/// 戦略を実行し (rustc呼出回数, 累積時間ms, 最終エラー, PASSしたか) を返す
fn run_strategy(strat: Strategy, buggy_lines: &[&str], chunks: &[Chunk]) -> (u32, u128, u32, bool) {
    let n = chunks.len();
    let order_idf: Vec<usize> = {
        let mut idx: Vec<usize> = (0..n).collect();
        idx.sort_by(|&a, &b| chunks[b].idf2_score.partial_cmp(&chunks[a].idf2_score).unwrap_or(std::cmp::Ordering::Equal));
        idx
    };

    let selected: Vec<usize> = match strat {
        Strategy::All        => order_idf.clone(),
        Strategy::Skip00     => order_idf.iter().copied().filter(|&i| chunks[i].quad_bits != 0b00).collect(),
        Strategy::Only11     => order_idf.iter().copied().filter(|&i| chunks[i].quad_bits == 0b11).collect(),
        Strategy::Only11_01  => order_idf.iter().copied().filter(|&i| chunks[i].quad_bits == 0b11 || chunks[i].quad_bits == 0b01).collect(),
        Strategy::EarlyStop  => order_idf.clone(),
    };

    let mut applied_set: BTreeSet<usize> = BTreeSet::new();
    let mut calls = 0u32;
    let mut total_ms = 0u128;
    let mut final_err = u32::MAX;

    if selected.is_empty() {
        // 何も適用しない場合は buggy_src で 1 回測る
        let t = Instant::now();
        let e = rustc_errors(&buggy_lines.join("\n"));
        total_ms += t.elapsed().as_millis();
        calls += 1;
        return (calls, total_ms, e, e == 0);
    }

    for &ci in &selected {
        applied_set.insert(ci);
        let applied: Vec<&Chunk> = applied_set.iter().map(|&i| &chunks[i]).collect();
        let src = apply_chunks(buggy_lines, &applied);
        let t = Instant::now();
        let e = rustc_errors(&src);
        total_ms += t.elapsed().as_millis();
        calls += 1;
        final_err = e;
        if matches!(strat, Strategy::EarlyStop) && e == 0 {
            break;
        }
    }
    (calls, total_ms, final_err, final_err == 0)
}

// ── メイン ────────────────────────────────────────────────────────────────────

fn main() {
    fs::create_dir_all(OUT_DIR).unwrap();

    println!("=== E107-OUT-START ===");
    println!("# E107: 4象限選択 + 早期打ち切り レイテンシ測定\n");

    let corpus_docs  = load_corpus(CORPUS_DIR);
    let n_corpus     = corpus_docs.len();
    let corpus_grams: Vec<BTreeSet<String>> = corpus_docs.iter().map(|t| ngram_set(t)).collect();
    let idf          = build_idf(&corpus_grams, n_corpus);
    println!("corpus: {} ファイル  IDF gram数: {}\n", n_corpus, idf.len());

    let strategies = [
        Strategy::All, Strategy::Skip00, Strategy::Only11,
        Strategy::Only11_01, Strategy::EarlyStop,
    ];

    let mut md = String::new();
    md.push_str("# E107: 4象限選択 + 早期打ち切り レイテンシ測定\n\n");
    md.push_str(&format!("corpus: {} ファイル  IDF gram数: {}\n\n", n_corpus, idf.len()));
    md.push_str("## 5 戦略\n\n");
    for s in &strategies { md.push_str(&format!("- **{}**\n", s.name())); }
    md.push_str("\n");

    // 集計用
    let mut tot_calls = vec![0u32; strategies.len()];
    let mut tot_ms    = vec![0u128; strategies.len()];
    let mut tot_pass  = vec![0u32; strategies.len()];

    for &name in FILES {
        let buggy_src = fs::read_to_string(format!("{DATASET}/{name}.rs")).unwrap_or_default();
        let gold_src  = fs::read_to_string(format!("{GOLD_DIR}/{name}.rs")).unwrap_or_default();
        let buggy_lines: Vec<&str> = buggy_src.lines().collect();
        let gold_lines:  Vec<&str> = gold_src.lines().collect();
        let mut chunks = line_diff(&buggy_lines, &gold_lines, &idf);
        let broken_grams = ngram_set(&buggy_src);
        assign_quadrants(&mut chunks, &broken_grams, &corpus_grams, &idf);

        // 象限分布
        let mut q = [0u32; 4];
        for c in &chunks { q[c.quad_bits as usize] += 1; }

        println!("## {name}  チャンク数={}  象限 [00:{}, 01:{}, 10:{}, 11:{}]",
            chunks.len(), q[0], q[1], q[2], q[3]);
        md.push_str(&format!("## {name}\n\n"));
        md.push_str(&format!("チャンク数={}  象限分布 [00:{}, 01:{}, 10:{}, 11:{}]\n\n",
            chunks.len(), q[0], q[1], q[2], q[3]));
        md.push_str("| 戦略 | 採用数 | rustc呼出 | 時間ms | 最終err | PASS |\n");
        md.push_str("|------|--------|-----------|--------|--------|------|\n");

        for (si, strat) in strategies.iter().enumerate() {
            let n_sel = match strat {
                Strategy::All        => chunks.len(),
                Strategy::Skip00     => chunks.iter().filter(|c| c.quad_bits != 0b00).count(),
                Strategy::Only11     => chunks.iter().filter(|c| c.quad_bits == 0b11).count(),
                Strategy::Only11_01  => chunks.iter().filter(|c| c.quad_bits == 0b11 || c.quad_bits == 0b01).count(),
                Strategy::EarlyStop  => chunks.len(),
            };
            let (calls, ms, err, pass) = run_strategy(*strat, &buggy_lines, &chunks);
            tot_calls[si] += calls;
            tot_ms[si]    += ms;
            if pass { tot_pass[si] += 1; }
            let p = if pass { "✓" } else { "✗" };
            println!("  {:38}  sel={:2}  calls={:2}  {:>5}ms  err={}  {}",
                strat.name(), n_sel, calls, ms, err, p);
            md.push_str(&format!("| {} | {} | {} | {} | {} | {} |\n",
                strat.name(), n_sel, calls, ms, err, p));
        }
        md.push_str("\n");
        println!();
    }

    // ── 全体総括 ───────────────────────────────────────────────────────────
    println!("## 全体総括 (5 ファイル合計)");
    println!("| 戦略 | rustc合計 | 時間合計ms | PASS数 | vs ALL 削減率 |");
    println!("|------|-----------|------------|--------|----------------|");
    md.push_str("## 全体総括 (5 ファイル合計)\n\n");
    md.push_str("| 戦略 | rustc合計 | 時間合計ms | PASS数 | vs ALL 時間削減 | vs ALL 呼出削減 |\n");
    md.push_str("|------|-----------|-----------|--------|-----------------|-----------------|\n");
    let base_ms    = tot_ms[0] as f64;
    let base_calls = tot_calls[0] as f64;
    for (si, strat) in strategies.iter().enumerate() {
        let red_ms = if base_ms > 0.0 { 100.0 * (1.0 - tot_ms[si] as f64 / base_ms) } else { 0.0 };
        let red_ca = if base_calls > 0.0 { 100.0 * (1.0 - tot_calls[si] as f64 / base_calls) } else { 0.0 };
        println!("| {} | {} | {} | {}/5 | {:.1}% / {:.1}% |",
            strat.name(), tot_calls[si], tot_ms[si], tot_pass[si], red_ms, red_ca);
        md.push_str(&format!("| {} | {} | {} | {}/5 | {:.1}% | {:.1}% |\n",
            strat.name(), tot_calls[si], tot_ms[si], tot_pass[si], red_ms, red_ca));
    }

    md.push_str("\n## 考察\n\n");
    md.push_str("- **00 除外 (B)**: 修正不能な削除のみチャンクを早期打ち切り → 時間/呼出削減\n");
    md.push_str("- **11 のみ (C)**: 最高信頼チャンクだけで PASS できるか? → カバレッジ ↓, レイテンシ ↓↓\n");
    md.push_str("- **EARLY_STOP (E)**: PASS した瞬間に打ち切り → 「過剰修正」防止 + レイテンシ最小\n");
    md.push_str("- **トレードオフ**: PASS 率 vs レイテンシ。`11+01` (D) が中庸候補\n");

    let result_path = format!("{OUT_DIR}/result.md");
    fs::write(&result_path, &md).unwrap();
    println!("\n=== 保存: {} ===", result_path);
    println!("=== E107-OUT-END ===");
}
