// E168: F-α 位置別 Sign2 ヒストグラム
//
// 目的: 1024bit ブロック内の 512 位置それぞれで Sign2 値の出現分布を採取し、
//       「nibble4 終端タグ位置 (508..511) は他位置と統計が違う」「ASCII 高位 bit 位置は
//       Spare/Minus が極端に少ない」等を統計的に再発見する。
//
// 出力: corpus 別に
//        - 全 512 位置の {P/Z/M/S} カウント
//        - 偏り上位 16 位置 (max-min 比) を抜粋
//        - byte 127 (位置 508..511) のサマリ

use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use bitrag_core::iso::{bytes_to_sign2_block, words_to_bytes};
use bitrag_core::nibble4_tokenizer::{encode, Nibble4Token, BLOCK_BYTES};
use bitrag_core::sign2::{Sign2, Sign2Block, VALUES_PER_BLOCK};

fn token_to_bytes(t: &Nibble4Token) -> [u8; BLOCK_BYTES] {
    let mut w = [0u64; 16];
    w.copy_from_slice(&t.0);
    words_to_bytes(&w)
}

fn text_to_blocks(text: &str) -> Vec<Sign2Block> {
    encode(text)
        .iter()
        .map(|t| bytes_to_sign2_block(&token_to_bytes(t)))
        .collect()
}

fn collect_files(dir: &Path, exts: &[&str]) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Ok(read) = fs::read_dir(dir) {
        for ent in read.flatten() {
            let p = ent.path();
            if p.is_file() {
                let take = exts.is_empty()
                    || p.extension()
                        .and_then(|e| e.to_str())
                        .map(|e| exts.contains(&e))
                        .unwrap_or(false);
                if take {
                    out.push(p);
                }
            }
        }
    }
    out.sort();
    out
}

fn read_text(p: &Path) -> String {
    let raw = fs::read(p).unwrap_or_default();
    match std::str::from_utf8(&raw) {
        Ok(t) => t.to_string(),
        Err(_) => String::from_utf8_lossy(&raw).into_owned(),
    }
}

fn sign2_idx(s: Sign2) -> usize {
    match s {
        Sign2::Plus => 0,
        Sign2::Zero => 1,
        Sign2::Minus => 2,
        Sign2::Spare => 3,
    }
}

fn analyse(label: &str, files: &[PathBuf]) {
    println!("─── {} ({} files) ───", label, files.len());
    let mut hist = vec![[0u64; 4]; VALUES_PER_BLOCK];
    let mut block_count: u64 = 0;
    for f in files {
        let s = read_text(f);
        let blks = text_to_blocks(&s);
        block_count += blks.len() as u64;
        for blk in &blks {
            for pos in 0..VALUES_PER_BLOCK {
                hist[pos][sign2_idx(blk.get(pos))] += 1;
            }
        }
    }
    if block_count == 0 {
        println!("  (空)");
        return;
    }
    println!("  block_count = {}", block_count);

    // 偏り指標 = max - min の出現比 (4 値中)
    let mut bias: Vec<(usize, u64)> = (0..VALUES_PER_BLOCK)
        .map(|pos| {
            let h = hist[pos];
            let mx = *h.iter().max().unwrap();
            let mn = *h.iter().min().unwrap();
            (pos, mx - mn)
        })
        .collect();
    bias.sort_by(|a, b| b.1.cmp(&a.1));

    println!("  ▼ 偏り上位 16 位置 (max-min in counts):");
    for &(pos, _) in bias.iter().take(16) {
        let h = hist[pos];
        let total = h[0] + h[1] + h[2] + h[3];
        let pct = |c: u64| (c * 1000) / total.max(1);
        println!(
            "    pos {:>3} (byte {:>3}, slot {}): +={:>3}.{}% 0={:>3}.{}% -={:>3}.{}% *={:>3}.{}%",
            pos,
            pos / 4,
            pos % 4,
            pct(h[0]) / 10, pct(h[0]) % 10,
            pct(h[1]) / 10, pct(h[1]) % 10,
            pct(h[2]) / 10, pct(h[2]) % 10,
            pct(h[3]) / 10, pct(h[3]) % 10,
        );
    }

    // nibble4 終端タグ領域 (byte 127 = pos 508..511) のサマリ
    println!("  ▼ nibble4 終端タグ領域 (byte 127, pos 508..511):");
    for pos in 508..512 {
        let h = hist[pos];
        let total = h[0] + h[1] + h[2] + h[3];
        let pct = |c: u64| (c * 1000) / total.max(1);
        println!(
            "    pos {:>3} slot {}: +={:>3}.{}% 0={:>3}.{}% -={:>3}.{}% *={:>3}.{}%",
            pos, pos % 4,
            pct(h[0]) / 10, pct(h[0]) % 10,
            pct(h[1]) / 10, pct(h[1]) % 10,
            pct(h[2]) / 10, pct(h[2]) % 10,
            pct(h[3]) / 10, pct(h[3]) % 10,
        );
    }

    // ASCII 高位 bit 位置 (byte の上位 nibble の上位 bit ペア = pos 4i+2, 4i+3) を 4 サンプル
    println!("  ▼ ASCII 高位 bit 領域サンプル (pos 2,3,6,7,10,11):");
    for &pos in &[2usize, 3, 6, 7, 10, 11] {
        let h = hist[pos];
        let total = h[0] + h[1] + h[2] + h[3];
        let pct = |c: u64| (c * 1000) / total.max(1);
        println!(
            "    pos {:>3}: +={:>3}.{}% 0={:>3}.{}% -={:>3}.{}% *={:>3}.{}%",
            pos,
            pct(h[0]) / 10, pct(h[0]) % 10,
            pct(h[1]) / 10, pct(h[1]) % 10,
            pct(h[2]) / 10, pct(h[2]) % 10,
            pct(h[3]) / 10, pct(h[3]) % 10,
        );
    }
}

fn main() -> ExitCode {
    let here = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|p| p.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."));
    let exp_dir = here.ancestors().nth(2).map(|p| p.to_path_buf()).unwrap_or(here.clone());
    let bitrag_dir = exp_dir.parent().map(|p| p.to_path_buf()).unwrap_or(exp_dir.clone());

    println!("=== E168-OUT-START F-α 位置別 Sign2 ヒストグラム ===");
    analyse("corpora/*.txt", &collect_files(&bitrag_dir.join("corpora"), &["txt"]));
    analyse(
        "experiment-36/github_corpus/*",
        &collect_files(&bitrag_dir.join("experiment-36").join("github_corpus"), &[]),
    );
    analyse(
        "experiment-38/rust_ui_dataset/*.rs",
        &collect_files(&bitrag_dir.join("experiment-38").join("rust_ui_dataset"), &["rs"]),
    );
    println!("=== E168-OUT-END ===");
    ExitCode::from(0)
}
