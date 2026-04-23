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

/// Tiny deterministic LCG (same constants as the runner) for reproducible
/// synthetic corpora.
struct LoaderLcg { state: u64 }
impl LoaderLcg {
    fn new(seed: u64) -> Self { Self { state: seed } }
    fn next_u32(&mut self) -> u32 {
        self.state = self.state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (self.state >> 32) as u32
    }
    fn range(&mut self, n: u32) -> u32 { if n == 0 { 0 } else { self.next_u32() % n } }
}

/// Task 19 — very low-H synthetic corpus: heavily repeated boilerplate.
/// Cycles a small set of license-header-ish templates with a few slot
/// substitutions. 4-grams overlap massively → H(g) well below 10 bits.
pub fn load_boilerplate() -> Vec<String> {
    const TEMPLATES: &[&str] = &[
        "// Copyright (c) {YEAR} The {NAME} Authors. All rights reserved under the standard license terms.",
        "// Licensed under the Apache License, Version 2.0; see LICENSE-{NAME}-{YEAR} for the full terms.",
        "// SPDX-License-Identifier: MIT  (project {NAME}, year {YEAR}).  See header for redistribution rules.",
        "/* This file is part of the {NAME} project, generated on {YEAR}. Do not edit by hand: regenerate. */",
    ];
    const NAMES: &[&str] = &["foo", "bar", "baz", "qux"];
    let mut out: Vec<String> = Vec::with_capacity(N_DOCS);
    let mut k: usize = 0;
    while out.len() < N_DOCS {
        let t = TEMPLATES[k % TEMPLATES.len()];
        let name = NAMES[(k / TEMPLATES.len()) % NAMES.len()];
        let year = 2000 + ((k / (TEMPLATES.len() * NAMES.len())) % 8) as u32;
        let s = t.replace("{YEAR}", &year.to_string()).replace("{NAME}", name);
        if s.len() >= MIN_LEN { out.push(s); }
        k += 1;
    }
    out
}

/// Task 19 — low-H corpus: a single Rust repo (one author / one style).
/// Less stylistic variety than `rust` (5 repos round-robin) → lower 4-gram H.
pub fn load_single_rust() -> Vec<String> {
    let mut v = read_dir_rs("../experiment-36/github_corpus/bore");
    v.truncate(N_DOCS);
    v
}

/// Task 19 — very high-H synthetic corpus: uniform random printable ASCII.
/// Almost every 4-gram is hapax → H(g) ≈ log2(V_n) well above 14 bits.
/// Deterministic (fixed seed) so the sweep is reproducible.
pub fn load_random_ascii() -> Vec<String> {
    // printable ASCII, no space (so trim().len() == len).
    const ALPHA: &[u8] = b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789.,;:!?-_+=()[]{}";
    let mut rng = LoaderLcg::new(0xA5A5_5A5A_DEAD_BEEF);
    let mut out: Vec<String> = Vec::with_capacity(N_DOCS);
    while out.len() < N_DOCS {
        let len = 80 + (rng.range(80) as usize); // 80..160 chars
        let mut buf = String::with_capacity(len);
        for _ in 0..len {
            let c = ALPHA[rng.range(ALPHA.len() as u32) as usize] as char;
            buf.push(c);
        }
        if buf.len() >= MIN_LEN { out.push(buf); }
    }
    out
}

/// Task 19 — high-H corpus: take the existing `mixture` corpus and shuffle
/// the characters within each document. Char distribution (and hence |Σ|)
/// is preserved but n-gram structure is destroyed → 4-gram H climbs sharply.
pub fn load_shuffled_mix() -> Vec<String> {
    let base = load_mixture();
    let mut rng = LoaderLcg::new(0x12_34_56_78_9A_BC_DE_F0);
    let mut out: Vec<String> = Vec::with_capacity(base.len());
    for s in base {
        let mut chars: Vec<char> = s.chars().collect();
        // Fisher-Yates with the deterministic LCG.
        for i in (1..chars.len()).rev() {
            let j = rng.range((i + 1) as u32) as usize;
            chars.swap(i, j);
        }
        let shuffled: String = chars.into_iter().collect();
        if shuffled.len() >= MIN_LEN { out.push(shuffled); }
    }
    out
}

pub fn load(corpus: &str) -> Vec<String> {
    if let Some(rest) = corpus.strip_prefix("mix:") {
        let p: u32 = rest.parse().unwrap_or_else(|_| panic!("bad mix:<p>: {rest}"));
        return load_mixture_ratio(p);
    }
    match corpus {
        "law"          => load_law(),
        "rust"         => load_github_rust(),
        "mixture"      => load_mixture(),
        // Task 19: wider H sweep
        "boilerplate"  => load_boilerplate(),
        "single_rust"  => load_single_rust(),
        "random_ascii" => load_random_ascii(),
        "shuffled_mix" => load_shuffled_mix(),
        other => panic!("unknown corpus: {other}"),
    }
}
