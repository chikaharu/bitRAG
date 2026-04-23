use std::fs;
use std::path::PathBuf;

pub const N_DOCS: usize = 300;
pub const MIN_LEN: usize = 40;

#[allow(dead_code)]
fn read_lines(path: &str) -> Vec<String> {
    fs::read_to_string(path)
        .unwrap_or_else(|e| panic!("read {path}: {e}"))
        .lines()
        .filter(|l| l.trim().len() >= MIN_LEN)
        .map(|l| l.to_string())
        .collect()
}

/// 日本語法律テキストを「。」で文単位に分割し >= MIN_LEN byte の文を返す。
/// 元データは 1 ファイル = 1 行 (改行無し) なので line 分割では 1 doc しか取れない。
fn read_jp_sentences(path: &str) -> Vec<String> {
    let text = fs::read_to_string(path)
        .unwrap_or_else(|e| panic!("read {path}: {e}"));
    let mut out: Vec<String> = Vec::new();
    let mut buf = String::new();
    for ch in text.chars() {
        if ch == '\n' || ch == '\r' { continue; }
        buf.push(ch);
        if ch == '。' {
            let s = buf.trim().to_string();
            if s.len() >= MIN_LEN { out.push(s); }
            buf.clear();
        }
    }
    let s = buf.trim().to_string();
    if s.len() >= MIN_LEN { out.push(s); }
    out
}

fn read_dir_rs(dir: &str) -> Vec<String> {
    let mut entries: Vec<PathBuf> = fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("read_dir {dir}: {e}"))
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().map(|x| x == "rs").unwrap_or(false))
        .collect();
    entries.sort();
    let mut out: Vec<String> = Vec::new();
    for p in entries {
        if let Ok(t) = fs::read_to_string(&p) {
            for line in t.lines() {
                if line.trim().len() >= MIN_LEN {
                    out.push(line.to_string());
                }
            }
        }
    }
    out
}

/// 法律: 六法 .txt を「。」区切りの文に分割しラウンドロビンで N_DOCS 件取る。
pub fn load_law() -> Vec<String> {
    let ids = ["kenpo", "minpo", "shoho", "keiho", "minso", "keiso"];
    let per: Vec<Vec<String>> = ids.iter()
        .map(|id| read_jp_sentences(&format!("../experiment-135/data/{id}.txt")))
        .collect();
    let mut out: Vec<String> = Vec::new();
    let mut k = 0usize;
    loop {
        let mut got = false;
        for v in &per {
            if let Some(s) = v.get(k) {
                out.push(s.clone());
                got = true;
                if out.len() >= N_DOCS { return out; }
            }
        }
        if !got { return out; }
        k += 1;
    }
}

/// GitHub Rust: 5 リポジトリの .rs を全部読み行 (>=40 byte) を文書とする。
pub fn load_github_rust() -> Vec<String> {
    let repos = ["bore", "git-absorb", "htmlq", "starship", "xh"];
    let mut per: Vec<Vec<String>> = repos
        .iter()
        .map(|r| read_dir_rs(&format!("../experiment-36/github_corpus/{r}")))
        .collect();
    let mut out: Vec<String> = Vec::new();
    let mut k = 0usize;
    loop {
        let mut got = false;
        for v in per.iter_mut() {
            if let Some(line) = v.get(k) {
                out.push(line.clone());
                got = true;
                if out.len() >= N_DOCS { return out; }
            }
        }
        if !got { break; }
        k += 1;
    }
    out
}

/// Mixture: law と rust をインタリーブ。
pub fn load_mixture() -> Vec<String> {
    let a = load_law();
    let b = load_github_rust();
    let mut out: Vec<String> = Vec::new();
    let m = a.len().max(b.len());
    for i in 0..m {
        if let Some(x) = a.get(i) { out.push(x.clone()); if out.len() >= N_DOCS { return out; } }
        if let Some(x) = b.get(i) { out.push(x.clone()); if out.len() >= N_DOCS { return out; } }
    }
    out
}

/// Mixture at controlled ratio: pick `p_law` percent of slots from law (Bresenham
/// schedule) and the rest from rust. p_law=0 ⇒ pure rust, p_law=100 ⇒ pure law.
/// Used by E179 sweep (T14) to make a denser H(g) series for regression.
pub fn load_mixture_ratio(p_law: u32) -> Vec<String> {
    let p = p_law.min(100) as i64;
    let a = load_law();
    let b = load_github_rust();
    let mut ai = 0usize;
    let mut bi = 0usize;
    let mut acc: i64 = 0;
    let mut out: Vec<String> = Vec::new();
    while out.len() < N_DOCS {
        acc += p;
        let want_law = acc >= 100;
        if want_law { acc -= 100; }
        let took = if want_law {
            if let Some(s) = a.get(ai) { ai += 1; out.push(s.clone()); true }
            else if let Some(s) = b.get(bi) { bi += 1; out.push(s.clone()); true }
            else { false }
        } else if let Some(s) = b.get(bi) {
            bi += 1; out.push(s.clone()); true
        } else if let Some(s) = a.get(ai) {
            ai += 1; out.push(s.clone()); true
        } else { false };
        if !took { break; }
    }
    out
}

pub fn load(corpus: &str) -> Vec<String> {
    if let Some(rest) = corpus.strip_prefix("mix:") {
        let p: u32 = rest.parse().unwrap_or_else(|_| panic!("bad mix:<p>: {rest}"));
        return load_mixture_ratio(p);
    }
    match corpus {
        "law"     => load_law(),
        "rust"    => load_github_rust(),
        "mixture" => load_mixture(),
        other => panic!("unknown corpus: {other}"),
    }
}
