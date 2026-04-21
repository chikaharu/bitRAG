// E170: F-γ ブロック間 XOR 零率 + popcount 分布
//
// 目的: 連続する 2 ブロックの XOR を取り、popcount=0 (= 完全反復) と
//       popcount 分布をコーパス別に採取する。
//       コードや英文の繰り返し構造 (空白・閉じカッコ・タグ) が
//       「零ブロック」として現れる前提を検証する。

use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use bitrag_core::iso::{sign2_block_to_bytes, bytes_to_sign2_block, words_to_bytes};
use bitrag_core::nibble4_tokenizer::{encode, Nibble4Token, BLOCK_BYTES};
use bitrag_core::sign2::Sign2Block;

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
                    || p.extension().and_then(|e| e.to_str()).map(|e| exts.contains(&e)).unwrap_or(false);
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

fn xor_popcount_bytes(a: &[u8; BLOCK_BYTES], b: &[u8; BLOCK_BYTES]) -> u32 {
    let mut s = 0u32;
    for i in 0..BLOCK_BYTES {
        s += (a[i] ^ b[i]).count_ones();
    }
    s
}

fn analyse(label: &str, files: &[PathBuf]) {
    println!("─── {} ({} files) ───", label, files.len());
    // popcount histogram (0..=1024) を 64 区間に bucketize
    const BUCKETS: usize = 65;
    let mut hist = vec![0u64; BUCKETS];
    let mut zero_blocks: u64 = 0;
    let mut pair_total: u64 = 0;
    let mut sum_pop: u64 = 0;
    let mut max_pop: u32 = 0;
    let mut min_pop: u32 = 1024;

    for f in files {
        let s = read_text(f);
        let blks = text_to_blocks(&s);
        if blks.len() < 2 {
            continue;
        }
        let bytes_seq: Vec<[u8; BLOCK_BYTES]> = blks.iter().map(sign2_block_to_bytes).collect();
        for w in bytes_seq.windows(2) {
            let p = xor_popcount_bytes(&w[0], &w[1]);
            pair_total += 1;
            sum_pop += p as u64;
            if p == 0 {
                zero_blocks += 1;
            }
            if p > max_pop {
                max_pop = p;
            }
            if p < min_pop {
                min_pop = p;
            }
            // bucket: 0..16,16..32,...,1024 → 65 区間 (16 刻み + zero)
            let b = ((p as usize) / 16).min(BUCKETS - 1);
            hist[b] += 1;
        }
    }
    if pair_total == 0 {
        println!("  (隣接ペア無し)");
        return;
    }
    let zero_pct = (zero_blocks * 10000) / pair_total;
    let mean = sum_pop / pair_total;
    println!("  pair_total = {}", pair_total);
    println!(
        "  popcount: min={} max={} mean={} (期待: 一様ランダムなら ≒ 512)",
        min_pop, max_pop, mean
    );
    println!(
        "  zero ブロック (popcount=0, 完全反復) = {} / {} = {}.{:02}%",
        zero_blocks,
        pair_total,
        zero_pct / 100,
        zero_pct % 100
    );
    // ヒストグラム (上位 8 バケット)
    let mut idx_sorted: Vec<usize> = (0..BUCKETS).collect();
    idx_sorted.sort_by(|a, b| hist[*b].cmp(&hist[*a]));
    println!("  ▼ popcount バケット top 8 (16bit 刻み):");
    for &b in idx_sorted.iter().take(8) {
        let lo = b * 16;
        let hi = lo + 15;
        let pct = (hist[b] * 10000) / pair_total;
        println!(
            "    [{:>4}..{:>4}]: {:>9} ({}.{:02}%)",
            lo, hi.min(1024), hist[b],
            pct / 100, pct % 100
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

    println!("=== E170-OUT-START F-γ ブロック間 XOR 零率 + popcount 分布 ===");
    analyse("corpora/*.txt", &collect_files(&bitrag_dir.join("corpora"), &["txt"]));
    analyse(
        "experiment-36/github_corpus/*",
        &collect_files(&bitrag_dir.join("experiment-36").join("github_corpus"), &[]),
    );
    analyse(
        "experiment-38/rust_ui_dataset/*.rs",
        &collect_files(&bitrag_dir.join("experiment-38").join("rust_ui_dataset"), &["rs"]),
    );
    println!("=== E170-OUT-END ===");
    ExitCode::from(0)
}
