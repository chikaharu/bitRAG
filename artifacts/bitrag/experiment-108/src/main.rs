/// E108: 入力特徴と出力 (rustc 効果) の対応関係を検証
///
/// E107 で「象限ラベルでフィルタすると PASS が崩壊」した。原因仮説:
/// 「入力特徴 (IDF², 4象限, del/ins比) が、実際の出力 (Δerr) を
///  予測できていない」のではないか?
///
/// 本実験は各チャンク i について:
///   delta_err_alone(i) = err(buggy) - err(buggy + chunk_i のみ適用)
/// を実測し、入力 → 出力 の対応関係を以下 4 指標で評価する:
///
///   M1. Spearman 順位相関  IDF² vs delta_err_alone
///   M2. 4象限ごとの mean(delta_err_alone)
///   M3. del/ins 区分 (純削除 / 純挿入 / 置換) ごとの mean(delta_err_alone)
///   M4. delta_err_alone>0 (役立つ) の象限内陽性率
///
/// 出力: results/result.md

use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::path::Path;
use std::process::Command;

const DATASET:    &str = "artifacts/bitrag/experiment-38/rust_ui_dataset";
const GOLD_DIR:   &str = "artifacts/bitrag/experiment-59/gold";
const CORPUS_DIR: &str = "artifacts/bitrag/experiment-36/github_corpus";
const OUT_DIR:    &str = "artifacts/bitrag/experiment-108/results";
const TMP_RS:     &str = "/tmp/e108_probe.rs";

const FILES: &[&str] = &[
    "type-ascription", "type-check-defaults", "type-unsatisfiable",
    "typeid-consistency", "verbose",
];

const TOP_K_BWD:   usize = 10;
const QUAD_THRESH: f64   = 0.30;

// ── rustc oracle ──────────────────────────────────────────────────────────────

fn rustc_errors(src: &str) -> i32 {
    fs::write(TMP_RS, src).expect("tmp write");
    let out = Command::new("rustc")
        .args(["--edition=2021", "--error-format=short", TMP_RS])
        .output()
        .expect("rustc");
    let stderr = String::from_utf8_lossy(&out.stderr).to_string();
    stderr.lines().find_map(|l| {
        l.strip_prefix("error: aborting due to ")
            .and_then(|r| r.split_whitespace().next())
            .and_then(|t| t.parse::<i32>().ok())
    }).unwrap_or_else(|| stderr.lines().filter(|l| l.starts_with("error[")).count() as i32)
}

// ── n-gram / IDF / corpus ────────────────────────────────────────────────────

fn ngram_set(text: &str) -> BTreeSet<String> {
    let ch: Vec<char> = text.chars().collect();
    let mut s = BTreeSet::new();
    for n in [2usize, 3, 4] {
        if ch.len() >= n {
            for i in 0..=ch.len() - n { s.insert(ch[i..i + n].iter().collect()); }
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
    df.into_iter().map(|(g, d)| {
        let idf = ((n_docs as f64 + 1.0) / (d as f64 + 1.0)).ln() + 1.0;
        (g, idf)
    }).collect()
}

fn idf2_weight(text: &str, idf: &HashMap<String, f64>) -> f64 {
    ngram_set(text).iter().map(|g| {
        let v = *idf.get(g.as_str()).unwrap_or(&1.0); v * v
    }).sum()
}

// ── line diff ────────────────────────────────────────────────────────────────

#[derive(Debug, Clone)]
struct Chunk {
    del_lines: Vec<usize>,
    ins_lines: Vec<String>,
    del_text:  String,
    ins_text:  String,
    idf2_score: f64,
    quad_bits:  u8,
    fwd: f64,
    bwd: f64,
}

impl Chunk {
    fn kind(&self) -> &'static str {
        match (self.del_lines.is_empty(), self.ins_lines.is_empty()) {
            (true, false)  => "純挿入",
            (false, true)  => "純削除",
            (false, false) => "置換",
            _ => "空",
        }
    }
    fn quad_label(&self) -> &'static str {
        match self.quad_bits { 0 => "00孤立", 1 => "01前向き", 2 => "10後ろ向き", 3 => "11両方★", _ => "?" }
    }
}

fn line_diff(buggy_lines: &[&str], gold_lines: &[&str], idf: &HashMap<String, f64>) -> Vec<Chunk> {
    let n = buggy_lines.len();
    let m = gold_lines.len();
    let mut dp = vec![vec![0u32; m + 1]; n + 1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            dp[i][j] = if buggy_lines[i] == gold_lines[j] {
                dp[i + 1][j + 1] + 1
            } else { dp[i + 1][j].max(dp[i][j + 1]) };
        }
    }
    let mut bi = 0; let mut gi = 0;
    let mut ops: Vec<(Option<usize>, Option<usize>)> = Vec::new();
    while bi < n || gi < m {
        if bi < n && gi < m && buggy_lines[bi] == gold_lines[gi] {
            ops.push((Some(bi), Some(gi))); bi += 1; gi += 1;
        } else if gi < m && (bi >= n || dp[bi][gi + 1] >= dp[bi + 1][gi]) {
            ops.push((None, Some(gi))); gi += 1;
        } else { ops.push((Some(bi), None)); bi += 1; }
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
            del_text, ins_text, idf2_score: score,
            quad_bits: 0, fwd: 0.0, bwd: 0.0,
        });
        del_text_acc.clear();
    };
    for (b, g) in &ops {
        match (b, g) {
            (Some(_), Some(_)) => flush(&mut del_acc, &mut ins_acc, &mut del_text_acc, &mut chunks, idf),
            (Some(bi), None)   => { del_acc.push(*bi); del_text_acc.push(buggy_lines[*bi].to_string()); }
            (None, Some(gi))   => ins_acc.push(gold_lines[*gi].to_string()),
            _ => {}
        }
    }
    flush(&mut del_acc, &mut ins_acc, &mut del_text_acc, &mut chunks, idf);
    chunks
}

fn apply_one(buggy_lines: &[&str], chunk: &Chunk) -> String {
    let del_set: BTreeSet<usize> = chunk.del_lines.iter().copied().collect();
    let pos = chunk.del_lines.first().copied().unwrap_or(buggy_lines.len());
    let mut out: Vec<String> = Vec::new();
    for (i, &line) in buggy_lines.iter().enumerate() {
        if i == pos { for s in &chunk.ins_lines { out.push(s.clone()); } }
        if !del_set.contains(&i) { out.push(line.to_string()); }
    }
    if pos >= buggy_lines.len() { for s in &chunk.ins_lines { out.push(s.clone()); } }
    out.join("\n")
}

// ── 4象限ラベル ──────────────────────────────────────────────────────────────

fn jaccard(a: &BTreeSet<String>, b: &BTreeSet<String>) -> f64 {
    let u = a.union(b).count() as f64;
    if u == 0.0 { 0.0 } else { a.intersection(b).count() as f64 / u }
}

fn assign_quadrants(chunks: &mut [Chunk], broken_grams: &BTreeSet<String>,
                    corpus_grams: &[BTreeSet<String>], idf: &HashMap<String, f64>) {
    let mut sims: Vec<(usize, f64)> = corpus_grams.iter().enumerate()
        .map(|(i, g)| (i, jaccard(broken_grams, g))).collect();
    sims.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    sims.truncate(TOP_K_BWD);
    let mut bwd_union: BTreeSet<String> = BTreeSet::new();
    for (i, _) in &sims { for t in &corpus_grams[*i] { bwd_union.insert(t.clone()); } }

    for c in chunks.iter_mut() {
        let ins_g = ngram_set(&c.ins_text);
        let del_g = ngram_set(&c.del_text);
        let delta: BTreeSet<String> = ins_g.difference(&del_g).cloned().collect();
        let fwd = if delta.is_empty() { 0.0 } else {
            delta.iter().filter(|g| idf.contains_key(g.as_str())).count() as f64 / delta.len() as f64
        };
        let bwd = if delta.is_empty() || bwd_union.is_empty() { 0.0 } else {
            delta.iter().filter(|g| bwd_union.contains(g.as_str())).count() as f64 / delta.len() as f64
        };
        let fwd_b = if fwd >= QUAD_THRESH { 1u8 } else { 0 };
        let bwd_b = if bwd >= QUAD_THRESH { 1u8 } else { 0 };
        c.fwd = fwd; c.bwd = bwd;
        c.quad_bits = (bwd_b << 1) | fwd_b;
    }
}

// ── Spearman 相関 (整数順位) ──────────────────────────────────────────────────

fn spearman(xs: &[f64], ys: &[f64]) -> f64 {
    let n = xs.len();
    if n < 2 { return 0.0; }
    let rank = |v: &[f64]| -> Vec<f64> {
        let mut idx: Vec<usize> = (0..v.len()).collect();
        idx.sort_by(|&a, &b| v[a].partial_cmp(&v[b]).unwrap_or(std::cmp::Ordering::Equal));
        let mut r = vec![0.0; v.len()];
        let mut i = 0;
        while i < idx.len() {
            let mut j = i;
            while j + 1 < idx.len() && (v[idx[j + 1]] - v[idx[i]]).abs() < 1e-12 { j += 1; }
            let avg = (i + j) as f64 / 2.0 + 1.0;
            for k in i..=j { r[idx[k]] = avg; }
            i = j + 1;
        }
        r
    };
    let rx = rank(xs); let ry = rank(ys);
    let mx = rx.iter().sum::<f64>() / n as f64;
    let my = ry.iter().sum::<f64>() / n as f64;
    let mut num = 0.0; let mut dx = 0.0; let mut dy = 0.0;
    for i in 0..n {
        num += (rx[i] - mx) * (ry[i] - my);
        dx  += (rx[i] - mx).powi(2);
        dy  += (ry[i] - my).powi(2);
    }
    if dx == 0.0 || dy == 0.0 { 0.0 } else { num / (dx * dy).sqrt() }
}

// ── メイン ────────────────────────────────────────────────────────────────────

fn main() {
    fs::create_dir_all(OUT_DIR).unwrap();

    println!("=== E108-OUT-START ===");
    println!("# E108: 入力特徴 ↔ 出力 (Δerr) 対応関係検証\n");

    let corpus_docs = load_corpus(CORPUS_DIR);
    let n_corpus = corpus_docs.len();
    let corpus_grams: Vec<BTreeSet<String>> = corpus_docs.iter().map(|t| ngram_set(t)).collect();
    let idf = build_idf(&corpus_grams, n_corpus);
    println!("corpus: {} ファイル  IDF gram数: {}\n", n_corpus, idf.len());

    // 全チャンクを集約して横断的に解析
    let mut all_idf2: Vec<f64> = Vec::new();
    let mut all_derr: Vec<f64> = Vec::new();
    let mut all_quad: Vec<u8>  = Vec::new();
    let mut all_kind: Vec<String> = Vec::new();

    let mut md = String::new();
    md.push_str("# E108: 入力特徴 ↔ 出力 (Δerr) 対応関係検証\n\n");
    md.push_str(&format!("corpus: {} ファイル  IDF gram数: {}\n\n", n_corpus, idf.len()));
    md.push_str("**Δerr = err(buggy) − err(buggy + chunk_i 単独適用)**  (大きいほど効果的)\n\n");

    for &name in FILES {
        let buggy_src = fs::read_to_string(format!("{DATASET}/{name}.rs")).unwrap_or_default();
        let gold_src  = fs::read_to_string(format!("{GOLD_DIR}/{name}.rs")).unwrap_or_default();
        let buggy_lines: Vec<&str> = buggy_src.lines().collect();
        let gold_lines:  Vec<&str> = gold_src.lines().collect();
        let mut chunks = line_diff(&buggy_lines, &gold_lines, &idf);
        let broken_grams = ngram_set(&buggy_src);
        assign_quadrants(&mut chunks, &broken_grams, &corpus_grams, &idf);

        let err_buggy = rustc_errors(&buggy_src);
        println!("## {name}  チャンク数={}  err(buggy)={}", chunks.len(), err_buggy);
        md.push_str(&format!("## {name}\n\nチャンク数={}  err(buggy)={}\n\n", chunks.len(), err_buggy));
        md.push_str("| # | IDF² | 種別 | 4象限 | fwd% | bwd% | err単独 | Δerr |\n");
        md.push_str("|---|------|------|------|------|------|---------|------|\n");

        let mut file_idf2: Vec<f64> = Vec::new();
        let mut file_derr: Vec<f64> = Vec::new();

        for (i, c) in chunks.iter().enumerate() {
            let src = apply_one(&buggy_lines, c);
            let err_after = rustc_errors(&src);
            let derr = (err_buggy - err_after) as f64;
            println!("  #{:2} IDF²={:>5}  {:>4}  {:9}  fwd={:.0}% bwd={:.0}%  err={:2}  Δ={:+.0}",
                i + 1, c.idf2_score as i64, c.kind(), c.quad_label(),
                c.fwd*100.0, c.bwd*100.0, err_after, derr);
            md.push_str(&format!("| {} | {} | {} | {} | {:.0} | {:.0} | {} | {:+.0} |\n",
                i+1, c.idf2_score as i64, c.kind(), c.quad_label(),
                c.fwd*100.0, c.bwd*100.0, err_after, derr));
            file_idf2.push(c.idf2_score);
            file_derr.push(derr);
            all_idf2.push(c.idf2_score);
            all_derr.push(derr);
            all_quad.push(c.quad_bits);
            all_kind.push(c.kind().to_string());
        }
        let rho = spearman(&file_idf2, &file_derr);
        md.push_str(&format!("\n**ファイル内 Spearman ρ(IDF², Δerr) = {:.3}**\n\n", rho));
        println!("  Spearman ρ(IDF², Δerr) = {:.3}\n", rho);
    }

    // ── 横断集計 ──────────────────────────────────────────────────────────
    let n = all_idf2.len();
    let rho_all = spearman(&all_idf2, &all_derr);
    let n_useful = all_derr.iter().filter(|&&v| v > 0.0).count();
    let n_harm   = all_derr.iter().filter(|&&v| v < 0.0).count();
    let n_neut   = all_derr.iter().filter(|&&v| v == 0.0).count();

    md.push_str("## 横断集計\n\n");
    md.push_str(&format!("**全 {} チャンク Spearman ρ(IDF², Δerr) = {:.3}**\n\n", n, rho_all));
    md.push_str(&format!("- 役立つ Δerr>0 : {} ({:.1}%)\n", n_useful, 100.0*n_useful as f64/n as f64));
    md.push_str(&format!("- 中立  Δerr=0 : {} ({:.1}%)\n", n_neut, 100.0*n_neut as f64/n as f64));
    md.push_str(&format!("- 有害  Δerr<0 : {} ({:.1}%)\n\n", n_harm, 100.0*n_harm as f64/n as f64));

    println!("## 横断集計");
    println!("全 {} チャンク Spearman ρ(IDF², Δerr) = {:.3}", n, rho_all);
    println!("Δerr>0 (役立つ): {} ({:.1}%)", n_useful, 100.0*n_useful as f64/n as f64);
    println!("Δerr=0 (中立)  : {} ({:.1}%)", n_neut,   100.0*n_neut   as f64/n as f64);
    println!("Δerr<0 (有害)  : {} ({:.1}%)\n", n_harm, 100.0*n_harm as f64/n as f64);

    // 象限ごとの mean(Δerr) と陽性率
    md.push_str("### 4象限ごとの効果\n\n");
    md.push_str("| 象限 | n | mean(Δerr) | 陽性率 (Δerr>0) |\n");
    md.push_str("|------|---|-----------|------------------|\n");
    println!("4象限ごと:");
    for q in 0u8..4 {
        let label = match q { 0=>"00孤立", 1=>"01前向き", 2=>"10後ろ向き", 3=>"11両方★", _=>"?" };
        let idxs: Vec<usize> = (0..n).filter(|&i| all_quad[i] == q).collect();
        let nq = idxs.len();
        if nq == 0 {
            md.push_str(&format!("| {} | 0 | - | - |\n", label));
            continue;
        }
        let mean = idxs.iter().map(|&i| all_derr[i]).sum::<f64>() / nq as f64;
        let pos = idxs.iter().filter(|&&i| all_derr[i] > 0.0).count();
        let pos_rate = 100.0 * pos as f64 / nq as f64;
        md.push_str(&format!("| {} | {} | {:+.2} | {:.1}% ({}/{}) |\n", label, nq, mean, pos_rate, pos, nq));
        println!("  {}: n={} mean(Δerr)={:+.2} 陽性率={:.1}% ({}/{})",
            label, nq, mean, pos_rate, pos, nq);
    }

    // 種別 (純削除/純挿入/置換)
    md.push_str("\n### チャンク種別ごとの効果\n\n");
    md.push_str("| 種別 | n | mean(Δerr) | 陽性率 (Δerr>0) |\n");
    md.push_str("|------|---|-----------|------------------|\n");
    println!("\n種別ごと:");
    for kind in &["純挿入", "純削除", "置換"] {
        let idxs: Vec<usize> = (0..n).filter(|&i| all_kind[i] == *kind).collect();
        let nk = idxs.len();
        if nk == 0 {
            md.push_str(&format!("| {} | 0 | - | - |\n", kind));
            continue;
        }
        let mean = idxs.iter().map(|&i| all_derr[i]).sum::<f64>() / nk as f64;
        let pos = idxs.iter().filter(|&&i| all_derr[i] > 0.0).count();
        let pos_rate = 100.0 * pos as f64 / nk as f64;
        md.push_str(&format!("| {} | {} | {:+.2} | {:.1}% ({}/{}) |\n", kind, nk, mean, pos_rate, pos, nk));
        println!("  {}: n={} mean(Δerr)={:+.2} 陽性率={:.1}% ({}/{})",
            kind, nk, mean, pos_rate, pos, nk);
    }

    md.push_str("\n## 結論\n\n");
    md.push_str("Spearman ρ と象限別陽性率により、入力特徴がどの程度実出力 (Δerr) を予測しているかが定量化された。\n");
    md.push_str("ρ ≈ 0 なら IDF² は単独適用効果と無相関、|ρ| → 1 なら強い対応。\n");

    let result_path = format!("{OUT_DIR}/result.md");
    fs::write(&result_path, &md).unwrap();
    println!("\n=== 保存: {} ===", result_path);
    println!("=== E108-OUT-END ===");
}
