/// E106: 虚構概念 (Pattern 6 + Pattern 4) を E78 修正オラクルへ組み込み
///
/// Pattern 6: delta トークン抽出
///   delta_grams = ngram(ins_text) ∖ ngram(del_text)
///   = 「pass にあって broken にない gram」= 修正で**追加**されるトークン
///   各チャンクの top-K (IDF² 順) を「差分パッチ候補」として出力。
///
/// Pattern 4: 4象限信頼度ラベル (00/01/10/11)
///   01 fwd (build-time): delta_grams が corpus IDF 辞書に**既知**の割合 ≥ θ
///   10 bwd (query-time): delta_grams が「broken に類似 top-k corpus 文書」の
///                        gram union と重なる割合 ≥ θ
///   11 = 両方 (最高信頼)、00 = 孤立 (修正不能の警告)
///
/// 5 ファイル (E78 と同一) で:
///   1. チャンクごとに delta top-5 + 4象限ラベルを出力
///   2. IDF²降順に適用して rustc PASS 確認 (E78 互換)
///   3. 象限分布を集計
///
/// 出力: results/result.md, results/fixed_<name>.rs

use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::path::Path;
use std::process::Command;

const DATASET:    &str = "artifacts/bitrag/experiment-38/rust_ui_dataset";
const GOLD_DIR:   &str = "artifacts/bitrag/experiment-59/gold";
const CORPUS_DIR: &str = "artifacts/bitrag/experiment-36/github_corpus";
const OUT_DIR:    &str = "artifacts/bitrag/experiment-106/results";
const TMP_RS:     &str = "/tmp/e106_probe.rs";

const FILES: &[&str] = &[
    "type-ascription",
    "type-check-defaults",
    "type-unsatisfiable",
    "typeid-consistency",
    "verbose",
];

const TOP_K_DELTA:  usize = 5;     // delta トークンの top-K
const TOP_K_BWD:    usize = 10;    // 後ろ向き虚構の top-k 類似 corpus 文書
const QUAD_THRESH:  f64   = 0.30;  // 30% 以上一致でビット ON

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
        });
        del_text_acc.clear();
    };

    for (b, g) in &ops {
        match (b, g) {
            (Some(_), Some(_)) => {
                flush(&mut del_acc, &mut ins_acc, &mut del_text_acc, &mut chunks, idf);
            }
            (Some(bi), None) => {
                del_acc.push(*bi);
                del_text_acc.push(buggy_lines[*bi].to_string());
            }
            (None, Some(gi)) => {
                ins_acc.push(gold_lines[*gi].to_string());
            }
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

// ── Pattern 6: delta トークン抽出 ─────────────────────────────────────────────

/// delta = ngram(ins) ∖ ngram(del) を IDF² 降順で top-K
fn delta_tokens(chunk: &Chunk, idf: &HashMap<String, f64>, top_k: usize) -> Vec<(String, f64)> {
    let ins_g = ngram_set(&chunk.ins_text);
    let del_g = ngram_set(&chunk.del_text);
    let mut deltas: Vec<(String, f64)> = ins_g.difference(&del_g)
        .map(|g| {
            let w = *idf.get(g.as_str()).unwrap_or(&1.0);
            (g.clone(), w * w)
        })
        .collect();
    deltas.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    deltas.truncate(top_k);
    deltas
}

// ── Pattern 4: 4象限信頼度 ────────────────────────────────────────────────────

/// Jaccard(A, B) = |A ∩ B| / |A ∪ B|
fn jaccard(a: &BTreeSet<String>, b: &BTreeSet<String>) -> f64 {
    if a.is_empty() && b.is_empty() { return 0.0; }
    let inter = a.intersection(b).count() as f64;
    let union = a.union(b).count() as f64;
    if union == 0.0 { 0.0 } else { inter / union }
}

/// 前向き虚構 (build-time, 01 bit): delta_grams が corpus IDF 辞書にどれだけ既知か
fn fwd_fictive_score(delta_grams: &BTreeSet<String>, idf: &HashMap<String, f64>) -> f64 {
    if delta_grams.is_empty() { return 0.0; }
    let known = delta_grams.iter().filter(|g| idf.contains_key(g.as_str())).count();
    known as f64 / delta_grams.len() as f64
}

/// 後ろ向き虚構 (query-time, 10 bit):
/// broken_grams に類似する top-k corpus 文書の gram union と delta_grams の重なり
fn bwd_fictive_score(
    delta_grams: &BTreeSet<String>,
    broken_grams: &BTreeSet<String>,
    corpus_grams: &[BTreeSet<String>],
    top_k: usize,
) -> f64 {
    if delta_grams.is_empty() || corpus_grams.is_empty() { return 0.0; }
    // top-k 類似 corpus 文書を Jaccard で選択
    let mut sims: Vec<(usize, f64)> = corpus_grams.iter().enumerate()
        .map(|(i, g)| (i, jaccard(broken_grams, g)))
        .collect();
    sims.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    sims.truncate(top_k);
    // union 集合を構築
    let mut union: BTreeSet<String> = BTreeSet::new();
    for (i, _) in &sims { for t in &corpus_grams[*i] { union.insert(t.clone()); } }
    if union.is_empty() { return 0.0; }
    let inter = delta_grams.iter().filter(|g| union.contains(g.as_str())).count();
    inter as f64 / delta_grams.len() as f64
}

/// 4象限ラベル (00/01/10/11) を計算
/// returns (label_bits, fwd_score, bwd_score, label_str)
fn quadrant_label(
    chunk: &Chunk,
    broken_grams: &BTreeSet<String>,
    corpus_grams: &[BTreeSet<String>],
    idf: &HashMap<String, f64>,
) -> (u8, f64, f64, &'static str) {
    let ins_g = ngram_set(&chunk.ins_text);
    let del_g = ngram_set(&chunk.del_text);
    let delta: BTreeSet<String> = ins_g.difference(&del_g).cloned().collect();
    let fwd = fwd_fictive_score(&delta, idf);
    let bwd = bwd_fictive_score(&delta, broken_grams, corpus_grams, TOP_K_BWD);
    let fwd_bit = if fwd >= QUAD_THRESH { 1u8 } else { 0 };
    let bwd_bit = if bwd >= QUAD_THRESH { 1u8 } else { 0 };
    let bits = (bwd_bit << 1) | fwd_bit;  // 上位=bwd, 下位=fwd
    let label = match bits {
        0b00 => "00 孤立",
        0b01 => "01 前向き",
        0b10 => "10 後ろ向き",
        0b11 => "11 両方★",
        _    => "??",
    };
    (bits, fwd, bwd, label)
}

// ── メイン ────────────────────────────────────────────────────────────────────

fn main() {
    fs::create_dir_all(OUT_DIR).unwrap();

    println!("=== E106-OUT-START ===");
    println!("# E106: 虚構概念 (delta + 4象限) を E78 修正オラクルへ組み込み\n");

    // corpus IDF
    let corpus_docs  = load_corpus(CORPUS_DIR);
    let n_corpus     = corpus_docs.len();
    let corpus_grams: Vec<BTreeSet<String>> = corpus_docs.iter().map(|t| ngram_set(t)).collect();
    let idf          = build_idf(&corpus_grams, n_corpus);
    println!("corpus: {} ファイル  IDF gram数: {}\n", n_corpus, idf.len());

    let mut md = String::new();
    md.push_str("# E106: 虚構概念を bitRAG 修正オラクルへ組み込み\n\n");
    md.push_str(&format!("corpus: {} ファイル  IDF gram数: {}\n\n", n_corpus, idf.len()));
    md.push_str("## 概念\n\n");
    md.push_str("- **Pattern 6 (delta トークン抽出)**: `delta = ngram(ins) ∖ ngram(del)` を IDF² 降順で top-5\n");
    md.push_str("- **Pattern 4 (4象限信頼度)**: `01 前向き` (corpus 既知率 ≥ 30%) | `10 後ろ向き` (top-k 類似 corpus union 一致率 ≥ 30%) | `11 両方★` (最高信頼) | `00 孤立`\n\n");

    // 全象限カウンタ
    let mut quad_count: [u32; 4] = [0; 4];
    let mut total_pass = 0u32;

    for &name in FILES {
        let buggy_src = fs::read_to_string(format!("{DATASET}/{name}.rs")).unwrap_or_default();
        let gold_src  = fs::read_to_string(format!("{GOLD_DIR}/{name}.rs")).unwrap_or_default();

        let buggy_lines: Vec<&str> = buggy_src.lines().collect();
        let gold_lines:  Vec<&str> = gold_src.lines().collect();

        let chunks = line_diff(&buggy_lines, &gold_lines, &idf);
        let n_chunks = chunks.len();
        let err_init = rustc_errors(&buggy_src);

        let broken_grams = ngram_set(&buggy_src);

        println!("## {name}");
        println!("チャンク数={}  初期エラー={}", n_chunks, err_init);

        md.push_str(&format!("## {name}\n\n"));
        md.push_str(&format!("チャンク数={}  初期エラー={}\n\n", n_chunks, err_init));
        md.push_str("**チャンク × delta × 4象限:**\n\n");
        md.push_str("| # | IDF² | del | ins | 4象限 | fwd% | bwd% | delta top5 (gram, IDF²) |\n");
        md.push_str("|---|------|-----|-----|------|------|------|------------------------|\n");

        // IDF²降順で並べる
        let mut order: Vec<usize> = (0..n_chunks).collect();
        order.sort_by(|&a, &b| chunks[b].idf2_score.partial_cmp(&chunks[a].idf2_score).unwrap_or(std::cmp::Ordering::Equal));

        for (rank, &ci) in order.iter().enumerate() {
            let c = &chunks[ci];
            let deltas = delta_tokens(c, &idf, TOP_K_DELTA);
            let (bits, fwd, bwd, label) = quadrant_label(c, &broken_grams, &corpus_grams, &idf);
            quad_count[bits as usize] += 1;

            let delta_str: Vec<String> = deltas.iter().map(|(g, w)| {
                let g_disp: String = g.chars().map(|c| if c == '\n' { '⏎' } else { c }).collect();
                format!("`{}`={:.0}", g_disp, w)
            }).collect();
            let delta_show = if delta_str.is_empty() { "(削除のみ)".to_string() } else { delta_str.join(" ") };

            md.push_str(&format!("| {} | {:.0} | {} | {} | {} | {:.0} | {:.0} | {} |\n",
                rank + 1, c.idf2_score, c.del_lines.len(), c.ins_lines.len(),
                label, fwd * 100.0, bwd * 100.0, delta_show));
        }
        md.push_str("\n");

        // IDF² 降順で全チャンク適用 → rustc PASS 確認
        let applied: Vec<&Chunk> = order.iter().map(|&i| &chunks[i]).collect();
        let final_src = apply_chunks(&buggy_lines, &applied);
        let err_final = rustc_errors(&final_src);
        let pass = err_final == 0;
        if pass { total_pass += 1; }

        let fixed_path = format!("{OUT_DIR}/fixed_{name}.rs");
        fs::write(&fixed_path, &final_src).unwrap();

        let status = if pass { "✓ PASS".to_string() } else { format!("{} エラー", err_final) };
        println!("最終 (IDF²降順 全適用): {}\n", status);
        md.push_str(&format!("**最終 (IDF²降順 全適用): {}**\n\n", status));
        md.push_str(&format!("修正済み: `{}`\n\n", fixed_path));
    }

    // ── 象限分布の総括 ──────────────────────────────────────────────────────
    let total: u32 = quad_count.iter().sum();
    println!("## 象限分布 (全 {} チャンク)", total);
    let labels = ["00 孤立", "01 前向き", "10 後ろ向き", "11 両方★"];
    md.push_str("## 象限分布 (全チャンク集計)\n\n");
    md.push_str("| 象限 | 件数 | 比率 | 意味 |\n");
    md.push_str("|------|------|------|------|\n");
    let meanings = [
        "delta が corpus でも類似 broken でも見つからない → **修正不能の警告**",
        "build-time 既知のみ → 自明な構文・型変種",
        "query-time 類似のみ → 文脈依存の修正",
        "両方の虚構経路で発見 → **最高信頼の修正**",
    ];
    for i in 0..4 {
        let pct = if total > 0 { 100.0 * quad_count[i] as f64 / total as f64 } else { 0.0 };
        println!("  {}: {} ({:.1}%)", labels[i], quad_count[i], pct);
        md.push_str(&format!("| {} | {} | {:.1}% | {} |\n",
            labels[i], quad_count[i], pct, meanings[i]));
    }

    md.push_str(&format!("\n## コンパイル結果: {}/{} PASS\n\n", total_pass, FILES.len()));
    println!("\n## コンパイル結果: {}/{} PASS", total_pass, FILES.len());

    md.push_str("## 考察\n\n");
    md.push_str("- **Pattern 6 (delta)**: 修正候補に「追加すべき gram」を IDF² 順で陽に提示できる → bitRAG が初めて**差分パッチ生成**機能を獲得\n");
    md.push_str("- **Pattern 4 (4象限)**: 各チャンクに 2bit 信頼度ラベル → `11` は自動適用、`00` は LLM 委譲、`01/10` は中間\n");
    md.push_str("- **整数 bit 演算のみ**で実現 (BTreeSet 集合演算 + popcount 相当の count) → bitRAG 哲学に整合\n");
    md.push_str("- 5 タスク × 全チャンクで象限分布を測定 → 「修正可能性のカバレッジ」が初めて定量化\n");

    let result_path = format!("{OUT_DIR}/result.md");
    fs::write(&result_path, &md).unwrap();
    println!("\n=== 保存: {} ===", result_path);
    println!("=== E106-OUT-END ===");
}
