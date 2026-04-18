/// E109: 保存則の導入 — 挿入と削除のペアリング
///
/// E108 の発見:
///   - 純削除 7 件すべて陽性率 0%, mean Δerr = -1.57 (単独だと有害)
///   - 純挿入 3 件すべて陽性率 0%, mean Δerr =  0.00 (単独だと無効)
///   - 置換 23 件で陽性率 30.4%
/// → 削除と挿入は別々に存在する限り、入力特徴は出力を予測しない
///
/// 仮説: line-diff の context-match で同位置の (del, ins) ペアが
/// 物理的に分割されているだけで、本来は不可分の操作である。
///
/// 保存則:
///   ∀ 純削除チャンク d ∃ 純挿入チャンク i s.t. d, i は同一 atomic 操作
///   ペアリング規則: argmax_i Jaccard(ngram(d.del_text), ngram(i.ins_text))
///   閾値 PAIR_THRESH = 0.10 未満は孤立として残す
///
/// 検証:
///   1. ペアリング率 (元 33 → 何チャンクに圧縮?)
///   2. ペア後の単独 Δerr 再測 (E108 比較)
///   3. 4象限分布の変化
///   4. 保存量 |Δgram| = |ngram(ins) ⊕ ngram(del)| の総和

use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::path::Path;
use std::process::Command;

const DATASET:    &str = "artifacts/bitrag/experiment-38/rust_ui_dataset";
const GOLD_DIR:   &str = "artifacts/bitrag/experiment-59/gold";
const CORPUS_DIR: &str = "artifacts/bitrag/experiment-36/github_corpus";
const OUT_DIR:    &str = "artifacts/bitrag/experiment-109/results";
const TMP_RS:     &str = "/tmp/e109_probe.rs";

const FILES: &[&str] = &[
    "type-ascription", "type-check-defaults", "type-unsatisfiable",
    "typeid-consistency", "verbose",
];

const TOP_K_BWD:    usize = 10;
const QUAD_THRESH:  f64   = 0.30;
const PAIR_THRESH:  f64   = 0.05;
const PAIR_LINE_DIST: usize = 5;

// ── 共通ユーティリティ (E108 と同等) ──────────────────────────────────────────

fn rustc_errors(src: &str) -> i32 {
    fs::write(TMP_RS, src).unwrap();
    let out = Command::new("rustc")
        .args(["--edition=2021", "--error-format=short", TMP_RS])
        .output().expect("rustc");
    let stderr = String::from_utf8_lossy(&out.stderr).to_string();
    stderr.lines().find_map(|l| {
        l.strip_prefix("error: aborting due to ")
            .and_then(|r| r.split_whitespace().next())
            .and_then(|t| t.parse::<i32>().ok())
    }).unwrap_or_else(|| stderr.lines().filter(|l| l.starts_with("error[")).count() as i32)
}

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
        let idf = ((n_docs as f64 + 1.0) / (d as f64 + 1.0)).ln() + 1.0; (g, idf)
    }).collect()
}

fn idf2_weight(text: &str, idf: &HashMap<String, f64>) -> f64 {
    ngram_set(text).iter().map(|g| {
        let v = *idf.get(g.as_str()).unwrap_or(&1.0); v * v
    }).sum()
}

fn jaccard(a: &BTreeSet<String>, b: &BTreeSet<String>) -> f64 {
    let u = a.union(b).count() as f64;
    if u == 0.0 { 0.0 } else { a.intersection(b).count() as f64 / u }
}

#[derive(Debug, Clone)]
struct Chunk {
    del_lines: Vec<usize>,
    ins_lines: Vec<String>,
    del_text:  String,
    ins_text:  String,
    idf2_score: f64,
    quad_bits:  u8,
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
        match self.quad_bits { 0=>"00", 1=>"01", 2=>"10", 3=>"11", _=>"?" }
    }
    /// 保存量: |ngram(ins) ⊕ ngram(del)| (対称差; 小さいほど保存的)
    fn delta_gram_size(&self) -> usize {
        let i = ngram_set(&self.ins_text);
        let d = ngram_set(&self.del_text);
        i.symmetric_difference(&d).count()
    }
}

fn line_diff(buggy_lines: &[&str], gold_lines: &[&str], idf: &HashMap<String, f64>) -> Vec<Chunk> {
    let n = buggy_lines.len(); let m = gold_lines.len();
    let mut dp = vec![vec![0u32; m + 1]; n + 1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            dp[i][j] = if buggy_lines[i] == gold_lines[j] { dp[i+1][j+1] + 1 }
                       else { dp[i+1][j].max(dp[i][j+1]) };
        }
    }
    let mut bi = 0; let mut gi = 0;
    let mut ops: Vec<(Option<usize>, Option<usize>)> = Vec::new();
    while bi < n || gi < m {
        if bi < n && gi < m && buggy_lines[bi] == gold_lines[gi] {
            ops.push((Some(bi), Some(gi))); bi += 1; gi += 1;
        } else if gi < m && (bi >= n || dp[bi][gi+1] >= dp[bi+1][gi]) {
            ops.push((None, Some(gi))); gi += 1;
        } else { ops.push((Some(bi), None)); bi += 1; }
    }
    let mut chunks: Vec<Chunk> = Vec::new();
    let mut da: Vec<usize> = Vec::new();
    let mut ia: Vec<String> = Vec::new();
    let mut dt: Vec<String> = Vec::new();
    let flush = |da: &mut Vec<usize>, ia: &mut Vec<String>, dt: &mut Vec<String>,
                 chunks: &mut Vec<Chunk>, idf: &HashMap<String, f64>| {
        if da.is_empty() && ia.is_empty() { return; }
        let it = ia.join("\n"); let dx = dt.join("\n");
        let s = idf2_weight(&it, idf);
        chunks.push(Chunk {
            del_lines: da.drain(..).collect(),
            ins_lines: ia.drain(..).collect(),
            del_text: dx, ins_text: it, idf2_score: s,
            quad_bits: 0,
        });
        dt.clear();
    };
    for (b, g) in &ops {
        match (b, g) {
            (Some(_), Some(_)) => flush(&mut da, &mut ia, &mut dt, &mut chunks, idf),
            (Some(bi), None)   => { da.push(*bi); dt.push(buggy_lines[*bi].to_string()); }
            (None, Some(gi))   => ia.push(gold_lines[*gi].to_string()),
            _ => {}
        }
    }
    flush(&mut da, &mut ia, &mut dt, &mut chunks, idf);
    chunks
}

// ── 保存則ペアリング ──────────────────────────────────────────────────────────
//
// 戦略: 純削除チャンクごとに、未使用の純挿入チャンクから
//   Jaccard(ngram(del_text), ngram(ins_text)) 最大のものを選ぶ。
// 閾値以上ならペア化、未満なら孤立 (元のまま残す)。
fn pair_conservation(chunks: Vec<Chunk>, idf: &HashMap<String, f64>) -> (Vec<Chunk>, usize) {
    let n = chunks.len();
    let mut is_pure_del = vec![false; n];
    let mut is_pure_ins = vec![false; n];
    for (i, c) in chunks.iter().enumerate() {
        if !c.del_lines.is_empty() && c.ins_lines.is_empty() { is_pure_del[i] = true; }
        if c.del_lines.is_empty() && !c.ins_lines.is_empty() { is_pure_ins[i] = true; }
    }
    let del_grams: Vec<BTreeSet<String>> = chunks.iter().map(|c| ngram_set(&c.del_text)).collect();
    let ins_grams: Vec<BTreeSet<String>> = chunks.iter().map(|c| ngram_set(&c.ins_text)).collect();

    // ins_chunk の代表行位置を取得
    let ins_pos: Vec<usize> = chunks.iter().enumerate().map(|(idx, c)| {
        // 純挿入の場合、隣接 chunk から推定 (前 chunk の最終 del 行 + 1)
        if c.del_lines.is_empty() {
            // 探索: idx より前の最後の del を持つ chunk
            let mut p = 0usize;
            for k in (0..idx).rev() {
                if let Some(&last) = chunks[k].del_lines.last() { p = last + 1; break; }
            }
            p
        } else {
            *c.del_lines.first().unwrap()
        }
    }).collect();

    let mut used = vec![false; n];
    let mut pairs: Vec<(usize, usize)> = Vec::new();
    // 戦略 1: gram Jaccard
    for i in 0..n {
        if !is_pure_del[i] || used[i] { continue; }
        let mut best_j: Option<usize> = None;
        let mut best_s = 0.0f64;
        for j in 0..n {
            if !is_pure_ins[j] || used[j] { continue; }
            let s = jaccard(&del_grams[i], &ins_grams[j]);
            if s > best_s { best_s = s; best_j = Some(j); }
        }
        if let Some(j) = best_j {
            if best_s >= PAIR_THRESH {
                used[i] = true; used[j] = true;
                pairs.push((i, j));
            }
        }
    }
    // 戦略 2: 位置距離 (PAIR_LINE_DIST 行以内)
    for i in 0..n {
        if !is_pure_del[i] || used[i] { continue; }
        let pi = ins_pos[i];
        let mut best_j: Option<usize> = None;
        let mut best_d: usize = usize::MAX;
        for j in 0..n {
            if !is_pure_ins[j] || used[j] { continue; }
            let pj = ins_pos[j];
            let d = if pi > pj { pi - pj } else { pj - pi };
            if d < best_d { best_d = d; best_j = Some(j); }
        }
        if let Some(j) = best_j {
            if best_d <= PAIR_LINE_DIST {
                used[i] = true; used[j] = true;
                pairs.push((i, j));
            }
        }
    }

    let mut out: Vec<Chunk> = Vec::new();
    let mut accounted = vec![false; n];
    for (i, j) in &pairs {
        let ci = &chunks[*i]; let cj = &chunks[*j];
        let mut del_lines = ci.del_lines.clone();
        del_lines.extend(cj.del_lines.iter().copied());
        del_lines.sort(); del_lines.dedup();
        let mut ins_lines = ci.ins_lines.clone();
        ins_lines.extend(cj.ins_lines.iter().cloned());
        let del_text = del_lines.iter().map(|_| ci.del_text.clone()).next().unwrap_or_default();
        // del_text は元の純削除チャンクのまま (行内容は ci.del_text)
        let del_text_real = ci.del_text.clone();
        let ins_text_real = cj.ins_text.clone();
        let merged_ins = ins_lines.join("\n");
        let merged_del = if del_text.is_empty() { del_text_real.clone() } else { del_text_real };
        let idf2 = idf2_weight(&ins_text_real, idf);
        out.push(Chunk {
            del_lines, ins_lines, del_text: merged_del, ins_text: merged_ins,
            idf2_score: idf2, quad_bits: 0,
        });
        accounted[*i] = true; accounted[*j] = true;
    }
    for k in 0..n {
        if !accounted[k] { out.push(chunks[k].clone()); }
    }
    (out, pairs.len())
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
        let ig = ngram_set(&c.ins_text); let dg = ngram_set(&c.del_text);
        let delta: BTreeSet<String> = ig.difference(&dg).cloned().collect();
        let fwd = if delta.is_empty() { 0.0 } else {
            delta.iter().filter(|g| idf.contains_key(g.as_str())).count() as f64 / delta.len() as f64
        };
        let bwd = if delta.is_empty() || bwd_union.is_empty() { 0.0 } else {
            delta.iter().filter(|g| bwd_union.contains(g.as_str())).count() as f64 / delta.len() as f64
        };
        let fb = if fwd >= QUAD_THRESH { 1u8 } else { 0 };
        let bb = if bwd >= QUAD_THRESH { 1u8 } else { 0 };
        c.quad_bits = (bb << 1) | fb;
    }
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
            while j+1 < idx.len() && (v[idx[j+1]] - v[idx[i]]).abs() < 1e-12 { j += 1; }
            let avg = (i + j) as f64 / 2.0 + 1.0;
            for k in i..=j { r[idx[k]] = avg; }
            i = j + 1;
        }
        r
    };
    let rx = rank(xs); let ry = rank(ys);
    let mx = rx.iter().sum::<f64>() / n as f64;
    let my = ry.iter().sum::<f64>() / n as f64;
    let mut num=0.0; let mut dx=0.0; let mut dy=0.0;
    for i in 0..n {
        num += (rx[i]-mx)*(ry[i]-my);
        dx += (rx[i]-mx).powi(2); dy += (ry[i]-my).powi(2);
    }
    if dx == 0.0 || dy == 0.0 { 0.0 } else { num / (dx*dy).sqrt() }
}

// ── メイン ────────────────────────────────────────────────────────────────────

fn main() {
    fs::create_dir_all(OUT_DIR).unwrap();
    println!("=== E109-OUT-START ===");
    println!("# E109: 保存則 (削除↔挿入ペアリング) の導入\n");

    let corpus_docs = load_corpus(CORPUS_DIR);
    let n_corpus = corpus_docs.len();
    let corpus_grams: Vec<BTreeSet<String>> = corpus_docs.iter().map(|t| ngram_set(t)).collect();
    let idf = build_idf(&corpus_grams, n_corpus);
    println!("corpus: {} ファイル  IDF gram数: {}\n", n_corpus, idf.len());

    let mut md = String::new();
    md.push_str("# E109: 保存則 (削除↔挿入ペアリング) の導入\n\n");
    md.push_str(&format!("corpus: {} ファイル  IDF gram数: {}\n\n", n_corpus, idf.len()));
    md.push_str(&format!("**ペアリング規則**: argmax_j Jaccard(ngram(del_i), ngram(ins_j)), 閾値 {}\n\n", PAIR_THRESH));

    let mut all_idf2_be: Vec<f64> = Vec::new();
    let mut all_derr_be: Vec<f64> = Vec::new();
    let mut all_idf2_af: Vec<f64> = Vec::new();
    let mut all_derr_af: Vec<f64> = Vec::new();
    let mut all_quad_af: Vec<u8>  = Vec::new();
    let mut all_kind_af: Vec<String> = Vec::new();
    let mut total_before = 0usize;
    let mut total_after  = 0usize;
    let mut total_pairs  = 0usize;
    let mut conserv_before = 0usize;
    let mut conserv_after  = 0usize;

    for &name in FILES {
        let buggy_src = fs::read_to_string(format!("{DATASET}/{name}.rs")).unwrap_or_default();
        let gold_src  = fs::read_to_string(format!("{GOLD_DIR}/{name}.rs")).unwrap_or_default();
        let buggy_lines: Vec<&str> = buggy_src.lines().collect();
        let gold_lines:  Vec<&str> = gold_src.lines().collect();
        let mut chunks_be = line_diff(&buggy_lines, &gold_lines, &idf);
        let broken_grams = ngram_set(&buggy_src);
        assign_quadrants(&mut chunks_be, &broken_grams, &corpus_grams, &idf);
        let err_buggy = rustc_errors(&buggy_src);

        let n_be = chunks_be.len();
        let conserv_b: usize = chunks_be.iter().map(|c| c.delta_gram_size()).sum();

        // 保存則ペアリング
        let (mut chunks_af, npairs) = pair_conservation(chunks_be.clone(), &idf);
        assign_quadrants(&mut chunks_af, &broken_grams, &corpus_grams, &idf);
        let n_af = chunks_af.len();
        let conserv_a: usize = chunks_af.iter().map(|c| c.delta_gram_size()).sum();

        total_before += n_be; total_after += n_af; total_pairs += npairs;
        conserv_before += conserv_b; conserv_after += conserv_a;

        println!("## {}  チャンク {} → {} (ペア {})  保存量Σ |Δgram|: {} → {}",
            name, n_be, n_af, npairs, conserv_b, conserv_a);
        md.push_str(&format!("## {name}\n\n"));
        md.push_str(&format!("チャンク数: {} → {} (ペア化 {} 組)  保存量Σ|Δgram|: {} → {}  err(buggy)={}\n\n",
            n_be, n_af, npairs, conserv_b, conserv_a, err_buggy));

        // before の Δerr (E108 と同じ — 比較用)
        for c in &chunks_be {
            let src = apply_one(&buggy_lines, c);
            let de = (err_buggy - rustc_errors(&src)) as f64;
            all_idf2_be.push(c.idf2_score); all_derr_be.push(de);
        }

        // after の Δerr 単独適用測定
        md.push_str("**ペア後の単独適用 Δerr:**\n\n");
        md.push_str("| # | IDF² | 種別 | 4象限 | err単独 | Δerr |\n");
        md.push_str("|---|------|------|------|---------|------|\n");
        for (i, c) in chunks_af.iter().enumerate() {
            let src = apply_one(&buggy_lines, c);
            let ea  = rustc_errors(&src);
            let de  = (err_buggy - ea) as f64;
            md.push_str(&format!("| {} | {} | {} | {} | {} | {:+.0} |\n",
                i+1, c.idf2_score as i64, c.kind(), c.quad_label(), ea, de));
            all_idf2_af.push(c.idf2_score); all_derr_af.push(de);
            all_quad_af.push(c.quad_bits); all_kind_af.push(c.kind().to_string());
        }
        md.push_str("\n");
    }

    // ── 横断集計 ──────────────────────────────────────────────────────────
    let n_be = all_idf2_be.len(); let n_af = all_idf2_af.len();
    let rho_be = spearman(&all_idf2_be, &all_derr_be);
    let rho_af = spearman(&all_idf2_af, &all_derr_af);
    let pos_be = all_derr_be.iter().filter(|&&v| v > 0.0).count();
    let pos_af = all_derr_af.iter().filter(|&&v| v > 0.0).count();
    let neg_be = all_derr_be.iter().filter(|&&v| v < 0.0).count();
    let neg_af = all_derr_af.iter().filter(|&&v| v < 0.0).count();

    println!("\n## 全体総括");
    println!("| 指標 | E108 (保存則なし) | E109 (保存則あり) |");
    println!("|------|------------------|------------------|");
    println!("| チャンク数  | {} | {} (ペア {} 組)|", total_before, total_after, total_pairs);
    println!("| Σ|Δgram|    | {} | {} |", conserv_before, conserv_after);
    println!("| Spearman ρ  | {:.3} | {:.3} |", rho_be, rho_af);
    println!("| Δerr>0 陽性 | {}/{} ({:.1}%) | {}/{} ({:.1}%) |",
        pos_be, n_be, 100.0*pos_be as f64/n_be as f64,
        pos_af, n_af, 100.0*pos_af as f64/n_af as f64);
    println!("| Δerr<0 有害 | {}/{} ({:.1}%) | {}/{} ({:.1}%) |",
        neg_be, n_be, 100.0*neg_be as f64/n_be as f64,
        neg_af, n_af, 100.0*neg_af as f64/n_af as f64);

    md.push_str("## 全体総括 — E108 vs E109\n\n");
    md.push_str("| 指標 | E108 (保存則なし) | E109 (保存則あり) |\n");
    md.push_str("|------|-------------------|--------------------|\n");
    md.push_str(&format!("| チャンク総数 | {} | {} (ペア化 {} 組) |\n", total_before, total_after, total_pairs));
    md.push_str(&format!("| 保存量 Σ\\|Δgram\\| | {} | {} |\n", conserv_before, conserv_after));
    md.push_str(&format!("| Spearman ρ(IDF², Δerr) | {:.3} | {:.3} |\n", rho_be, rho_af));
    md.push_str(&format!("| Δerr>0 (役立つ) | {}/{} ({:.1}%) | {}/{} ({:.1}%) |\n",
        pos_be, n_be, 100.0*pos_be as f64/n_be as f64,
        pos_af, n_af, 100.0*pos_af as f64/n_af as f64));
    md.push_str(&format!("| Δerr<0 (有害) | {}/{} ({:.1}%) | {}/{} ({:.1}%) |\n\n",
        neg_be, n_be, 100.0*neg_be as f64/n_be as f64,
        neg_af, n_af, 100.0*neg_af as f64/n_af as f64));

    // 種別別 (E109)
    md.push_str("### E109 種別ごとの効果\n\n");
    md.push_str("| 種別 | n | mean(Δerr) | 陽性率 |\n");
    md.push_str("|------|---|-----------|--------|\n");
    println!("\n## E109 種別:");
    for kind in &["純挿入", "純削除", "置換"] {
        let idxs: Vec<usize> = (0..n_af).filter(|&i| all_kind_af[i] == *kind).collect();
        if idxs.is_empty() {
            md.push_str(&format!("| {} | 0 | - | - |\n", kind));
            println!("  {}: 0 件 (ペアリングで吸収)", kind);
            continue;
        }
        let mean = idxs.iter().map(|&i| all_derr_af[i]).sum::<f64>() / idxs.len() as f64;
        let pos = idxs.iter().filter(|&&i| all_derr_af[i] > 0.0).count();
        md.push_str(&format!("| {} | {} | {:+.2} | {:.1}% ({}/{}) |\n",
            kind, idxs.len(), mean, 100.0*pos as f64/idxs.len() as f64, pos, idxs.len()));
        println!("  {}: n={} mean Δerr={:+.2} 陽性率={:.1}%",
            kind, idxs.len(), mean, 100.0*pos as f64/idxs.len() as f64);
    }

    md.push_str("\n### E109 4象限ごとの効果\n\n");
    md.push_str("| 象限 | n | mean(Δerr) | 陽性率 |\n");
    md.push_str("|------|---|-----------|--------|\n");
    println!("\n## E109 象限:");
    for q in 0u8..4 {
        let label = match q { 0=>"00孤立", 1=>"01前向き", 2=>"10後ろ向き", 3=>"11両方★", _=>"?" };
        let idxs: Vec<usize> = (0..n_af).filter(|&i| all_quad_af[i] == q).collect();
        if idxs.is_empty() { md.push_str(&format!("| {} | 0 | - | - |\n", label)); continue; }
        let mean = idxs.iter().map(|&i| all_derr_af[i]).sum::<f64>() / idxs.len() as f64;
        let pos = idxs.iter().filter(|&&i| all_derr_af[i] > 0.0).count();
        md.push_str(&format!("| {} | {} | {:+.2} | {:.1}% ({}/{}) |\n",
            label, idxs.len(), mean, 100.0*pos as f64/idxs.len() as f64, pos, idxs.len()));
        println!("  {}: n={} mean Δerr={:+.2} 陽性率={:.1}%",
            label, idxs.len(), mean, 100.0*pos as f64/idxs.len() as f64);
    }

    let result_path = format!("{OUT_DIR}/result.md");
    fs::write(&result_path, &md).unwrap();
    println!("\n=== 保存: {} ===", result_path);
    println!("=== E109-OUT-END ===");
}
