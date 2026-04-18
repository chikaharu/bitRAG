/// E105: 圧縮率 9 段スイープ × 多指標性能測定 (順序の質を強調)
///
/// 背景:
///   E104 は全チャンク適用 + 0.1/1/10/100% の 4 点で測ったが、
///   全チャンク適用は LCS が完全 oracle なので「順序の質」が結果に現れない。
///   本実験は (a) スイープを 9 段に細分化し、(b) チャンクを top-K だけ適用する
///   ことで圧縮率による IDF² 順序の質を性能差として浮かび上がらせる。
///
/// 指標 (圧縮率に対する依存性を測る):
///   P1: pass_top50      … top 50% チャンクのみ適用での PASS/5 (順序の質)
///   P2: err_top50_sum   … 同上の残留エラー合計
///   P3: pass_top1       … top 1 チャンクのみ適用での PASS/5 (最高優先順位の正確性)
///   P4: err_top1_sum    … 同上の残留エラー合計
///   P5: min_chunks_to_pass_avg … IDF² 順で 1 つずつ追加して PASS に到達するまでの平均
///   P6: vocab           … IDF 辞書サイズ
///   P7: entropy_bits    … IDF² 分布の Shannon エントロピー (識別力の集中度)
///   P8: sharpness       … max(IDF²) / mean(IDF²)
///   P9: index_bytes     … IDF 辞書メモリ概算
///   P10: build_us       … IDF 構築時間 (μs)
///
/// ハイパー無し・LLM 無し・整数 + ln() のみ。

use plotters::prelude::*;
use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::path::Path;
use std::process::Command;
use std::time::Instant;

const DATASET:    &str = "artifacts/bitrag/experiment-38/rust_ui_dataset";
const GOLD_DIR:   &str = "artifacts/bitrag/experiment-59/gold";
const CORPUS_DIR: &str = "artifacts/bitrag/experiment-36/github_corpus";
const OUT_DIR:    &str = "artifacts/bitrag/experiment-105/results";
const TMP_RS:     &str = "/tmp/e105_probe.rs";

const FILES: &[&str] = &[
    "type-ascription",
    "type-check-defaults",
    "type-unsatisfiable",
    "typeid-consistency",
    "verbose",
];

/// (label, numerator, denominator) で圧縮率 = num/den を表現
/// 0.01% ~ 100% の 9 段
const RATIOS: &[(&str, u64, u64)] = &[
    ("0.01pct", 1, 10000),
    ("0.05pct", 5, 10000),
    ("0.1pct",  1, 1000),
    ("0.5pct",  5, 1000),
    ("1pct",    1, 100),
    ("5pct",    5, 100),
    ("10pct",   1, 10),
    ("50pct",   5, 10),
    ("100pct",  1, 1),
];

// ── rustc oracle ─────────────────────────────────────────────────────────────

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

// ── n-gram / IDF ─────────────────────────────────────────────────────────────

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

/// 等間隔サンプリング (決定的)。最低 1 行確保。
fn deterministic_subsample<'a>(all: &'a [String], num: u64, den: u64) -> Vec<&'a String> {
    let n = all.len();
    let target = ((n as u128 * num as u128 + (den as u128 - 1)) / den as u128).max(1) as usize;
    let target = target.min(n);
    let stride = ((n + target - 1) / target).max(1);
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

/// IDF² 分布の Shannon エントロピー (bits)。
/// 識別力が一様なら高、特定 gram に集中していれば低。
fn idf2_entropy(idf: &HashMap<String, f64>) -> f64 {
    let weights: Vec<f64> = idf.values().map(|v| v * v).collect();
    let total: f64 = weights.iter().sum();
    if total <= 0.0 { return 0.0; }
    let mut h = 0.0f64;
    for w in &weights {
        if *w > 0.0 {
            let p = w / total;
            h -= p * p.log2();
        }
    }
    h
}

/// IDF² の最大値 / 平均値。1.0 に近いほど平坦、大きいほど尖り (識別力集中)。
fn idf2_sharpness(idf: &HashMap<String, f64>) -> f64 {
    if idf.is_empty() { return 0.0; }
    let weights: Vec<f64> = idf.values().map(|v| v * v).collect();
    let max = weights.iter().cloned().fold(0.0f64, f64::max);
    let mean: f64 = weights.iter().sum::<f64>() / (weights.len() as f64);
    if mean <= 0.0 { 0.0 } else { max / mean }
}

/// IDF 辞書のメモリ概算 (バイト)。
/// String キー (バッファ + 24B) + f64 値 (8B) + HashMap エントリオーバーヘッド (~32B) を計上。
fn estimate_index_bytes(idf: &HashMap<String, f64>) -> usize {
    let mut total: usize = 0;
    for (k, _) in idf.iter() {
        total += k.len()      // String 内部バッファ
              + 24            // String struct (ptr, len, cap)
              + 8             // f64 値
              + 32;           // HashMap エントリ概算
    }
    total
}

// ── 行 diff → チャンク ─────────────────────────────────────────────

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

// ── プロット (主要指標 4 本を 1 枚に) ─────────────────────────────────────

struct Row {
    label: String,
    sample_lines: usize,
    pass_top1: u32,
    err_top1_sum: u32,
    pass_top50: u32,
    err_top50_sum: u32,
    pass_full: u32,
    err_full_sum: u32,
    min_to_pass_avg: f64,
    vocab: usize,
    entropy: f64,
    sharpness: f64,
    index_bytes: usize,
    build_us: u128,
    oracle_us: u128,
    coverage_pct: f64,        // チャンク n-gram のうち IDF にヒットする割合 (情報被覆率)
    rank_kendall_vs_100: f64, // 各ファイルのチャンク IDF² 順位 と 100% 時の順位 との Kendall τ 平均
}

/// テキスト無しのバー描画 (フォント依存を回避)。
/// 4 パネル: top1 PASS / top50 PASS / vocab / entropy
fn plot_metrics(rows: &[Row]) {
    let path = format!("{OUT_DIR}/compression_sweep.png");
    let root = BitMapBackend::new(&path, (1100, 700)).into_drawing_area();
    root.fill(&WHITE).unwrap();
    let panels = root.split_evenly((2, 2));
    let n = rows.len();

    // PANEL 1: pass_top1 (青)
    {
        let mut chart = ChartBuilder::on(&panels[0])
            .margin(20)
            .build_cartesian_2d(0usize..n + 1, 0.0f64..6.0).unwrap();
        chart.draw_series(rows.iter().enumerate().map(|(i, r)| {
            Rectangle::new([(i, 0.0), (i + 1, r.pass_top1 as f64)], BLUE.filled())
        })).unwrap();
    }
    // PANEL 2: pass_top50 (緑)
    {
        let mut chart = ChartBuilder::on(&panels[1])
            .margin(20)
            .build_cartesian_2d(0usize..n + 1, 0.0f64..6.0).unwrap();
        chart.draw_series(rows.iter().enumerate().map(|(i, r)| {
            Rectangle::new([(i, 0.0), (i + 1, r.pass_top50 as f64)], GREEN.filled())
        })).unwrap();
    }
    // PANEL 3: vocab (マゼンタ)
    {
        let max_v = rows.iter().map(|r| r.vocab).max().unwrap_or(1) as f64 + 1.0;
        let mut chart = ChartBuilder::on(&panels[2])
            .margin(20)
            .build_cartesian_2d(0usize..n + 1, 0.0f64..max_v).unwrap();
        chart.draw_series(rows.iter().enumerate().map(|(i, r)| {
            Rectangle::new([(i, 0.0), (i + 1, r.vocab as f64)], MAGENTA.filled())
        })).unwrap();
    }
    // PANEL 4: entropy (赤)
    {
        let max_h = rows.iter().map(|r| r.entropy).fold(0.0f64, f64::max) + 1.0;
        let mut chart = ChartBuilder::on(&panels[3])
            .margin(20)
            .build_cartesian_2d(0usize..n + 1, 0.0f64..max_h).unwrap();
        chart.draw_series(rows.iter().enumerate().map(|(i, r)| {
            Rectangle::new([(i, 0.0), (i + 1, r.entropy)], RED.filled())
        })).unwrap();
    }
}

// ── メイン ───────────────────────────────────────────────────────────────────

fn main() {
    fs::create_dir_all(OUT_DIR).unwrap();

    println!("# E105: 圧縮率 9 段スイープ × 多指標性能測定\n");

    println!("[Step 1] corpus 行プール読み込み...");
    let all_lines = load_corpus_lines(CORPUS_DIR);
    let total_lines = all_lines.len();
    println!("  total lines: {}", total_lines);

    println!("[Step 2] 各圧縮率で IDF 構築 + 指標計測...");
    let mut idf_table: Vec<(String, HashMap<String, f64>, usize, u128, f64, f64, usize)> = Vec::new();
    for &(label, num, den) in RATIOS {
        let sub = deterministic_subsample(&all_lines, num, den);
        let t0 = Instant::now();
        let grams: Vec<BTreeSet<String>> = sub.iter().map(|s| ngram_set(s)).collect();
        let idf = build_idf(&grams, sub.len());
        let build_us = t0.elapsed().as_micros();
        let entropy = idf2_entropy(&idf);
        let sharp = idf2_sharpness(&idf);
        let bytes = estimate_index_bytes(&idf);
        println!(
            "  {:>8}: lines={:>5} vocab={:>6} entropy={:>6.2}b sharp={:>7.2} idx≈{:>6}KB build={:>6}μs",
            label, sub.len(), idf.len(), entropy, sharp, bytes / 1024, build_us
        );
        idf_table.push((label.to_string(), idf, sub.len(), build_us, entropy, sharp, bytes));
    }

    println!("[Step 3] 各圧縮率 × 5 ファイルで rustc oracle 修正...");

    let mut rows: Vec<Row> = Vec::new();

    // ファイル別エラー行列も保存
    let mut per_file_table: Vec<(String, Vec<u32>, u32)> = Vec::new(); // (file, errs per ratio, init_err)
    for &name in FILES {
        per_file_table.push((name.to_string(), Vec::new(), 0));
    }

    // 先に init_err を計算
    let mut buggy_cache: Vec<(String, String, u32)> = Vec::new();
    for &name in FILES {
        let buggy_src = fs::read_to_string(format!("{DATASET}/{name}.rs")).unwrap_or_default();
        let gold_src  = fs::read_to_string(format!("{GOLD_DIR}/{name}.rs")).unwrap_or_default();
        if buggy_src.is_empty() || gold_src.is_empty() {
            panic!("missing file: {}", name);
        }
        let init = rustc_errors(&buggy_src);
        println!("  init {name}: err={init}");
        buggy_cache.push((buggy_src, gold_src, init));
    }
    for (i, &name) in FILES.iter().enumerate() {
        per_file_table[i].2 = buggy_cache[i].2;
        per_file_table[i].0 = name.to_string();
    }

    // 共通: ファイルごとに 1 回だけチャンクを抽出 (LCS) → IDF² で並べ替えた配列を保持
    // チャンク自体は IDF に依存しない (LCS のみ) ので、IDF が変わるたびにスコアと並びだけ再計算する。

    // 100% IDF を基準にしたチャンク順位を先に計算 (Kendall τ 用)
    let idf_full = &idf_table.last().unwrap().1;
    let mut baseline_ranks: Vec<Vec<usize>> = Vec::new(); // [file_idx][chunk_idx] = rank at 100%
    let mut chunk_grams_per_file: Vec<Vec<BTreeSet<String>>> = Vec::new();
    for fi in 0..FILES.len() {
        let (buggy_src, gold_src, _) = &buggy_cache[fi];
        let buggy_lines: Vec<&str> = buggy_src.lines().collect();
        let gold_lines:  Vec<&str> = gold_src.lines().collect();
        let chunks = line_diff(&buggy_lines, &gold_lines, idf_full);
        // 各チャンクの (元 idx, score) を IDF² 降順にして rank を割当
        let mut idx_score: Vec<(usize, f64)> = chunks.iter().enumerate()
            .map(|(i, c)| (i, c.idf2_score)).collect();
        idx_score.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
        let mut ranks = vec![0usize; chunks.len()];
        for (rank, (orig_i, _)) in idx_score.iter().enumerate() {
            ranks[*orig_i] = rank;
        }
        baseline_ranks.push(ranks);
        // 各チャンクの n-gram 集合を保存 (coverage 用)
        let grams_per_chunk: Vec<BTreeSet<String>> = chunks.iter()
            .map(|c| ngram_set(&c.ins_lines.join("\n")))
            .collect();
        chunk_grams_per_file.push(grams_per_chunk);
    }

    for (label, idf, n_lines, build_us, entropy, sharp, bytes) in &idf_table {
        let mut pass_top1 = 0u32;
        let mut err_top1_sum = 0u32;
        let mut pass_top50 = 0u32;
        let mut err_top50_sum = 0u32;
        let mut pass_full = 0u32;
        let mut err_full_sum = 0u32;
        let mut min_to_pass_acc: f64 = 0.0;
        let mut min_to_pass_cnt: u32 = 0;
        let mut cov_hits: u64 = 0;
        let mut cov_total: u64 = 0;
        let mut tau_acc: f64 = 0.0;
        let mut tau_cnt: u32 = 0;
        let t_oracle = Instant::now();

        for (fi, &name) in FILES.iter().enumerate() {
            let (buggy_src, gold_src, _init) = &buggy_cache[fi];
            let buggy_lines: Vec<&str> = buggy_src.lines().collect();
            let gold_lines:  Vec<&str> = gold_src.lines().collect();
            let chunks = line_diff(&buggy_lines, &gold_lines, idf);
            // IDF² 降順 (本実験で再計算する必要があるのでここで都度作る)
            let mut chunks_sorted = chunks.clone();
            chunks_sorted.sort_by(|a, b| b.idf2_score.partial_cmp(&a.idf2_score)
                .unwrap_or(std::cmp::Ordering::Equal));
            let n_ch = chunks_sorted.len();

            // top-1
            let err_t1 = if n_ch > 0 {
                let order: Vec<&Chunk> = chunks_sorted.iter().take(1).collect();
                let fixed = apply_chunks(&buggy_lines, &order);
                rustc_errors(&fixed)
            } else { rustc_errors(buggy_src) };
            if err_t1 == 0 { pass_top1 += 1; }
            err_top1_sum += err_t1;

            // top-50%
            let k50 = ((n_ch + 1) / 2).max(1).min(n_ch.max(1));
            let err_t50 = if n_ch > 0 {
                let order: Vec<&Chunk> = chunks_sorted.iter().take(k50).collect();
                let fixed = apply_chunks(&buggy_lines, &order);
                rustc_errors(&fixed)
            } else { rustc_errors(buggy_src) };
            if err_t50 == 0 { pass_top50 += 1; }
            err_top50_sum += err_t50;

            // full
            let err_full = if n_ch > 0 {
                let order: Vec<&Chunk> = chunks_sorted.iter().collect();
                let fixed = apply_chunks(&buggy_lines, &order);
                rustc_errors(&fixed)
            } else { rustc_errors(buggy_src) };
            if err_full == 0 { pass_full += 1; }
            err_full_sum += err_full;

            // min_to_pass: 1, 2, 3 ... と top-K を増やしていって PASS に達する K
            let mut min_k: i64 = -1;
            for k in 1..=n_ch {
                let order: Vec<&Chunk> = chunks_sorted.iter().take(k).collect();
                let fixed = apply_chunks(&buggy_lines, &order);
                if rustc_errors(&fixed) == 0 {
                    min_k = k as i64;
                    break;
                }
            }
            if min_k > 0 {
                min_to_pass_acc += min_k as f64;
                min_to_pass_cnt += 1;
            }

            // 情報被覆率 (チャンク n-gram のうち IDF にあるもの)
            for grams in &chunk_grams_per_file[fi] {
                for g in grams {
                    cov_total += 1;
                    if idf.contains_key(g) { cov_hits += 1; }
                }
            }
            // Kendall τ: この ratio で再採点した順位 vs 100% baseline 順位
            let mut idx_score: Vec<(usize, f64)> = chunks.iter().enumerate()
                .map(|(i, c)| (i, c.idf2_score)).collect();
            idx_score.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
            let mut my_ranks = vec![0usize; chunks.len()];
            for (rank, (orig_i, _)) in idx_score.iter().enumerate() {
                my_ranks[*orig_i] = rank;
            }
            // 完全一致なら τ=1, 完全逆転なら τ=-1
            let n = my_ranks.len();
            if n >= 2 {
                let base = &baseline_ranks[fi];
                if base.len() == n {
                    let mut concord: i64 = 0;
                    let mut discord: i64 = 0;
                    for i in 0..n {
                        for j in (i+1)..n {
                            let a = (my_ranks[i] as i64 - my_ranks[j] as i64).signum();
                            let b = (base[i] as i64 - base[j] as i64).signum();
                            if a == 0 || b == 0 { continue; }
                            if a == b { concord += 1; } else { discord += 1; }
                        }
                    }
                    let total = concord + discord;
                    if total > 0 {
                        tau_acc += (concord - discord) as f64 / total as f64;
                        tau_cnt += 1;
                    }
                }
            }

            per_file_table[fi].1.push(err_t50);
            // top-50% 修正後ソースを代表として保存
            if n_ch > 0 {
                let order: Vec<&Chunk> = chunks_sorted.iter().take(k50).collect();
                let fixed = apply_chunks(&buggy_lines, &order);
                let path = format!("{OUT_DIR}/fixed_{label}_{name}.rs");
                fs::write(&path, &fixed).unwrap();
            }
        }
        let oracle_us = t_oracle.elapsed().as_micros();
        let min_to_pass_avg = if min_to_pass_cnt > 0 {
            min_to_pass_acc / (min_to_pass_cnt as f64)
        } else { -1.0 };
        let coverage_pct = if cov_total > 0 { cov_hits as f64 / cov_total as f64 * 100.0 } else { 0.0 };
        let kendall = if tau_cnt > 0 { tau_acc / tau_cnt as f64 } else { 0.0 };

        println!(
            "  ratio={:>8} top1={}/5 (err={:>2}) top50={}/5 (err={:>2}) full={}/5 (err={:>2}) min2pass≈{:>4.1} cov={:>5.1}% τ={:>+.3} oracle={:>7}μs",
            label, pass_top1, err_top1_sum, pass_top50, err_top50_sum,
            pass_full, err_full_sum, min_to_pass_avg, coverage_pct, kendall, oracle_us
        );
        rows.push(Row {
            label: label.clone(),
            sample_lines: *n_lines,
            pass_top1, err_top1_sum,
            pass_top50, err_top50_sum,
            pass_full, err_full_sum,
            min_to_pass_avg,
            vocab: idf.len(),
            entropy: *entropy,
            sharpness: *sharp,
            index_bytes: *bytes,
            build_us: *build_us,
            oracle_us,
            coverage_pct,
            rank_kendall_vs_100: kendall,
        });
    }

    println!("[Step 4] プロット + result.md 出力...");
    plot_metrics(&rows);

    let mut md = String::new();
    md.push_str("# E105: 圧縮率 9 段スイープ × 多指標性能測定\n\n");
    md.push_str(&format!("- corpus 行: **{total_lines}**\n"));
    md.push_str("- n-gram = 2/3/4 文字, IDF = ln((N+1)/(df+1)) + 1\n");
    md.push_str("- 修正対象: 5 タスク (type-ascription / type-check-defaults / type-unsatisfiable / typeid-consistency / verbose)\n");
    md.push_str("- ハイパー無し・LLM 無し・整数 + ln()\n\n");

    md.push_str("## サマリ表 (主指標)\n\n");
    md.push_str("| ratio | lines | vocab | idx KB | build μs | cov% | τ_vs100 | top1 PASS | top1 err | top50 PASS | top50 err | full PASS | full err | min2pass | entropy | sharp |\n");
    md.push_str("|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|\n");
    for r in &rows {
        md.push_str(&format!(
            "| {} | {} | {} | {} | {} | **{:.1}** | **{:+.3}** | **{}** | {} | **{}** | {} | {} | {} | {:.2} | {:.2} | {:.2} |\n",
            r.label, r.sample_lines, r.vocab, r.index_bytes / 1024, r.build_us,
            r.coverage_pct, r.rank_kendall_vs_100,
            r.pass_top1, r.err_top1_sum,
            r.pass_top50, r.err_top50_sum,
            r.pass_full, r.err_full_sum,
            r.min_to_pass_avg,
            r.entropy, r.sharpness
        ));
    }

    md.push_str("\n## ファイル × 圧縮率 残留エラー\n\n");
    md.push_str("| file | init |");
    for r in &rows { md.push_str(&format!(" {} |", r.label)); }
    md.push_str("\n|---|---:|");
    for _ in &rows { md.push_str("---:|"); }
    md.push_str("\n");
    for (name, errs, init) in &per_file_table {
        md.push_str(&format!("| {} | {} |", name, init));
        for e in errs {
            md.push_str(&format!(" {} |", e));
        }
        md.push_str("\n");
    }

    md.push_str("\n## 指標の意味\n\n");
    md.push_str("- **PASS/5**: rustc 修正成功数 (主指標)\n");
    md.push_str("- **err sum**: 修正後 rustc 残留エラーの合計 (低いほど良い、二次指標)\n");
    md.push_str("- **vocab**: IDF 辞書サイズ (= 残った識別語彙数)\n");
    md.push_str("- **entropy bits**: IDF² 重み分布の Shannon エントロピー。低いほど特定 gram に集中 = 識別力鋭い\n");
    md.push_str("- **sharpness**: max(IDF²) / mean(IDF²)。大きいほど尖り (稀少 gram の優位性)\n");
    md.push_str("- **idx KB**: IDF 辞書メモリ概算\n");
    md.push_str("- **build μs / oracle μs**: 計算時間\n");

    md.push_str("\n## stdout マーカー\n\n`9-ratio sweep`, `[FINAL]`\n");

    fs::write(format!("{OUT_DIR}/result.md"), md).unwrap();

    println!("  → {OUT_DIR}/compression_sweep.png");
    println!("  → {OUT_DIR}/result.md");
    println!();
    println!("========================================================================");
    let summary: Vec<String> = rows.iter()
        .map(|r| format!("{}=t1:{}/t50:{}/full:{}", r.label, r.pass_top1, r.pass_top50, r.pass_full))
        .collect();
    println!("E105 完了  9-ratio sweep  PASS: {}  [FINAL]", summary.join("  "));
}
