//! E103: I/O→bitRAG search-only Rust code synthesis.
//!
//! Pure integer bit-search pipeline (no LLM, no learned weights, no float
//! tunables). Workflow:
//!
//!   1. Walk `dataset-rustc-ui/pass/` and split each .rs file into top-level
//!      items (use / type-like / fn) using a brace+string aware scanner.
//!   2. Tokenize each snippet with the E93 IncrementalTokenizer (3-byte FNV-1a
//!      n-grams) and build an IdfBuilder over the corpus.
//!   3. For each query, tokenize the query the same way, score every snippet
//!      by Σ_{t ∈ query ∩ snippet} idf²[t], and keep the top-K per kind.
//!   4. Concatenate retrieved snippets in order use → type → fn (deduplicated
//!      by exact text), append `fn main() {}` if no `main` was retrieved, and
//!      write the result to `results/synth_<query>.rs`.
//!   5. Invoke `rustc｡ﾟ(ﾟ´ω`ﾟ)ﾟ｡ﾋﾟｰ --edition 2021 --emit=metadata` against the synthesised
//!      source and record pass/fail in `results/result.md` /
//!      `results/synth_log.tsv`.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const PASS_DIR:    &str = "artifacts/bitrag/dataset-rustc-ui/pass";
const RESULTS_DIR: &str = "artifacts/bitrag/experiment-103/results";
const NGRAM:       usize = 3;
const TOP_K_USE:   usize = 6;
const TOP_K_TYPE:  usize = 3;
const TOP_K_FN:    usize = 3;

// ── 1. Tokenizer (re-implementation of E93 IncrementalTokenizer) ────────────

fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf29ce4_84222325;
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

fn tokens_of(bytes: &[u8]) -> Vec<u64> {
    if bytes.len() < NGRAM { return Vec::new(); }
    let mut seen: BTreeSet<u64> = BTreeSet::new();
    for w in bytes.windows(NGRAM) {
        seen.insert(fnv1a64(w));
    }
    seen.into_iter().collect()
}

// ── 2. IDF² builder ─────────────────────────────────────────────────────────

struct IdfBuilder {
    df: HashMap<u64, u32>,
    n_docs: u32,
}

impl IdfBuilder {
    fn new() -> Self { Self { df: HashMap::new(), n_docs: 0 } }
    fn add_doc(&mut self, tokens: &[u64]) {
        self.n_docs += 1;
        for &t in tokens {
            *self.df.entry(t).or_insert(0) += 1;
        }
    }
    fn finalize(&self) -> HashMap<u64, u64> {
        let mut idf2 = HashMap::with_capacity(self.df.len());
        for (&t, &d) in &self.df {
            let ratio = (self.n_docs / d.max(1)).max(1);
            let lg = ratio.ilog2().max(1) as u64;
            idf2.insert(t, lg * lg);
        }
        idf2
    }
}

// ── 3. Item splitter ────────────────────────────────────────────────────────

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum Kind { Use, Type, Fn }

#[derive(Clone)]
struct Snippet {
    kind: Kind,
    text: String,
    source: String,
    tokens: Vec<u64>,
    has_main: bool,
}

/// Detect item kind starting at byte index `i`. Returns Some(kind) if the
/// upcoming top-level token (after optional modifiers like `pub` / `unsafe` /
/// `async` / `const` / `extern` / `default`) introduces a recognised item.
fn detect_kind(bytes: &[u8], mut i: usize) -> Option<Kind> {
    loop {
        let w = peek_word(bytes, i);
        if w.is_empty() { return None; }
        match w.as_str() {
            "pub" => {
                i += w.len();
                // skip optional `(crate)` / `(super)` / `(in path)`
                while i < bytes.len() && (bytes[i] as char).is_whitespace() { i += 1; }
                if i < bytes.len() && bytes[i] == b'(' {
                    let mut depth = 0;
                    while i < bytes.len() {
                        if bytes[i] == b'(' { depth += 1; }
                        else if bytes[i] == b')' { depth -= 1; i += 1; if depth == 0 { break; } else { continue; } }
                        i += 1;
                    }
                }
                while i < bytes.len() && (bytes[i] as char).is_whitespace() { i += 1; }
            }
            "unsafe" | "async" | "default" | "extern" => {
                i += w.len();
                while i < bytes.len() && (bytes[i] as char).is_whitespace() { i += 1; }
                // `extern "C"` literal
                if i < bytes.len() && bytes[i] == b'"' {
                    i += 1;
                    while i < bytes.len() && bytes[i] != b'"' { i += 1; }
                    if i < bytes.len() { i += 1; }
                    while i < bytes.len() && (bytes[i] as char).is_whitespace() { i += 1; }
                }
            }
            "const" | "static" => {
                // could be `const fn ...` (Fn) or `const NAME: T = ...` (Type)
                let after = i + w.len();
                let mut j = after;
                while j < bytes.len() && (bytes[j] as char).is_whitespace() { j += 1; }
                let nxt = peek_word(bytes, j);
                if nxt == "fn" { return Some(Kind::Fn); }
                return Some(Kind::Type);
            }
            "use" => return Some(Kind::Use),
            "fn"  => return Some(Kind::Fn),
            "struct" | "enum" | "trait" | "impl" | "type" | "mod" | "union" =>
                return Some(Kind::Type),
            _ => return None,
        }
    }
}

fn peek_word(bytes: &[u8], i: usize) -> String {
    let mut j = i;
    while j < bytes.len() {
        let c = bytes[j];
        if c.is_ascii_alphanumeric() || c == b'_' { j += 1; } else { break; }
    }
    std::str::from_utf8(&bytes[i..j]).unwrap_or("").to_string()
}

/// Split a Rust source file into a vector of top-level items.
/// Skips attributes, doc comments, raw strings inside item bodies via a
/// minimal lexical state machine. `use` items terminate only at `;` (their
/// `{group, list}` braces don't end the item).
fn split_items(src: &str, source_path: &str) -> Vec<Snippet> {
    let bytes = src.as_bytes();
    let mut items: Vec<Snippet> = Vec::new();
    let mut depth: i32 = 0;
    let mut start: Option<usize> = None;
    let mut start_kind: Option<Kind> = None;

    let mut in_lc = false;
    let mut in_bc: i32 = 0;
    let mut in_str = false;
    let mut i = 0usize;

    while i < bytes.len() {
        let c = bytes[i];
        if in_lc { if c == b'\n' { in_lc = false; } i += 1; continue; }
        if in_bc > 0 {
            if c == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'*' { in_bc += 1; i += 2; continue; }
            if c == b'*' && i + 1 < bytes.len() && bytes[i + 1] == b'/' { in_bc -= 1; i += 2; continue; }
            i += 1; continue;
        }
        if in_str {
            if c == b'\\' && i + 1 < bytes.len() { i += 2; continue; }
            if c == b'"' { in_str = false; }
            i += 1; continue;
        }
        if c == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'/' { in_lc = true; i += 2; continue; }
        if c == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'*' { in_bc = 1; i += 2; continue; }
        if c == b'"' { in_str = true; i += 1; continue; }
        if c == b'\'' {
            // lifetime or char literal — skip up to next ' within a few chars
            let mut j = i + 1;
            let mut found = None;
            while j < bytes.len() && j < i + 8 {
                if bytes[j] == b'\'' { found = Some(j); break; }
                if bytes[j] == b'\n' { break; }
                j += 1;
            }
            if let Some(end_q) = found { i = end_q + 1; continue; }
            i += 1; continue;
        }
        if c == b'{' { depth += 1; i += 1; continue; }
        if c == b'}' {
            depth -= 1; i += 1;
            if depth <= 0 {
                depth = 0;
                // `use` items must terminate on `;`, not on a `{...}` group close.
                if let (Some(s), Some(k)) = (start, start_kind) {
                    if k != Kind::Use {
                        push_snippet(&mut items, k, &src[s..i], source_path);
                        start = None; start_kind = None;
                    }
                }
            }
            continue;
        }
        if c == b';' && depth == 0 {
            if let (Some(s), Some(k)) = (start, start_kind) {
                push_snippet(&mut items, k, &src[s..i + 1], source_path);
                start = None; start_kind = None;
            }
            i += 1; continue;
        }

        if depth == 0 && start.is_none() {
            // skip leading attributes #[...] / #![...]
            if c == b'#' {
                let mut j = i + 1;
                if j < bytes.len() && bytes[j] == b'!' { j += 1; }
                if j < bytes.len() && bytes[j] == b'[' {
                    let mut bd = 1; j += 1;
                    while j < bytes.len() && bd > 0 {
                        match bytes[j] {
                            b'[' => bd += 1,
                            b']' => bd -= 1,
                            _ => {}
                        }
                        j += 1;
                    }
                    i = j; continue;
                }
            }
            if let Some(k) = detect_kind(bytes, i) {
                start = Some(i);
                start_kind = Some(k);
            }
        }
        i += 1;
    }
    items
}

fn push_snippet(items: &mut Vec<Snippet>, kind: Kind, text: &str, source: &str) {
    let trimmed = text.trim();
    if trimmed.is_empty() { return; }
    let toks = tokens_of(trimmed.as_bytes());
    let has_main = kind == Kind::Fn
        && (trimmed.contains("fn main(") || trimmed.contains("fn main ("));
    items.push(Snippet {
        kind,
        text: trimmed.to_string(),
        source: source.to_string(),
        tokens: toks,
        has_main,
    });
}

// ── 4. Corpus loader ────────────────────────────────────────────────────────

fn load_corpus() -> Vec<Snippet> {
    let mut all = Vec::new();
    let mut paths: Vec<PathBuf> = fs::read_dir(PASS_DIR)
        .unwrap_or_else(|e| panic!("E103 FATAL: cannot read {PASS_DIR}: {e}"))
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("rs"))
        .collect();
    paths.sort();
    for p in &paths {
        let src = match fs::read_to_string(p) { Ok(s) => s, Err(_) => continue };
        // strip rustc UI directives so they aren't tokenised as item text
        let cleaned: String = src.lines()
            .filter(|l| {
                let t = l.trim_start();
                !t.starts_with("//~") && !t.starts_with("//@")
            })
            .collect::<Vec<_>>().join("\n");
        let items = split_items(&cleaned, p.to_string_lossy().as_ref());
        all.extend(items);
    }
    all
}

// ── 5. Search ───────────────────────────────────────────────────────────────

fn score_snippet(query_toks: &BTreeSet<u64>,
                 idf2: &HashMap<u64, u64>,
                 snippet: &Snippet) -> u64 {
    let mut s = 0u64;
    for t in &snippet.tokens {
        if query_toks.contains(t) {
            s += idf2.get(t).copied().unwrap_or(0);
        }
    }
    s
}

struct Hit<'a> { score: u64, density_x1k: u64, snip: &'a Snippet }

/// Density-normalised ranking: rank by (score * 1000 / snippet_token_count)
/// so that short, dense matches outrank long bodies that merely happen to
/// contain many query tokens. Tiebreak: shorter snippet first.
fn topk_per_kind<'a>(query: &str,
                     idf2: &HashMap<u64, u64>,
                     corpus: &'a [Snippet]) -> Vec<Hit<'a>> {
    let qtoks: BTreeSet<u64> = tokens_of(query.as_bytes()).into_iter().collect();
    let mut by_kind: BTreeMap<Kind, Vec<Hit<'a>>> = BTreeMap::new();
    for k in [Kind::Use, Kind::Type, Kind::Fn] {
        by_kind.insert(k, Vec::new());
    }
    for s in corpus {
        let sc = score_snippet(&qtoks, idf2, s);
        if sc == 0 { continue; }
        let denom = (s.tokens.len() as u64).max(1);
        let density = sc.saturating_mul(1000) / denom;
        by_kind.get_mut(&s.kind).unwrap().push(Hit {
            score: sc, density_x1k: density, snip: s,
        });
    }
    let mut out = Vec::new();
    for (k, mut v) in by_kind {
        v.sort_by(|a, b| b.density_x1k.cmp(&a.density_x1k)
            .then_with(|| a.snip.text.len().cmp(&b.snip.text.len()))
            .then_with(|| b.score.cmp(&a.score)));
        let cap = match k {
            Kind::Use  => TOP_K_USE,
            Kind::Type => TOP_K_TYPE,
            Kind::Fn   => TOP_K_FN,
        };
        for h in v.into_iter().take(cap) { out.push(h); }
    }
    out
}

// ── 6. Synthesis ────────────────────────────────────────────────────────────

/// Compose source code from a *concrete* selection of snippets.
/// Dedup by exact text. Allow at most one `fn main`. Append a stub
/// `fn main() {}` if none retrieved.
fn synthesize_from(selected: &[&Snippet]) -> String {
    let mut uses: BTreeSet<String> = BTreeSet::new();
    let mut types: Vec<String> = Vec::new();
    let mut fns:   Vec<String> = Vec::new();
    let mut seen_text: BTreeSet<String> = BTreeSet::new();
    let mut have_main = false;

    for s in selected {
        if !seen_text.insert(s.text.clone()) { continue; }
        match s.kind {
            Kind::Use  => { uses.insert(s.text.clone()); }
            Kind::Type => { types.push(s.text.clone()); }
            Kind::Fn   => {
                if s.has_main {
                    if have_main { continue; }   // keep only first main
                    have_main = true;
                }
                fns.push(s.text.clone());
            }
        }
    }

    let mut out = String::new();
    out.push_str("// E103 synthesized — bitRAG search-only composition\n");
    out.push_str("#![allow(warnings)]\n\n");
    for u in &uses { out.push_str(u); out.push('\n'); }
    if !uses.is_empty() { out.push('\n'); }
    for t in &types { out.push_str(t); out.push_str("\n\n"); }
    for f in &fns   { out.push_str(f); out.push_str("\n\n"); }
    if !have_main { out.push_str("fn main() {}\n"); }
    out
}

/// Greedy synthesise-and-drop loop: start from the full ranked hit set,
/// invoke rustc, and on failure remove the lowest-scored non-essential
/// snippet (Type or non-main Fn first, then Use). Iterates at most
/// `max_iter` times. Returns the final source, the (kind, source-file)
/// list of snippets that survived, the rustc verdict and last stderr.
fn synthesize_greedy<'a>(hits: &[Hit<'a>],
                         out_path: &Path,
                         work_dir: &Path,
                         max_iter: usize)
    -> (String, Vec<&'a Snippet>, bool, String, usize)
{
    // Order = original ranked order (highest-scoring first within each kind).
    let mut active: Vec<&Snippet> = hits.iter().map(|h| h.snip).collect();
    let mut last_stderr = String::new();
    let mut iters = 0usize;

    loop {
        iters += 1;
        let src = synthesize_from(&active);
        fs::write(out_path, &src)
            .unwrap_or_else(|e| panic!("E103 FATAL: cannot write {}: {e}", out_path.display()));
        let (ok, stderr) = rustc_check(out_path, work_dir);
        last_stderr = stderr;
        if ok { return (src, active, true, last_stderr, iters); }
        if iters >= max_iter { return (src, active, false, last_stderr, iters); }

        // Drop priority (lowest-density first, then by source-order):
        //   1. last (= lowest-scored) Type or non-main Fn
        //   2. otherwise last Use
        //   3. otherwise the main Fn (synthesize_from will then add a stub)
        //   4. otherwise nothing left to drop
        let mut drop_idx: Option<usize> = None;
        for (idx, s) in active.iter().enumerate().rev() {
            if (s.kind == Kind::Type) || (s.kind == Kind::Fn && !s.has_main) {
                drop_idx = Some(idx); break;
            }
        }
        if drop_idx.is_none() {
            for (idx, s) in active.iter().enumerate().rev() {
                if s.kind == Kind::Use { drop_idx = Some(idx); break; }
            }
        }
        if drop_idx.is_none() {
            for (idx, s) in active.iter().enumerate().rev() {
                if s.kind == Kind::Fn && s.has_main { drop_idx = Some(idx); break; }
            }
        }
        match drop_idx {
            Some(i) => { active.remove(i); }
            None => return (src, active, false, last_stderr, iters),
        }
    }
}

// ── 7. rustc oracle ─────────────────────────────────────────────────────────

fn rustc_check(src_path: &Path, work_dir: &Path) -> (bool, String) {
    let _ = fs::create_dir_all(work_dir);
    let stem = src_path.file_stem().and_then(|s| s.to_str()).unwrap_or("e103");
    let crate_name = format!("e103_{}", stem.replace('-', "_"));
    let out = Command::new("rustc")
        .args(["--edition", "2021"])
        .args(["--crate-type", "bin"])
        .args(["-A", "warnings"])
        .arg("--emit=metadata")
        .arg("--out-dir").arg(work_dir)
        .arg("--crate-name").arg(&crate_name)
        .arg(src_path)
        .output();
    // cleanup
    if let Ok(entries) = fs::read_dir(work_dir) {
        for e in entries.flatten() {
            let p = e.path();
            if let Some(ext) = p.extension().and_then(|s| s.to_str()) {
                if matches!(ext, "rmeta" | "rlib" | "d") { let _ = fs::remove_file(&p); }
            }
        }
    }
    match out {
        Ok(o) => {
            let ok = o.status.success();
            let stderr = String::from_utf8_lossy(&o.stderr).to_string();
            (ok, stderr)
        }
        Err(e) => (false, format!("rustc spawn error: {e}")),
    }
}

// ── 8. Driver ───────────────────────────────────────────────────────────────

const SAMPLE_QUERIES: &[(&str, &str)] = &[
    ("q1_main_empty",   "fn main pub fn"),
    ("q2_trait_self",   "trait A T fn main"),
    ("q3_use_std",      "use std use crate fn main"),
    ("q4_struct_field", "struct field pub fn main"),
    ("q5_enum_variant", "enum variant fn main"),
    ("q6_const_static", "const static fn main"),
];

const MAX_SYNTH_ITER: usize = 20;

fn run_single_query(query: &str,
                    out: Option<PathBuf>,
                    idf2: &HashMap<u64, u64>,
                    corpus: &[Snippet],
                    work_dir: &Path) {
    let out_path = out.unwrap_or_else(||
        PathBuf::from(RESULTS_DIR).join("synth_cli.rs"));
    let hits = topk_per_kind(query, idf2, corpus);
    let init_u = hits.iter().filter(|h| h.snip.kind == Kind::Use ).count();
    let init_t = hits.iter().filter(|h| h.snip.kind == Kind::Type).count();
    let init_f = hits.iter().filter(|h| h.snip.kind == Kind::Fn  ).count();
    let (_src, kept, ok, stderr, iters) =
        synthesize_greedy(&hits, &out_path, work_dir, MAX_SYNTH_ITER);
    let kept_u = kept.iter().filter(|s| s.kind == Kind::Use ).count();
    let kept_t = kept.iter().filter(|s| s.kind == Kind::Type).count();
    let kept_f = kept.iter().filter(|s| s.kind == Kind::Fn  ).count();
    let mark = if ok { "✓" } else { "✗" };
    eprintln!(
        "[E103] cli query={query:?}  rustc={mark}  iters={iters}  \
         init(u/t/f)={init_u}/{init_t}/{init_f}  kept(u/t/f)={kept_u}/{kept_t}/{kept_f}  \
         out={}", out_path.display()
    );
    if !ok {
        let stderr_path = out_path.with_extension("stderr.txt");
        let _ = fs::write(&stderr_path, &stderr);
        eprintln!("[E103] stderr → {}", stderr_path.display());
    }
    println!(
        "[E103 FINAL CLI] rustc={} iters={} kept(u/t/f)={}/{}/{} out={}",
        if ok { "ok" } else { "fail" }, iters, kept_u, kept_t, kept_f,
        out_path.display()
    );
    if !ok { std::process::exit(1); }
}

/// Parse CLI args. Supported forms:
///   (no args)                                  → run the SAMPLE_QUERIES batch
///   --query "..."                              → synthesise one source from the query
///   --query "..." --out path/to/out.rs         → also choose where to write
///   --help / -h                                → show usage
struct Cli {
    query: Option<String>,
    out: Option<PathBuf>,
}

fn parse_cli() -> Cli {
    let mut args = std::env::args().skip(1);
    let mut query: Option<String> = None;
    let mut out:   Option<PathBuf> = None;
    while let Some(a) = args.next() {
        match a.as_str() {
            "--query" | "-q" => {
                query = Some(args.next().unwrap_or_else(||
                    panic!("E103 FATAL: --query requires a value")));
            }
            "--out" | "-o" => {
                out = Some(PathBuf::from(args.next().unwrap_or_else(||
                    panic!("E103 FATAL: --out requires a value"))));
            }
            "--help" | "-h" => {
                eprintln!(
                    "E103 — bitRAG search-only Rust code synthesizer\n\
                     usage:\n  \
                       e103_synth                              # batch sample suite\n  \
                       e103_synth --query \"<text>\" [--out <path>]\n");
                std::process::exit(0);
            }
            other => panic!("E103 FATAL: unknown arg {other}"),
        }
    }
    Cli { query, out }
}

fn main() {
    let _ = fs::create_dir_all(RESULTS_DIR);

    eprintln!("[E103] loading corpus from {PASS_DIR} ...");
    let corpus = load_corpus();
    eprintln!("[E103] corpus snippets: {}", corpus.len());

    let mut idfb = IdfBuilder::new();
    for s in &corpus { idfb.add_doc(&s.tokens); }
    let idf2 = idfb.finalize();
    eprintln!("[E103] vocab: {} tokens, n_docs (snippets): {}",
              idf2.len(), corpus.len());

    let work_dir = std::env::temp_dir().join("e103_rustc");
    let _ = fs::create_dir_all(&work_dir);

    let cli = parse_cli();
    if let Some(q) = cli.query {
        run_single_query(&q, cli.out, &idf2, &corpus, &work_dir);
        return;
    }

    let mut log_lines: Vec<String> = Vec::new();
    log_lines.push("query\tsynth_path\tn_use\tn_type\tn_fn\trustc_ok".to_string());
    let mut md = String::new();
    md.push_str("# E103 実験結果 — bitRAG 検索のみで Rust コード合成\n\n");
    md.push_str(&format!("- corpus snippets: **{}**\n", corpus.len()));
    md.push_str(&format!("- vocab tokens: **{}**\n\n", idf2.len()));
    md.push_str("## サンプルクエリ結果\n\n");
    md.push_str("| # | query name | rustc | iters | n_use | n_type | n_fn | output |\n");
    md.push_str("|---|------------|-------|-------|-------|--------|------|--------|\n");

    let mut pass_count = 0usize;
    for (idx, (name, q)) in SAMPLE_QUERIES.iter().enumerate() {
        let hits = topk_per_kind(q, &idf2, &corpus);
        let initial_n_use  = hits.iter().filter(|h| h.snip.kind == Kind::Use ).count();
        let initial_n_type = hits.iter().filter(|h| h.snip.kind == Kind::Type).count();
        let initial_n_fn   = hits.iter().filter(|h| h.snip.kind == Kind::Fn  ).count();

        let synth_path = PathBuf::from(RESULTS_DIR).join(format!("synth_{name}.rs"));
        let (_src, kept, ok, stderr, iters) =
            synthesize_greedy(&hits, &synth_path, &work_dir, MAX_SYNTH_ITER);

        let kn_use  = kept.iter().filter(|s| s.kind == Kind::Use ).count();
        let kn_type = kept.iter().filter(|s| s.kind == Kind::Type).count();
        let kn_fn   = kept.iter().filter(|s| s.kind == Kind::Fn  ).count();

        if ok { pass_count += 1; }
        let mark = if ok { "✓" } else { "✗" };
        eprintln!(
            "[E103] q{}={:<18} rustc={}  iters={:>2}  init(u/t/f)={}/{}/{}  kept(u/t/f)={}/{}/{}",
            idx + 1, name, mark, iters,
            initial_n_use, initial_n_type, initial_n_fn,
            kn_use, kn_type, kn_fn
        );

        log_lines.push(format!(
            "{name}\t{}\t{kn_use}\t{kn_type}\t{kn_fn}\t{}",
            synth_path.display(), if ok { "true" } else { "false" }
        ));
        md.push_str(&format!(
            "| {} | `{name}` (`{q}`) | {mark} | {iters} | {kn_use} | {kn_type} | {kn_fn} | `{}` |\n",
            idx + 1,
            synth_path.file_name().unwrap().to_string_lossy()
        ));

        if !ok {
            let stderr_path = PathBuf::from(RESULTS_DIR)
                .join(format!("synth_{name}.stderr.txt"));
            let _ = fs::write(&stderr_path, &stderr);
        }
    }

    md.push_str(&format!(
        "\n**rustc 通過率: {} / {}**\n",
        pass_count, SAMPLE_QUERIES.len()
    ));

    let log_path = PathBuf::from(RESULTS_DIR).join("synth_log.tsv");
    fs::write(&log_path, log_lines.join("\n") + "\n")
        .unwrap_or_else(|e| panic!("E103 FATAL: cannot write log: {e}"));
    let result_path = PathBuf::from(RESULTS_DIR).join("result.md");
    fs::write(&result_path, &md)
        .unwrap_or_else(|e| panic!("E103 FATAL: cannot write result.md: {e}"));

    println!("[E103 FINAL] rustc-pass {} / {}  log={} result={}",
             pass_count, SAMPLE_QUERIES.len(),
             log_path.display(), result_path.display());

    if pass_count == 0 {
        panic!("E103 FATAL: zero queries produced rustc-passing code (contract violation)");
    }
}
