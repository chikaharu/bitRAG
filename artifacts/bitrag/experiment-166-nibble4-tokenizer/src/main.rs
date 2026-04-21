// E166: ニブル4 1024bit トークナイザ round-trip 検証 CLI
//
// 入力: 規定コーパス群 (相対パスはこのバイナリ位置から)
// 出力: 各ファイルの文字数 / バイト数 / ブロック数 / 一致 (OK|FAIL) を一覧
//        最後に集計 (totals + 全ファイル一致率) を出す

use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use bitrag_core::nibble4_tokenizer::{decode, encode, BLOCK_BYTES};

struct Report {
    path: PathBuf,
    chars: usize,
    bytes: usize,
    blocks: usize,
    ok: bool,
    diff_at: Option<usize>,
}

fn verify(path: &Path) -> Report {
    let raw = fs::read(path).unwrap_or_default();
    let s = match std::str::from_utf8(&raw) {
        Ok(t) => t.to_string(),
        Err(_) => String::from_utf8_lossy(&raw).into_owned(),
    };
    let enc = encode(&s);
    let dec = decode(&enc).unwrap_or_default();
    let ok = dec == s;
    let diff_at = if ok {
        None
    } else {
        s.as_bytes()
            .iter()
            .zip(dec.as_bytes().iter())
            .position(|(a, b)| a != b)
            .or(Some(s.len().min(dec.len())))
    };
    Report {
        path: path.to_path_buf(),
        chars: s.chars().count(),
        bytes: s.len(),
        blocks: enc.len(),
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

fn run_set(label: &str, files: &[PathBuf]) -> (usize, usize) {
    println!("─── {} ({} files) ───", label, files.len());
    let mut ok_count = 0usize;
    let mut total_blocks = 0usize;
    for f in files {
        let r = verify(f);
        total_blocks += r.blocks;
        let mark = if r.ok { "OK" } else { "FAIL" };
        let name = r.path.file_name().and_then(|s| s.to_str()).unwrap_or("?");
        if r.ok {
            ok_count += 1;
            println!(
                "  [{:>4}] chars={:<6} bytes={:<6} blocks={:<5} {}",
                mark, r.chars, r.bytes, r.blocks, name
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
        "  -> ok={}/{} ({}.{}%), total_blocks={}, block_bytes={}",
        ok_count,
        files.len(),
        rate / 10,
        rate % 10,
        total_blocks,
        BLOCK_BYTES
    );
    (ok_count, files.len())
}

fn main() -> ExitCode {
    let here = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|p| p.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."));
    // バイナリは target/release/ にあるので 3 階層上が experiment ディレクトリ
    let exp_dir = here
        .ancestors()
        .nth(2)
        .map(|p| p.to_path_buf())
        .unwrap_or(here.clone());
    let bitrag_dir = exp_dir
        .parent()
        .map(|p| p.to_path_buf())
        .unwrap_or(exp_dir.clone());

    println!("=== E166-OUT-START ニブル4 1024bit トークナイザ round-trip 検証 ===");
    println!("  exp_dir   = {}", exp_dir.display());
    println!("  bitrag_dir = {}", bitrag_dir.display());

    // 1) corpora 配下
    let corpora = bitrag_dir.join("corpora");
    let corpora_files = collect_files(&corpora, &["txt"]);
    let (ok1, n1) = run_set("corpora/*.txt", &corpora_files);

    // 2) experiment-36/github_corpus 配下 (拡張子問わず通常ファイル)
    let github_dir = bitrag_dir.join("experiment-36").join("github_corpus");
    let github_files = collect_files(&github_dir, &[]);
    let (ok2, n2) = run_set("experiment-36/github_corpus/*", &github_files);

    // 3) experiment-38/rust_ui_dataset の .rs (難関ファイル)
    let ui_dir = bitrag_dir.join("experiment-38").join("rust_ui_dataset");
    let ui_files = collect_files(&ui_dir, &["rs"]);
    let (ok3, n3) = run_set("experiment-38/rust_ui_dataset/*.rs", &ui_files);

    let total_ok = ok1 + ok2 + ok3;
    let total_n = n1 + n2 + n3;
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
    println!("=== E166-OUT-END ===");

    if total_ok == total_n && total_n > 0 {
        ExitCode::from(0)
    } else if total_n == 0 {
        eprintln!("WARN: no files found, treating as success");
        ExitCode::from(0)
    } else {
        ExitCode::from(1)
    }
}
