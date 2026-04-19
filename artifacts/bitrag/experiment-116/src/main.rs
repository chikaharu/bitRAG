//! E116: E103 のトークン窓サイズと編集単位スイープ
//!
//! - NGRAM ∈ {1, 2, 4, 8, 16, 32, 64, 128, 256, 512, 1024} (2 の冪 11 値)
//! - 編集単位 ∈ { item (Use/Type/Fn), file (.rs 全体) }
//! - 6 サンプルクエリ × 11 NGRAM × 2 mode = 132 試行
//! - 各試行で greedy drop + rustc 通過判定
//!
//! E103 との違い:
//!   - NGRAM 固定 (=3) → 可変
//!   - 編集単位は item のみ → file 単位を追加 (.rs 1 個 = 1 snippet)

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const PASS_DIR:    &str = "artifacts/bitrag/dataset-rustc-ui/pass";
const RESULTS_DIR: &str = "artifacts/bitrag/experiment-116/results";
const NGRAMS: &[usize] = &[1, 2, 4, 8, 16, 32, 64, 128, 256, 512, 1024];
const TOP_K_USE:  usize = 6;
const TOP_K_TYPE: usize = 3;
const TOP_K_FN:   usize = 3;
const TOP_K_FILE: usize = 3;
const MAX_SYNTH_ITER: usize = 8;

const SAMPLE_QUERIES: &[(&str, &str)] = &[
    ("q1_main_empty",   "fn main pub fn"),
    ("q2_trait_self",   "trait A T fn main"),
    ("q3_use_std",      "use std use crate fn main"),
    ("q4_struct_field", "struct field pub fn main"),
    ("q5_enum_variant", "enum variant fn main"),
    ("q6_const_static", "const static fn main"),
];

// ── tokenizer (NGRAM 引数化) ────────────────────────────────────────────────

fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf29ce4_84222325;
    for &b in bytes { h ^= b as u64; h = h.wrapping_mul(0x100000001b3); }
    h
}
fn tokens_of(bytes: &[u8], ngram: usize) -> Vec<u64> {
    if bytes.len() < ngram { return Vec::new(); }
    let mut seen: BTreeSet<u64> = BTreeSet::new();
    for w in bytes.windows(ngram) { seen.insert(fnv1a64(w)); }
    seen.into_iter().collect()
}

// ── IDF² ──────────────────────────────────────────────────────────────────
struct IdfBuilder { df: HashMap<u64,u32>, n: u32 }
impl IdfBuilder {
    fn new() -> Self { Self { df: HashMap::new(), n: 0 } }
    fn add(&mut self, t: &[u64]) { self.n += 1; for &x in t { *self.df.entry(x).or_insert(0) += 1; } }
    fn finalize(&self) -> HashMap<u64,u64> {
        let mut m = HashMap::with_capacity(self.df.len());
        for (&t,&d) in &self.df {
            let r = (self.n / d.max(1)).max(1);
            let lg = r.ilog2().max(1) as u64;
            m.insert(t, lg*lg);
        }
        m
    }
}

// ── splitter (E103 と同等、Kind に File 追加) ────────────────────────────────
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum Kind { Use, Type, Fn, File }

#[derive(Clone)]
struct Snippet {
    kind: Kind,
    text: String,
    source: String,
    tokens: Vec<u64>,
    has_main: bool,
}

fn peek_word(bytes: &[u8], mut i: usize) -> String {
    while i < bytes.len() && (bytes[i] == b' ' || bytes[i] == b'\t' || bytes[i] == b'\n' || bytes[i] == b'\r') { i += 1; }
    let start = i;
    while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') { i += 1; }
    String::from_utf8_lossy(&bytes[start..i]).to_string()
}
fn detect_kind(bytes: &[u8], mut i: usize) -> Option<Kind> {
    loop {
        let w = peek_word(bytes, i);
        if w.is_empty() { return None; }
        match w.as_str() {
            "pub"|"unsafe"|"async"|"extern"|"default" => { i += w.len(); while i < bytes.len() && bytes[i].is_ascii_whitespace() { i += 1; } }
            "const" => {
                i += w.len(); while i < bytes.len() && bytes[i].is_ascii_whitespace() { i += 1; }
                let nxt = peek_word(bytes, i);
                if nxt == "fn" { return Some(Kind::Fn); }
                return Some(Kind::Type);
            }
            "use" => return Some(Kind::Use),
            "fn"  => return Some(Kind::Fn),
            "struct"|"enum"|"trait"|"type"|"impl"|"static"|"mod"|"union" => return Some(Kind::Type),
            _ => return None,
        }
    }
}

fn split_items(src: &str, source_path: &str, ngram: usize) -> Vec<Snippet> {
    let bytes = src.as_bytes();
    let mut items: Vec<Snippet> = Vec::new();
    let mut depth: i32 = 0;
    let mut start: Option<usize> = None;
    let mut start_kind: Option<Kind> = None;
    let mut in_lc = false; let mut in_bc: i32 = 0; let mut in_str = false;
    let mut i = 0usize;
    while i < bytes.len() {
        let c = bytes[i];
        if in_lc { if c == b'\n' { in_lc = false; } i += 1; continue; }
        if in_bc > 0 {
            if c == b'/' && i+1<bytes.len() && bytes[i+1]==b'*' { in_bc += 1; i += 2; continue; }
            if c == b'*' && i+1<bytes.len() && bytes[i+1]==b'/' { in_bc -= 1; i += 2; continue; }
            i += 1; continue;
        }
        if in_str {
            if c == b'\\' && i+1<bytes.len() { i += 2; continue; }
            if c == b'"' { in_str = false; }
            i += 1; continue;
        }
        if c == b'/' && i+1<bytes.len() && bytes[i+1]==b'/' { in_lc = true; i += 2; continue; }
        if c == b'/' && i+1<bytes.len() && bytes[i+1]==b'*' { in_bc = 1; i += 2; continue; }
        if c == b'"' { in_str = true; i += 1; continue; }
        if c == b'\'' {
            let mut j = i+1; let mut found = None;
            while j < bytes.len() && j < i+8 { if bytes[j]==b'\'' { found = Some(j); break; } if bytes[j]==b'\n' { break; } j += 1; }
            if let Some(eq) = found { i = eq+1; continue; } i += 1; continue;
        }
        if c == b'{' { depth += 1; i += 1; continue; }
        if c == b'}' {
            depth -= 1; i += 1;
            if depth <= 0 { depth = 0;
                if let (Some(s), Some(k)) = (start, start_kind) {
                    if k != Kind::Use { push_snippet(&mut items, k, &src[s..i], source_path, ngram); start = None; start_kind = None; }
                }
            } continue;
        }
        if c == b';' && depth == 0 {
            if let (Some(s), Some(k)) = (start, start_kind) {
                push_snippet(&mut items, k, &src[s..i+1], source_path, ngram); start = None; start_kind = None;
            } i += 1; continue;
        }
        if depth == 0 && start.is_none() {
            if c == b'#' {
                let mut j = i+1;
                if j<bytes.len() && bytes[j]==b'!' { j += 1; }
                if j<bytes.len() && bytes[j]==b'[' {
                    let mut bd = 1; j += 1;
                    while j<bytes.len() && bd>0 { match bytes[j] { b'[' => bd += 1, b']' => bd -= 1, _ => {} } j += 1; }
                    i = j; continue;
                }
            }
            if let Some(k) = detect_kind(bytes, i) { start = Some(i); start_kind = Some(k); }
        }
        i += 1;
    }
    items
}
fn push_snippet(items: &mut Vec<Snippet>, kind: Kind, text: &str, source: &str, ngram: usize) {
    let trimmed = text.trim();
    if trimmed.is_empty() { return; }
    let toks = tokens_of(trimmed.as_bytes(), ngram);
    let has_main = kind == Kind::Fn && (trimmed.contains("fn main(") || trimmed.contains("fn main ("));
    items.push(Snippet { kind, text: trimmed.to_string(), source: source.to_string(), tokens: toks, has_main });
}

// ── corpus loader (item + file 両方) ───────────────────────────────────────
fn clean(src: &str) -> String {
    src.lines().filter(|l| { let t = l.trim_start(); !t.starts_with("//~") && !t.starts_with("//@") })
        .collect::<Vec<_>>().join("\n")
}
fn load_corpus_item(ngram: usize) -> Vec<Snippet> {
    let mut all = Vec::new();
    let mut paths: Vec<PathBuf> = fs::read_dir(PASS_DIR).unwrap()
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("rs"))
        .collect();
    paths.sort();
    for p in &paths {
        let src = match fs::read_to_string(p) { Ok(s) => s, Err(_) => continue };
        let cleaned = clean(&src);
        all.extend(split_items(&cleaned, p.to_string_lossy().as_ref(), ngram));
    }
    all
}
fn load_corpus_file(ngram: usize) -> Vec<Snippet> {
    let mut all = Vec::new();
    let mut paths: Vec<PathBuf> = fs::read_dir(PASS_DIR).unwrap()
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("rs"))
        .collect();
    paths.sort();
    for p in &paths {
        let src = match fs::read_to_string(p) { Ok(s) => s, Err(_) => continue };
        let cleaned = clean(&src);
        let toks = tokens_of(cleaned.as_bytes(), ngram);
        let has_main = cleaned.contains("fn main(") || cleaned.contains("fn main (");
        all.push(Snippet { kind: Kind::File, text: cleaned, source: p.to_string_lossy().into(), tokens: toks, has_main });
    }
    all
}

// ── search ────────────────────────────────────────────────────────────────
fn score(qt: &BTreeSet<u64>, idf2: &HashMap<u64,u64>, s: &Snippet) -> u64 {
    let mut acc = 0u64;
    for t in &s.tokens { if qt.contains(t) { acc += idf2.get(t).copied().unwrap_or(0); } }
    acc
}
struct Hit<'a> { score: u64, density_x1k: u64, snip: &'a Snippet }

fn topk_item<'a>(query: &str, ngram: usize, idf2: &HashMap<u64,u64>, corpus: &'a [Snippet]) -> Vec<Hit<'a>> {
    let qt: BTreeSet<u64> = tokens_of(query.as_bytes(), ngram).into_iter().collect();
    let mut by: BTreeMap<Kind, Vec<Hit<'a>>> = BTreeMap::new();
    for k in [Kind::Use, Kind::Type, Kind::Fn] { by.insert(k, Vec::new()); }
    for s in corpus {
        let sc = score(&qt, idf2, s);
        if sc == 0 { continue; }
        let den = (s.tokens.len() as u64).max(1);
        let dens = sc.saturating_mul(1000) / den;
        if let Some(v) = by.get_mut(&s.kind) { v.push(Hit{ score: sc, density_x1k: dens, snip: s }); }
    }
    let mut out = Vec::new();
    for (k, mut v) in by {
        v.sort_by(|a,b| b.density_x1k.cmp(&a.density_x1k).then_with(|| a.snip.text.len().cmp(&b.snip.text.len())).then_with(|| b.score.cmp(&a.score)));
        let cap = match k { Kind::Use => TOP_K_USE, Kind::Type => TOP_K_TYPE, Kind::Fn => TOP_K_FN, _ => 0 };
        for h in v.into_iter().take(cap) { out.push(h); }
    }
    out
}
fn topk_file<'a>(query: &str, ngram: usize, idf2: &HashMap<u64,u64>, corpus: &'a [Snippet]) -> Vec<Hit<'a>> {
    let qt: BTreeSet<u64> = tokens_of(query.as_bytes(), ngram).into_iter().collect();
    let mut v: Vec<Hit<'a>> = Vec::new();
    for s in corpus {
        let sc = score(&qt, idf2, s);
        if sc == 0 { continue; }
        let den = (s.tokens.len() as u64).max(1);
        let dens = sc.saturating_mul(1000) / den;
        v.push(Hit{ score: sc, density_x1k: dens, snip: s });
    }
    v.sort_by(|a,b| b.density_x1k.cmp(&a.density_x1k).then_with(|| a.snip.text.len().cmp(&b.snip.text.len())));
    v.into_iter().take(TOP_K_FILE).collect()
}

// ── synthesize ────────────────────────────────────────────────────────────
fn synth_item(selected: &[&Snippet]) -> String {
    let mut uses: BTreeSet<String> = BTreeSet::new();
    let mut types: Vec<String> = Vec::new();
    let mut fns: Vec<String> = Vec::new();
    let mut seen: BTreeSet<String> = BTreeSet::new();
    let mut have_main = false;
    for s in selected {
        if !seen.insert(s.text.clone()) { continue; }
        match s.kind {
            Kind::Use => { uses.insert(s.text.clone()); }
            Kind::Type => types.push(s.text.clone()),
            Kind::Fn => { if s.has_main { if have_main { continue; } have_main = true; } fns.push(s.text.clone()); }
            Kind::File => {}
        }
    }
    let mut o = String::from("// E116 item synth\n#![allow(warnings)]\n\n");
    for u in &uses { o.push_str(u); o.push('\n'); }
    if !uses.is_empty() { o.push('\n'); }
    for t in &types { o.push_str(t); o.push_str("\n\n"); }
    for f in &fns { o.push_str(f); o.push_str("\n\n"); }
    if !have_main { o.push_str("fn main() {}\n"); }
    o
}
fn synth_file(selected: &[&Snippet]) -> String {
    // 上位 1 ファイルを丸ごと採用 (複数連結は struct/fn 重複でほぼ確実に失敗)
    let mut o = String::from("// E116 file synth\n#![allow(warnings)]\n\n");
    if let Some(s) = selected.first() {
        o.push_str(&s.text); o.push('\n');
        if !s.has_main { o.push_str("\nfn main() {}\n"); }
    } else { o.push_str("fn main() {}\n"); }
    o
}

// ── greedy drop + rustc ──────────────────────────────────────────────────
fn rustc_check(path: &Path, work: &Path) -> bool {
    let _ = fs::create_dir_all(work);
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("e116");
    let cn = format!("e116_{}", stem.replace('-',"_").replace('.',"_"));
    let r = Command::new("rustc")
        .args(["--edition","2021","--crate-type","bin","-A","warnings","--emit=metadata"])
        .arg("--out-dir").arg(work).arg("--crate-name").arg(&cn).arg(path).output();
    if let Ok(entries) = fs::read_dir(work) {
        for e in entries.flatten() { let p = e.path();
            if let Some(ext) = p.extension().and_then(|s| s.to_str()) {
                if matches!(ext, "rmeta"|"rlib"|"d") { let _ = fs::remove_file(&p); }
            }
        }
    }
    matches!(r, Ok(o) if o.status.success())
}

fn greedy_item<'a>(hits: &[Hit<'a>], path: &Path, work: &Path) -> (bool, usize, usize) {
    let mut active: Vec<&Snippet> = hits.iter().map(|h| h.snip).collect();
    let mut iters = 0usize;
    loop {
        iters += 1;
        let src = synth_item(&active);
        fs::write(path, &src).unwrap();
        if rustc_check(path, work) { return (true, iters, active.len()); }
        if iters >= MAX_SYNTH_ITER { return (false, iters, active.len()); }
        let mut di: Option<usize> = None;
        for (idx, s) in active.iter().enumerate().rev() {
            if (s.kind==Kind::Type) || (s.kind==Kind::Fn && !s.has_main) { di = Some(idx); break; }
        }
        if di.is_none() { for (idx,s) in active.iter().enumerate().rev() { if s.kind==Kind::Use { di = Some(idx); break; } } }
        if di.is_none() { for (idx,s) in active.iter().enumerate().rev() { if s.kind==Kind::Fn && s.has_main { di = Some(idx); break; } } }
        match di { Some(i) => { active.remove(i); }, None => return (false, iters, 0) }
    }
}
fn greedy_file<'a>(hits: &[Hit<'a>], path: &Path, work: &Path) -> (bool, usize, usize) {
    let mut active: Vec<&Snippet> = hits.iter().map(|h| h.snip).collect();
    let mut iters = 0usize;
    loop {
        iters += 1;
        let src = synth_file(&active);
        fs::write(path, &src).unwrap();
        if rustc_check(path, work) { return (true, iters, active.len()); }
        if iters >= MAX_SYNTH_ITER || active.is_empty() { return (false, iters, active.len()); }
        active.remove(0); // 上位を捨てて次候補
    }
}

// ── main: sweep ──────────────────────────────────────────────────────────
fn main() {
    let _ = fs::create_dir_all(RESULTS_DIR);
    println!("=== E116-SWEEP-OUT-START ===");
    println!("# E116: NGRAM ∈ {{1..1024}} × 編集単位 ∈ {{item, file}}\n");
    let work = std::env::temp_dir().join("e116_rustc");
    let _ = fs::create_dir_all(&work);

    let mut grid: Vec<(usize, &str, usize, usize, usize)> = Vec::new(); // (ngram, mode, pass, vocab, n_snip)

    println!("## item モード (Use/Type/Fn 構文項目単位、E103 拡張)\n");
    println!("| NGRAM | corpus_snippets | vocab | pass/6 | rate |");
    println!("|-------|-----------------|-------|--------|------|");
    for &n in NGRAMS {
        let corpus = load_corpus_item(n);
        let n_snip = corpus.len();
        let mut idfb = IdfBuilder::new();
        for s in &corpus { idfb.add(&s.tokens); }
        let idf2 = idfb.finalize();
        let vocab = idf2.len();
        let mut pass = 0;
        for (name, q) in SAMPLE_QUERIES {
            let hits = topk_item(q, n, &idf2, &corpus);
            let outp = PathBuf::from(RESULTS_DIR).join(format!("item_n{n}_{name}.rs"));
            let (ok, _it, _kept) = greedy_item(&hits, &outp, &work);
            if ok { pass += 1; }
        }
        println!("| {} | {} | {} | {} | **{:.2}** |", n, n_snip, vocab, pass, pass as f64/6.0);
        grid.push((n, "item", pass, vocab, n_snip));
    }

    println!("\n## file モード (.rs ファイル全体を 1 snippet)\n");
    println!("| NGRAM | corpus_files | vocab | pass/6 | rate |");
    println!("|-------|--------------|-------|--------|------|");
    for &n in NGRAMS {
        let corpus = load_corpus_file(n);
        let n_snip = corpus.len();
        let mut idfb = IdfBuilder::new();
        for s in &corpus { idfb.add(&s.tokens); }
        let idf2 = idfb.finalize();
        let vocab = idf2.len();
        let mut pass = 0;
        for (name, q) in SAMPLE_QUERIES {
            let hits = topk_file(q, n, &idf2, &corpus);
            let outp = PathBuf::from(RESULTS_DIR).join(format!("file_n{n}_{name}.rs"));
            let (ok, _it, _kept) = greedy_file(&hits, &outp, &work);
            if ok { pass += 1; }
        }
        println!("| {} | {} | {} | {} | **{:.2}** |", n, n_snip, vocab, pass, pass as f64/6.0);
        grid.push((n, "file", pass, vocab, n_snip));
    }

    // markdown
    let mut md = String::from("# E116: NGRAM × 編集単位 スイープ\n\n## 条件\n\n");
    md.push_str(&format!("- corpus: `{PASS_DIR}` (200 .rs)\n"));
    md.push_str(&format!("- NGRAM ∈ {:?}\n", NGRAMS));
    md.push_str(&format!("- 編集単位 ∈ {{item (Use/Type/Fn), file (.rs)}}\n"));
    md.push_str(&format!("- 6 サンプルクエリ × greedy drop (max iter {})\n\n", MAX_SYNTH_ITER));
    md.push_str("## 結果\n\n| NGRAM | mode | corpus | vocab | pass/6 | rate |\n|---|---|---|---|---|---|\n");
    for (n, m, p, v, ns) in &grid {
        md.push_str(&format!("| {} | {} | {} | {} | {} | {:.2} |\n", n, m, ns, v, p, *p as f64/6.0));
    }
    fs::write(format!("{RESULTS_DIR}/result.md"), md).unwrap();

    println!("\n保存: {RESULTS_DIR}/result.md");
    println!("=== E116-SWEEP-OUT-END ===");
}
