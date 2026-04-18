/// E110: グローバル保存則 — 探索範囲を 3 段階に拡大
///
/// E109 で「隣接ペア (ファイル内)」では保存則が触発されなかった (0/0)。
/// 探索範囲を順次拡大して保存則の所在を探す:
///
///   レベル 1: ファイル内 (E109 で実施済 — 0 ペア)
///   レベル 2: クロスファイル — 5 ファイル間で純削除 ↔ 純挿入を全候補マッチ
///   レベル 3: コーパス全体 — 35 ファイルの corpus 文書とも比較
///
/// レベル 2 での評価:
///   - 全ファイル横断で 純削除 7件 × 純挿入 3件 の二部マッチング (greedy max-Jaccard)
///   - ペア化された (d, i) について「削除された gram 集合が、別ファイルで
///     挿入される」現象が成立するか
///
/// レベル 3 での評価:
///   - 各 純チャンクについて corpus 35 文書から max-Jaccard 文書を探す
///   - 純削除の echo: 削除された gram は corpus でどれだけ既知か (=普遍的か)
///   - 純挿入の echo: 挿入される gram は corpus でどれだけ既知か (=既存パターンか)
///
/// 大域保存則の検証 (おまけ):
///   D = ⋃_i ngram(del_i),  I = ⋃_i ngram(ins_i)
///   gold_grams - buggy_grams ⊆ I  かつ  buggy_grams - gold_grams ⊆ D が成立するか

use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::path::Path;

const DATASET:    &str = "artifacts/bitrag/experiment-38/rust_ui_dataset";
const GOLD_DIR:   &str = "artifacts/bitrag/experiment-59/gold";
const CORPUS_DIR: &str = "artifacts/bitrag/experiment-36/github_corpus";
const OUT_DIR:    &str = "artifacts/bitrag/experiment-110/results";

const FILES: &[&str] = &[
    "type-ascription", "type-check-defaults", "type-unsatisfiable",
    "typeid-consistency", "verbose",
];

// ── ngram / corpus / IDF ──────────────────────────────────────────────────────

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

fn load_corpus(dir: &str) -> Vec<(String, String)> {
    let mut docs = Vec::new();
    fn walk(p: &Path, out: &mut Vec<(String, String)>) {
        if p.is_dir() {
            let mut es: Vec<_> = fs::read_dir(p).unwrap().filter_map(|e| e.ok()).collect();
            es.sort_by_key(|e| e.path());
            for e in es { walk(&e.path(), out); }
        } else if p.extension().map_or(false, |x| x == "rs") {
            if let Ok(t) = fs::read_to_string(p) {
                let name = p.file_name().unwrap().to_string_lossy().to_string();
                out.push((name, t));
            }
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

fn jaccard(a: &BTreeSet<String>, b: &BTreeSet<String>) -> f64 {
    let u = a.union(b).count() as f64;
    if u == 0.0 { 0.0 } else { a.intersection(b).count() as f64 / u }
}

fn known_rate(g: &BTreeSet<String>, idf: &HashMap<String, f64>) -> f64 {
    if g.is_empty() { return 0.0; }
    g.iter().filter(|t| idf.contains_key(t.as_str())).count() as f64 / g.len() as f64
}

// ── line-diff (E109 と同等) ──────────────────────────────────────────────────

#[derive(Debug, Clone)]
struct Chunk {
    file:      String,
    idx:       usize,
    del_text:  String,
    ins_text:  String,
}
impl Chunk {
    fn kind(&self) -> &'static str {
        match (self.del_text.is_empty(), self.ins_text.is_empty()) {
            (true, false)  => "純挿入",
            (false, true)  => "純削除",
            (false, false) => "置換",
            _ => "空",
        }
    }
}

fn line_diff(file: &str, buggy_lines: &[&str], gold_lines: &[&str]) -> Vec<Chunk> {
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
    let mut da: Vec<String> = Vec::new();
    let mut ia: Vec<String> = Vec::new();
    let flush = |da: &mut Vec<String>, ia: &mut Vec<String>, chunks: &mut Vec<Chunk>, file: &str| {
        if da.is_empty() && ia.is_empty() { return; }
        let idx = chunks.len();
        chunks.push(Chunk {
            file: file.to_string(), idx,
            del_text: da.join("\n"), ins_text: ia.join("\n"),
        });
        da.clear(); ia.clear();
    };
    for (b, g) in &ops {
        match (b, g) {
            (Some(_), Some(_)) => flush(&mut da, &mut ia, &mut chunks, file),
            (Some(bi), None)   => da.push(buggy_lines[*bi].to_string()),
            (None, Some(gi))   => ia.push(gold_lines[*gi].to_string()),
            _ => {}
        }
    }
    flush(&mut da, &mut ia, &mut chunks, file);
    chunks
}

// ── メイン ────────────────────────────────────────────────────────────────────

fn main() {
    fs::create_dir_all(OUT_DIR).unwrap();
    println!("=== E110-OUT-START ===");
    println!("# E110: グローバル保存則 (3 段階探索)\n");

    let corpus_docs = load_corpus(CORPUS_DIR);
    let n_corpus = corpus_docs.len();
    let corpus_grams: Vec<BTreeSet<String>> =
        corpus_docs.iter().map(|(_, t)| ngram_set(t)).collect();
    let idf = build_idf(&corpus_grams, n_corpus);
    println!("corpus: {} ファイル  IDF gram数: {}\n", n_corpus, idf.len());

    // 全ファイルの全チャンクを収集
    let mut all_chunks: Vec<Chunk> = Vec::new();
    let mut file_grams_buggy: HashMap<String, BTreeSet<String>> = HashMap::new();
    let mut file_grams_gold:  HashMap<String, BTreeSet<String>> = HashMap::new();
    for &name in FILES {
        let buggy = fs::read_to_string(format!("{DATASET}/{name}.rs")).unwrap_or_default();
        let gold  = fs::read_to_string(format!("{GOLD_DIR}/{name}.rs")).unwrap_or_default();
        file_grams_buggy.insert(name.to_string(), ngram_set(&buggy));
        file_grams_gold.insert(name.to_string(), ngram_set(&gold));
        let bl: Vec<&str> = buggy.lines().collect();
        let gl: Vec<&str> = gold.lines().collect();
        let cs = line_diff(name, &bl, &gl);
        all_chunks.extend(cs);
    }

    // 純削除 / 純挿入 を抽出
    let pure_dels: Vec<&Chunk> = all_chunks.iter()
        .filter(|c| !c.del_text.is_empty() && c.ins_text.is_empty()).collect();
    let pure_inss: Vec<&Chunk> = all_chunks.iter()
        .filter(|c| c.del_text.is_empty() && !c.ins_text.is_empty()).collect();

    println!("純削除チャンク: {} 件 (全ファイル横断)", pure_dels.len());
    println!("純挿入チャンク: {} 件 (全ファイル横断)\n", pure_inss.len());

    let mut md = String::new();
    md.push_str("# E110: グローバル保存則 (3 段階探索)\n\n");
    md.push_str(&format!("corpus: {} ファイル  IDF gram数: {}\n\n", n_corpus, idf.len()));
    md.push_str(&format!("**純削除**: {} 件 (全ファイル横断)  **純挿入**: {} 件\n\n",
        pure_dels.len(), pure_inss.len()));

    // ────────────────────────────────────────────────────────────────────
    // レベル 2: クロスファイル二部マッチング
    // ────────────────────────────────────────────────────────────────────
    md.push_str("## レベル 2: クロスファイル二部マッチング (純削除 × 純挿入)\n\n");
    println!("## レベル 2: クロスファイル二部マッチング");

    let del_grams: Vec<BTreeSet<String>> = pure_dels.iter().map(|c| ngram_set(&c.del_text)).collect();
    let ins_grams: Vec<BTreeSet<String>> = pure_inss.iter().map(|c| ngram_set(&c.ins_text)).collect();

    md.push_str("**Jaccard 行列 (行=純削除, 列=純挿入):**\n\n");
    md.push_str("| del\\ins |");
    for (j, ic) in pure_inss.iter().enumerate() {
        md.push_str(&format!(" #{}({}) |", j+1, ic.file));
    }
    md.push_str("\n|---|");
    for _ in 0..pure_inss.len() { md.push_str("---|"); }
    md.push_str("\n");
    print!("       ");
    for (j, ic) in pure_inss.iter().enumerate() {
        print!(" #{:>2}({:>10}.{}) ", j+1, &ic.file[..ic.file.len().min(10)], ic.idx);
    }
    println!();
    for (i, dc) in pure_dels.iter().enumerate() {
        md.push_str(&format!("| #{}({}.{}) |", i+1, dc.file, dc.idx));
        print!("d#{:>2}({:>10}.{})", i+1, &dc.file[..dc.file.len().min(10)], dc.idx);
        for j in 0..pure_inss.len() {
            let s = jaccard(&del_grams[i], &ins_grams[j]);
            md.push_str(&format!(" {:.3} |", s));
            print!("  {:.3}", s);
        }
        md.push_str("\n"); println!();
    }

    // greedy max matching
    let mut used_d = vec![false; pure_dels.len()];
    let mut used_i = vec![false; pure_inss.len()];
    let mut all_pairs: Vec<(usize, usize, f64)> = Vec::new();
    for i in 0..pure_dels.len() {
        for j in 0..pure_inss.len() {
            all_pairs.push((i, j, jaccard(&del_grams[i], &ins_grams[j])));
        }
    }
    all_pairs.sort_by(|a, b| b.2.partial_cmp(&a.2).unwrap_or(std::cmp::Ordering::Equal));
    let mut matches: Vec<(usize, usize, f64)> = Vec::new();
    for (i, j, s) in &all_pairs {
        if !used_d[*i] && !used_i[*j] && *s > 0.0 {
            used_d[*i] = true; used_i[*j] = true;
            matches.push((*i, *j, *s));
        }
    }
    md.push_str("\n**Greedy max マッチング (Jaccard > 0):**\n\n");
    md.push_str("| 削除 | 挿入 | Jaccard | 同一ファイル? |\n|---|---|---|---|\n");
    println!("\nマッチング結果:");
    for (i, j, s) in &matches {
        let d = pure_dels[*i]; let ic = pure_inss[*j];
        let same = if d.file == ic.file { "○ 同一" } else { "× 別ファイル" };
        md.push_str(&format!("| #{}({}.{}) | #{}({}.{}) | {:.3} | {} |\n",
            i+1, d.file, d.idx, j+1, ic.file, ic.idx, s, same));
        println!("  d#{} ({}.{}) ↔ i#{} ({}.{})  J={:.3}  {}",
            i+1, d.file, d.idx, j+1, ic.file, ic.idx, s, same);
    }

    // ────────────────────────────────────────────────────────────────────
    // レベル 3: コーパス全体 echo 探索
    // ────────────────────────────────────────────────────────────────────
    md.push_str("\n## レベル 3: コーパス 35 ファイル echo\n\n");
    println!("\n## レベル 3: コーパス echo");

    md.push_str("**純削除の echo (削除 gram が corpus でどれだけ既知か):**\n\n");
    md.push_str("| # | file | gram数 | known率 | 最良 corpus | maxJ |\n");
    md.push_str("|---|------|--------|---------|-------------|------|\n");
    println!("純削除の echo:");
    for (i, dc) in pure_dels.iter().enumerate() {
        let g = &del_grams[i];
        let kr = known_rate(g, &idf);
        let mut best_idx = 0; let mut best_s = 0.0f64;
        for (k, cg) in corpus_grams.iter().enumerate() {
            let s = jaccard(g, cg);
            if s > best_s { best_s = s; best_idx = k; }
        }
        md.push_str(&format!("| #{} | {}.{} | {} | {:.0}% | {} | {:.3} |\n",
            i+1, dc.file, dc.idx, g.len(), kr*100.0, corpus_docs[best_idx].0, best_s));
        println!("  d#{:>2} ({:>20}.{:>2}) gram={:>3} known={:.0}% best=({:>20}, J={:.3})",
            i+1, dc.file, dc.idx, g.len(), kr*100.0, corpus_docs[best_idx].0, best_s);
    }

    md.push_str("\n**純挿入の echo (挿入 gram が corpus でどれだけ既知か):**\n\n");
    md.push_str("| # | file | gram数 | known率 | 最良 corpus | maxJ |\n");
    md.push_str("|---|------|--------|---------|-------------|------|\n");
    println!("\n純挿入の echo:");
    for (i, ic) in pure_inss.iter().enumerate() {
        let g = &ins_grams[i];
        let kr = known_rate(g, &idf);
        let mut best_idx = 0; let mut best_s = 0.0f64;
        for (k, cg) in corpus_grams.iter().enumerate() {
            let s = jaccard(g, cg);
            if s > best_s { best_s = s; best_idx = k; }
        }
        md.push_str(&format!("| #{} | {}.{} | {} | {:.0}% | {} | {:.3} |\n",
            i+1, ic.file, ic.idx, g.len(), kr*100.0, corpus_docs[best_idx].0, best_s));
        println!("  i#{:>2} ({:>20}.{:>2}) gram={:>3} known={:.0}% best=({:>20}, J={:.3})",
            i+1, ic.file, ic.idx, g.len(), kr*100.0, corpus_docs[best_idx].0, best_s);
    }

    // ────────────────────────────────────────────────────────────────────
    // 大域保存則: gold - buggy ⊆ I, buggy - gold ⊆ D
    // ────────────────────────────────────────────────────────────────────
    md.push_str("\n## 大域保存則 (gold ↔ buggy の差分が D, I で被覆されるか)\n\n");
    md.push_str("- **D** = ⋃_i ngram(del_i),  **I** = ⋃_i ngram(ins_i)\n");
    md.push_str("- 必要: (gold − buggy) ⊆ I  かつ  (buggy − gold) ⊆ D\n\n");
    md.push_str("| ファイル | gold-buggy | 被覆 by I | buggy-gold | 被覆 by D |\n");
    md.push_str("|----------|------------|-----------|------------|-----------|\n");
    println!("\n## 大域保存則:");

    for &name in FILES {
        let buggy_g = file_grams_buggy.get(name).unwrap();
        let gold_g  = file_grams_gold.get(name).unwrap();
        let mut d_union: BTreeSet<String> = BTreeSet::new();
        let mut i_union: BTreeSet<String> = BTreeSet::new();
        for c in all_chunks.iter().filter(|c| c.file == name) {
            for g in ngram_set(&c.del_text) { d_union.insert(g); }
            for g in ngram_set(&c.ins_text) { i_union.insert(g); }
        }
        let new_in_gold:    BTreeSet<String> = gold_g.difference(buggy_g).cloned().collect();
        let removed_in_gold: BTreeSet<String> = buggy_g.difference(gold_g).cloned().collect();
        let cov_i = if new_in_gold.is_empty() { 100.0 }
            else { 100.0 * new_in_gold.intersection(&i_union).count() as f64 / new_in_gold.len() as f64 };
        let cov_d = if removed_in_gold.is_empty() { 100.0 }
            else { 100.0 * removed_in_gold.intersection(&d_union).count() as f64 / removed_in_gold.len() as f64 };
        md.push_str(&format!("| {} | {} | {:.0}% | {} | {:.0}% |\n",
            name, new_in_gold.len(), cov_i, removed_in_gold.len(), cov_d));
        println!("  {:>22}: |gold-buggy|={:>3} I被覆={:.0}%   |buggy-gold|={:>3} D被覆={:.0}%",
            name, new_in_gold.len(), cov_i, removed_in_gold.len(), cov_d);
    }

    md.push_str("\n## 結論\n\n");
    md.push_str("レベル 2 (クロスファイル) と レベル 3 (corpus echo) で\n");
    md.push_str("純削除/純挿入の gram がどこに対応するかを定量化した。\n");
    md.push_str("大域保存則は (gold − buggy) ⊆ I と (buggy − gold) ⊆ D の被覆率で評価。\n");

    let p = format!("{OUT_DIR}/result.md");
    fs::write(&p, &md).unwrap();
    println!("\n=== 保存: {} ===", p);
    println!("=== E110-OUT-END ===");
}
