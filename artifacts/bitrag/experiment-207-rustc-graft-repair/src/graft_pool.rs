// graft 候補プール抽出
// Rust corpus (experiment-36/github_corpus/{bore,git-absorb,htmlq,starship,xh}/) から
// 正規表現/簡易パーサで `use ...;`, `fn ...`, `struct/enum/type ...` を抽出

use std::fs;
use std::path::PathBuf;

pub struct GraftPool {
    pub uses: Vec<String>,
    pub fns: Vec<String>,
    pub types: Vec<String>,
}

impl GraftPool {
    pub fn empty() -> Self {
        Self { uses: Vec::new(), fns: Vec::new(), types: Vec::new() }
    }
}

const REPOS: &[&str] = &["bore", "git-absorb", "htmlq", "starship", "xh"];
const CORPUS_BASES: &[&str] = &[
    "../experiment-36/github_corpus",
    "artifacts/bitrag/experiment-36/github_corpus",
    "/home/runner/workspace/artifacts/bitrag/experiment-36/github_corpus",
];

fn find_corpus_root() -> Option<PathBuf> {
    for b in CORPUS_BASES {
        let p = PathBuf::from(b);
        if p.is_dir() { return Some(p); }
    }
    None
}

pub fn build_pools_from_corpus() -> GraftPool {
    // BITRAG_CORPUS_DIR: 任意のディレクトリを再帰的に走査 (例: corpus-rust-10k/dataset)
    let mut all_files: Vec<PathBuf> = Vec::new();
    if let Ok(custom) = std::env::var("BITRAG_CORPUS_DIR") {
        let p = PathBuf::from(&custom);
        if p.is_dir() {
            collect_rs(&p, &mut all_files);
            // max files cap (default 5000)
            let max_files: usize = std::env::var("BITRAG_POOL_MAX_FILES")
                .ok().and_then(|s| s.parse().ok()).unwrap_or(5000);
            if all_files.len() > max_files { all_files.truncate(max_files); }
            eprintln!("[pool] BITRAG_CORPUS_DIR={} files={}", custom, all_files.len());
        } else {
            eprintln!("[pool] WARN: BITRAG_CORPUS_DIR={} is not a dir", custom);
        }
    } else {
        let root = match find_corpus_root() {
            Some(r) => r,
            None => {
                eprintln!("[pool] WARN: corpus root not found; pools will be empty");
                return GraftPool::empty();
            }
        };
        for repo in REPOS {
            let p = root.join(repo);
            collect_rs(&p, &mut all_files);
        }
    }

    let mut uses: Vec<String> = Vec::new();
    let mut fns: Vec<String> = Vec::new();
    let mut types: Vec<String> = Vec::new();

    for f in &all_files {
        let text = match fs::read_to_string(f) {
            Ok(t) => t,
            Err(_) => continue,
        };
        extract_uses(&text, &mut uses);
        extract_fns(&text, &mut fns);
        extract_types(&text, &mut types);
    }

    // dedup + サイズ制限
    uses.sort();  uses.dedup();   uses.truncate(2000);
    fns.sort();   fns.dedup();    fns.truncate(2000);
    types.sort(); types.dedup();  types.truncate(2000);

    GraftPool { uses, fns, types }
}

fn collect_rs(dir: &PathBuf, out: &mut Vec<PathBuf>) {
    let entries = match fs::read_dir(dir) {
        Ok(e) => e,
        Err(_) => return,
    };
    for ent in entries.flatten() {
        let p = ent.path();
        if p.is_dir() {
            collect_rs(&p, out);
        } else if p.extension().map(|e| e == "rs").unwrap_or(false) {
            out.push(p);
        }
    }
}

fn extract_uses(text: &str, out: &mut Vec<String>) {
    // `use ...;` 単一行 (ネスト中括弧は許容、最終 `;` で終了)
    // ただし std/core/alloc 由来のみ採用 (外部 crate 由来は依存解決不可のため除外)
    for line in text.lines() {
        let t = line.trim();
        if (t.starts_with("use ") || t.starts_with("pub use ")) && t.ends_with(';') {
            if t.len() <= 100 && is_safe_use(t) {
                out.push(t.to_string());
            }
        }
    }
}

fn is_safe_use(t: &str) -> bool {
    // pub use / use の右側 root を取り、std|core|alloc のみ許可
    let body = if let Some(rest) = t.strip_prefix("pub use ") {
        rest
    } else if let Some(rest) = t.strip_prefix("use ") {
        rest
    } else { return false; };
    // root = 最初の `::` または `;` `{` `,` ` ` までの部分
    let mut end = body.len();
    for (i, c) in body.char_indices() {
        if c == ':' || c == ';' || c == '{' || c == ' ' || c == ',' { end = i; break; }
    }
    let root = &body[..end];
    matches!(root, "std" | "core" | "alloc")
}

fn extract_fns(text: &str, out: &mut Vec<String>) {
    // `fn name(...) [-> T] { ... }` をブレースバランスで抽出
    let bytes = text.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        // "fn " or "pub fn " の検出 (簡易)
        let rest = &text[i..];
        let off = match find_fn_keyword(rest) {
            Some(o) => o,
            None => break,
        };
        let start = i + off;
        // `{` まで進む
        let body_open = match text[start..].find('{') {
            Some(o) => start + o,
            None => break,
        };
        // ブレースバランス
        let mut depth: i32 = 0;
        let mut end = body_open;
        for (k, ch) in text[body_open..].char_indices() {
            match ch {
                '{' => depth += 1,
                '}' => {
                    depth -= 1;
                    if depth == 0 { end = body_open + k + 1; break; }
                }
                _ => {}
            }
        }
        if end > body_open {
            let snippet = text[start..end].trim().to_string();
            // 50 - 600 文字
            if snippet.len() >= 50 && snippet.len() <= 600 {
                out.push(snippet);
            }
            i = end;
        } else {
            i = body_open + 1;
        }
    }
}

fn find_fn_keyword(s: &str) -> Option<usize> {
    let mut idx = 0usize;
    while idx < s.len() {
        let rest = &s[idx..];
        if let Some(p) = rest.find("fn ") {
            let abs = idx + p;
            // 行頭 or 直前が空白/改行 (キーワード boundary)
            let prev = if abs == 0 { ' ' } else { s.as_bytes()[abs-1] as char };
            if prev == ' ' || prev == '\n' || prev == '\t' {
                return Some(abs);
            } else if abs >= 4 && &s[abs-4..abs] == "pub " {
                return Some(abs - 4);
            }
            idx = abs + 3;
        } else {
            return None;
        }
    }
    None
}

fn extract_types(text: &str, out: &mut Vec<String>) {
    // struct/enum/type 単純宣言。ブレースバランスで抽出
    for kw in &["struct ", "enum ", "type "] {
        let mut i = 0usize;
        while i < text.len() {
            let rest = &text[i..];
            let off = match rest.find(kw) {
                Some(o) => o,
                None => break,
            };
            let start = i + off;
            // 行頭/前が空白
            let prev = if start == 0 { ' ' } else { text.as_bytes()[start-1] as char };
            if prev != ' ' && prev != '\n' && prev != '\t' {
                i = start + kw.len();
                continue;
            }
            // 終端: `;` (type alias) もしくは `{...}` バランス
            let semi = text[start..].find(';');
            let brace = text[start..].find('{');
            let end = match (semi, brace) {
                (Some(s), Some(b)) if s < b => start + s + 1,
                (Some(s), None) => start + s + 1,
                (_, Some(b)) => {
                    let body_open = start + b;
                    let mut depth: i32 = 0;
                    let mut e = body_open;
                    for (k, ch) in text[body_open..].char_indices() {
                        match ch {
                            '{' => depth += 1,
                            '}' => {
                                depth -= 1;
                                if depth == 0 { e = body_open + k + 1; break; }
                            }
                            _ => {}
                        }
                    }
                    e
                }
                (None, None) => break,
            };
            if end > start {
                let snippet = text[start..end].trim().to_string();
                if snippet.len() >= 20 && snippet.len() <= 400 {
                    out.push(snippet);
                }
                i = end;
            } else {
                i = start + kw.len();
            }
        }
    }
}
