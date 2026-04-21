// E167: sign2 トークナイザ round-trip 検証 CLI
//
// パイプライン (4 重同型):
//   text  --(nibble4_tokenizer::encode)-->  Vec<Nibble4Token>=[u64;16] 列
//         --(iso::words_to_bytes)        -->  bytes (128B/block)
//         --(iso::bytes_to_sign2_block)  -->  Sign2Block (512 値/block)
//         --(iso::sign2_block_to_bytes)  -->  bytes
//         --(iso::bytes_to_words)        -->  [u64;16]=Nibble4Token 列
//         --(nibble4_tokenizer::decode)  -->  text'
// 期待: text == text' (100%)

use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use bitrag_core::iso::{
    bytes_to_sign2_block, bytes_to_words, sign2_block_to_bytes, words_to_bytes,
};
use bitrag_core::nibble4_tokenizer::{decode, encode, Nibble4Token, BLOCK_BYTES};
use bitrag_core::sign2::{Sign2, Sign2Block, VALUES_PER_BLOCK};

struct Report {
    path: PathBuf,
    chars: usize,
    bytes: usize,
    blocks: usize,
    sign2_values: usize,
    sign2_hist: [usize; 4], // [Plus, Zero, Minus, Spare]
    ok: bool,
    diff_at: Option<usize>,
}

fn token_to_words(t: &Nibble4Token) -> [u64; 16] {
    let mut w = [0u64; 16];
    for i in 0..16 {
        w[i] = t.0[i];
    }
    w
}

fn words_to_token(w: &[u64; 16]) -> Nibble4Token {
    let mut t = Nibble4Token([0u64; 16]);
    for i in 0..16 {
        t.0[i] = w[i];
    }
    t
}

fn pipeline(text: &str) -> (String, Vec<Sign2Block>) {
    let toks = encode(text);

    // tokens -> bytes -> sign2blocks
    let mut blocks: Vec<Sign2Block> = Vec::with_capacity(toks.len());
    for t in &toks {
        let words = token_to_words(t);
        let bytes: [u8; BLOCK_BYTES] = words_to_bytes(&words);
        let blk = bytes_to_sign2_block(&bytes);
        blocks.push(blk);
    }

    // sign2blocks -> bytes -> tokens -> text
    let mut toks2: Vec<Nibble4Token> = Vec::with_capacity(blocks.len());
    for blk in &blocks {
        let bytes = sign2_block_to_bytes(blk);
        let words = bytes_to_words(&bytes);
        toks2.push(words_to_token(&words));
    }
    let text2 = decode(&toks2).unwrap_or_default();
    (text2, blocks)
}

fn histogram(blocks: &[Sign2Block]) -> [usize; 4] {
    let mut h = [0usize; 4];
    for blk in blocks {
        for i in 0..VALUES_PER_BLOCK {
            let idx = match blk.get(i) {
                Sign2::Plus => 0,
                Sign2::Zero => 1,
                Sign2::Minus => 2,
                Sign2::Spare => 3,
            };
            h[idx] += 1;
        }
    }
    h
}

fn verify(path: &Path) -> Report {
    let raw = fs::read(path).unwrap_or_default();
    let s = match std::str::from_utf8(&raw) {
        Ok(t) => t.to_string(),
        Err(_) => String::from_utf8_lossy(&raw).into_owned(),
    };
    let (back, blocks) = pipeline(&s);
    let ok = back == s;
    let diff_at = if ok {
        None
    } else {
        s.as_bytes()
            .iter()
            .zip(back.as_bytes().iter())
            .position(|(a, b)| a != b)
            .or(Some(s.len().min(back.len())))
    };
    Report {
        path: path.to_path_buf(),
        chars: s.chars().count(),
        bytes: s.len(),
        blocks: blocks.len(),
        sign2_values: blocks.len() * VALUES_PER_BLOCK,
        sign2_hist: histogram(&blocks),
        ok,
        diff_at,
    }
}

fn collect_files(dir: &Path, exts: &[&str]) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Ok(read) = fs::read_dir(dir) {
        for ent in read.flatten() {
            let p = ent.path();
            if p.is_file() {
                let take = if exts.is_empty() {
                    true
                } else {
                    p.extension()
                        .and_then(|e| e.to_str())
                        .map(|e| exts.contains(&e))
                        .unwrap_or(false)
                };
                if take {
                    out.push(p);
                }
            }
        }
    }
    out.sort();
    out
}

fn run_set(label: &str, files: &[PathBuf]) -> (usize, usize, [usize; 4], usize) {
    println!("─── {} ({} files) ───", label, files.len());
    let mut ok_count = 0usize;
    let mut total_blocks = 0usize;
    let mut total_hist = [0usize; 4];
    let mut total_values = 0usize;
    for f in files {
        let r = verify(f);
        total_blocks += r.blocks;
        total_values += r.sign2_values;
        for i in 0..4 {
            total_hist[i] += r.sign2_hist[i];
        }
        let mark = if r.ok { "OK" } else { "FAIL" };
        let name = r.path.file_name().and_then(|s| s.to_str()).unwrap_or("?");
        if r.ok {
            ok_count += 1;
            println!(
                "  [{:>4}] chars={:<6} bytes={:<6} blocks={:<5} sign2={:<6} +/0/-/* = {}/{}/{}/{} {}",
                mark,
                r.chars,
                r.bytes,
                r.blocks,
                r.sign2_values,
                r.sign2_hist[0],
                r.sign2_hist[1],
                r.sign2_hist[2],
                r.sign2_hist[3],
                name
            );
        } else {
            println!(
                "  [{:>4}] chars={:<6} bytes={:<6} blocks={:<5} diff_at={:?} {}",
                mark, r.chars, r.bytes, r.blocks, r.diff_at, name
            );
        }
    }
    let rate = if files.is_empty() {
        0
    } else {
        (ok_count * 1000) / files.len()
    };
    println!(
        "  -> ok={}/{} ({}.{}%), total_blocks={}, total_sign2={}",
        ok_count,
        files.len(),
        rate / 10,
        rate % 10,
        total_blocks,
        total_values
    );
    if total_values > 0 {
        let p = (total_hist[0] * 1000) / total_values;
        let z = (total_hist[1] * 1000) / total_values;
        let m = (total_hist[2] * 1000) / total_values;
        let s = (total_hist[3] * 1000) / total_values;
        println!(
            "  -> 分布 [+/0/-/*]: {} / {} / {} / {} (‰)",
            p, z, m, s
        );
    }
    (ok_count, files.len(), total_hist, total_values)
}

fn main() -> ExitCode {
    let here = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|p| p.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."));
    let exp_dir = here
        .ancestors()
        .nth(2)
        .map(|p| p.to_path_buf())
        .unwrap_or(here.clone());
    let bitrag_dir = exp_dir
        .parent()
        .map(|p| p.to_path_buf())
        .unwrap_or(exp_dir.clone());

    println!("=== E167-OUT-START sign2 トークナイザ round-trip 検証 ===");
    println!("  exp_dir   = {}", exp_dir.display());
    println!("  bitrag_dir = {}", bitrag_dir.display());

    let corpora = bitrag_dir.join("corpora");
    let corpora_files = collect_files(&corpora, &["txt"]);
    let (ok1, n1, h1, v1) = run_set("corpora/*.txt", &corpora_files);

    let github_dir = bitrag_dir.join("experiment-36").join("github_corpus");
    let github_files = collect_files(&github_dir, &[]);
    let (ok2, n2, h2, v2) = run_set("experiment-36/github_corpus/*", &github_files);

    let ui_dir = bitrag_dir.join("experiment-38").join("rust_ui_dataset");
    let ui_files = collect_files(&ui_dir, &["rs"]);
    let (ok3, n3, h3, v3) = run_set("experiment-38/rust_ui_dataset/*.rs", &ui_files);

    let total_ok = ok1 + ok2 + ok3;
    let total_n = n1 + n2 + n3;
    let total_v = v1 + v2 + v3;
    let mut total_h = [0usize; 4];
    for i in 0..4 {
        total_h[i] = h1[i] + h2[i] + h3[i];
    }

    let rate = if total_n == 0 {
        0
    } else {
        (total_ok * 1000) / total_n
    };
    println!("══════ 集計 ══════");
    println!(
        "  全 OK = {}/{} ({}.{}%)",
        total_ok,
        total_n,
        rate / 10,
        rate % 10
    );
    println!(
        "  全 sign2 値 = {} (= 全ブロック × 512)",
        total_v
    );
    if total_v > 0 {
        let p = (total_h[0] * 10000) / total_v;
        let z = (total_h[1] * 10000) / total_v;
        let m = (total_h[2] * 10000) / total_v;
        let s = (total_h[3] * 10000) / total_v;
        println!(
            "  分布 [+(01) / 0(00) / -(10) / *(11)]: {}.{}% / {}.{}% / {}.{}% / {}.{}%",
            p / 100, p % 100, z / 100, z % 100, m / 100, m % 100, s / 100, s % 100
        );
        let nonzero = total_h[0] + total_h[2];
        let pos_share = if nonzero > 0 {
            (total_h[0] * 1000) / nonzero
        } else {
            0
        };
        println!(
            "  非ゼロ中の +1 比率 = {}.{}%  (理論 50% に近いほど符号バランス良)",
            pos_share / 10,
            pos_share % 10
        );
    }
    println!("=== E167-OUT-END ===");

    if total_ok == total_n && total_n > 0 {
        ExitCode::from(0)
    } else if total_n == 0 {
        eprintln!("WARN: no files found, treating as success");
        ExitCode::from(0)
    } else {
        ExitCode::from(1)
    }
}
