// E171: F-δ Spare チャネル抽出 (意味の影)
//
// 目的: 各 Sign2Block から「位置 i で値 == Spare(11)」を 1 とする
//       512 bit マスクを取り出し、その配置パターンを統計化する。
//       Spare は 4→3 写像の余剰であり、ASCII 文字境界 / UTF-8 多バイト先頭 /
//       制御文字位置などを直接マスクするはず。
//
// 出力: コーパス別に
//        - Spare 1 ビット出現率 (≒ E167 の 15.7% を再確認)
//        - run-length 統計 (連続 Spare の長さ分布)
//        - Spare マスクを再度 [u8;64] にパックし、パック後 byte の popcount 分布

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

/// Spare マスク = 512 bit。bit i = 1 iff blk[i] == Spare。byte 配列 64 個に詰める。
fn extract_spare_mask(blk: &Sign2Block) -> [u8; 64] {
    let mut out = [0u8; 64];
    for i in 0..VALUES_PER_BLOCK {
        if matches!(blk.get(i), Sign2::Spare) {
            let byte_i = i / 8;
            let bit_i = i % 8;
            out[byte_i] |= 1u8 << bit_i;
        }
    }
    out
}

fn analyse(label: &str, files: &[PathBuf]) {
    println!("─── {} ({} files) ───", label, files.len());
    let mut spare_count: u64 = 0;
    let mut total_values: u64 = 0;
    let mut block_count: u64 = 0;

    // run-length: 連続 Spare の長さ分布 (1..=16, それ以上は 17 にクリップ)
    let mut run_hist = [0u64; 18];

    // packed マスクの byte popcount 分布 (0..=8)
    let mut pop_hist = [0u64; 9];
    let mut packed_byte_total: u64 = 0;
    let mut zero_mask_blocks: u64 = 0;
    let mut full_mask_blocks: u64 = 0;

    for f in files {
        let s = read_text(f);
        let blks = text_to_blocks(&s);
        for blk in &blks {
            block_count += 1;
            // 出現率 + run-length
            let mut run = 0usize;
            let mut spares_in_block: u64 = 0;
            for i in 0..VALUES_PER_BLOCK {
                total_values += 1;
                if matches!(blk.get(i), Sign2::Spare) {
                    spare_count += 1;
                    spares_in_block += 1;
                    run += 1;
                } else if run > 0 {
                    let idx = run.min(17);
                    run_hist[idx] += 1;
                    run = 0;
                }
            }
            if run > 0 {
                let idx = run.min(17);
                run_hist[idx] += 1;
            }
            if spares_in_block == 0 {
                zero_mask_blocks += 1;
            }
            if spares_in_block == VALUES_PER_BLOCK as u64 {
                full_mask_blocks += 1;
            }
            // packed mask
            let mask = extract_spare_mask(blk);
            for b in mask {
                let p = b.count_ones() as usize;
                pop_hist[p] += 1;
                packed_byte_total += 1;
            }
        }
    }
    if total_values == 0 {
        println!("  (空)");
        return;
    }
    let rate = (spare_count * 10000) / total_values;
    println!(
        "  block_count = {}, total_values = {}, spare = {} ({}.{:02}%)",
        block_count, total_values, spare_count, rate / 100, rate % 100
    );
    let zr = (zero_mask_blocks * 10000) / block_count.max(1);
    let fr = (full_mask_blocks * 10000) / block_count.max(1);
    println!(
        "  Spare 全無ブロック: {} ({}.{:02}%) / Spare 全埋ブロック: {} ({}.{:02}%)",
        zero_mask_blocks, zr / 100, zr % 100,
        full_mask_blocks, fr / 100, fr % 100
    );

    println!("  ▼ Spare run-length 分布 (連続長 → 出現回数):");
    let runs_total: u64 = run_hist.iter().sum();
    for len in 1..=17 {
        if run_hist[len] == 0 {
            continue;
        }
        let pct = (run_hist[len] * 10000) / runs_total.max(1);
        let label = if len == 17 { ">=17".to_string() } else { format!("{}", len) };
        println!(
            "    len={:>4}: {:>9} ({}.{:02}%)",
            label, run_hist[len], pct / 100, pct % 100
        );
    }

    println!("  ▼ Spare マスク packed byte popcount 分布 (0..=8):");
    for k in 0..=8 {
        let pct = (pop_hist[k] * 10000) / packed_byte_total.max(1);
        println!("    pop={}: {:>9} ({}.{:02}%)", k, pop_hist[k], pct / 100, pct % 100);
    }
}

fn main() -> ExitCode {
    let here = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|p| p.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."));
    let exp_dir = here.ancestors().nth(2).map(|p| p.to_path_buf()).unwrap_or(here.clone());
    let bitrag_dir = exp_dir.parent().map(|p| p.to_path_buf()).unwrap_or(exp_dir.clone());

    println!("=== E171-OUT-START F-δ Spare チャネル抽出 ===");
    analyse("corpora/*.txt", &collect_files(&bitrag_dir.join("corpora"), &["txt"]));
    analyse(
        "experiment-36/github_corpus/*",
        &collect_files(&bitrag_dir.join("experiment-36").join("github_corpus"), &[]),
    );
    analyse(
        "experiment-38/rust_ui_dataset/*.rs",
        &collect_files(&bitrag_dir.join("experiment-38").join("rust_ui_dataset"), &["rs"]),
    );
    println!("=== E171-OUT-END ===");
    ExitCode::from(0)
}
