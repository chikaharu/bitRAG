// E169: F-β Sign2 digram (隣接ペア統計 + 条件付きエントロピー + 相互情報量)
//
// 目的: P(X_i, X_{i+1}) を 4×4 行列で採取し、
//       H(X), H(Y|X), I(X;Y) を整数演算ベースの近似で報告する。
//       1.93 bit/値 (E167 マージナル) からどれだけ縮むかが圧縮可能性の上限。
//
// 注意: 公理 A0 遵守のため f32/f64 不使用。エントロピーは
//       「milli-bit (bit × 1000)」で整数固定小数として計算する。

use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use bitrag_core::iso::{bytes_to_sign2_block, words_to_bytes};
use bitrag_core::nibble4_tokenizer::{encode, Nibble4Token, BLOCK_BYTES};
use bitrag_core::sign2::{Sign2, Sign2Block, VALUES_PER_BLOCK};

const SCALE: u64 = 1_000_000; // 6 桁固定小数 (1.0 = 1_000_000)

// log2(x/SCALE) を整数近似で返す (x>0)。
// 結果も SCALE 倍の固定小数。負の方向は呼び出し側で打ち消す。
fn ilog2_q(x: u64) -> i64 {
    // log2 の整数 + 線形補間
    if x == 0 {
        return 0;
    }
    let mut k = 0i64;
    let mut v = x;
    while v >= 2 * SCALE {
        v /= 2;
        k += 1;
    }
    while v < SCALE {
        v *= 2;
        k -= 1;
    }
    // v ∈ [SCALE, 2*SCALE)、線形補間: log2(v/SCALE) ≈ (v - SCALE)/SCALE
    let frac = (v - SCALE) as i64; // 0..SCALE
    k * SCALE as i64 + frac
}

// p ∈ [0,1] (count/total を q 化したもの)。-p log2 p を SCALE^2 で返す → 後で /SCALE。
fn neg_p_log_p(count: u64, total: u64) -> i64 {
    if count == 0 || total == 0 {
        return 0;
    }
    let p_q = (count * SCALE) / total; // 0..SCALE
    if p_q == 0 {
        return 0;
    }
    let log_q = ilog2_q(p_q); // 負 (p<1 なら)
    // -p * log2(p) = -(p_q/SCALE) * (log_q/SCALE)
    let neg = -(p_q as i64) * log_q;
    neg / SCALE as i64
}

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

fn s_idx(s: Sign2) -> usize {
    match s {
        Sign2::Plus => 0,
        Sign2::Zero => 1,
        Sign2::Minus => 2,
        Sign2::Spare => 3,
    }
}

fn analyse(label: &str, files: &[PathBuf]) {
    println!("─── {} ({} files) ───", label, files.len());
    let mut marg = [0u64; 4];
    let mut joint = [[0u64; 4]; 4];
    let mut pair_total: u64 = 0;
    for f in files {
        let s = read_text(f);
        let blks = text_to_blocks(&s);
        for blk in &blks {
            let mut prev = s_idx(blk.get(0));
            marg[prev] += 1;
            for i in 1..VALUES_PER_BLOCK {
                let cur = s_idx(blk.get(i));
                marg[cur] += 1;
                joint[prev][cur] += 1;
                pair_total += 1;
                prev = cur;
            }
        }
    }
    let marg_total: u64 = marg.iter().sum();
    if marg_total == 0 {
        println!("  (空)");
        return;
    }
    println!("  marg_total = {}, pair_total = {}", marg_total, pair_total);

    // H(X) — マージナル
    let mut h_x: i64 = 0;
    for &c in &marg {
        h_x += neg_p_log_p(c, marg_total);
    }

    // H(X,Y) — 同時
    let mut h_xy: i64 = 0;
    for r in 0..4 {
        for c in 0..4 {
            h_xy += neg_p_log_p(joint[r][c], pair_total);
        }
    }

    // X 周辺 (隣接ペア左) と Y 周辺 (右)
    let mut row_sum = [0u64; 4];
    let mut col_sum = [0u64; 4];
    for r in 0..4 {
        for c in 0..4 {
            row_sum[r] += joint[r][c];
            col_sum[c] += joint[r][c];
        }
    }
    let mut h_x_pair: i64 = 0;
    let mut h_y_pair: i64 = 0;
    for i in 0..4 {
        h_x_pair += neg_p_log_p(row_sum[i], pair_total);
        h_y_pair += neg_p_log_p(col_sum[i], pair_total);
    }

    // I(X;Y) = H(X) + H(Y) - H(X,Y)  (隣接ペア限定)
    let mi: i64 = h_x_pair + h_y_pair - h_xy;
    // H(Y|X) = H(X,Y) - H(X)   (隣接ペア限定)
    let h_cond: i64 = h_xy - h_x_pair;

    let names = ["+", "0", "-", "*"];
    println!("  ▼ joint counts P(X_i, X_{{i+1}}):");
    print!("       ");
    for n in names {
        print!("    {:>9}", n);
    }
    println!();
    for r in 0..4 {
        print!("    {} :", names[r]);
        for c in 0..4 {
            let p = (joint[r][c] * 10000) / pair_total.max(1);
            print!("    {:>4}.{:02}%", p / 100, p % 100);
        }
        println!();
    }

    // SCALE^2 で割った milli-bit 表記
    let to_mbit = |q: i64| q / (SCALE as i64 / 1000); // /1000 → milli-bit
    println!("  ▼ エントロピー (mbit/値):");
    println!("    H(X)         = {} mbit  (= {} bit)", to_mbit(h_x), to_mbit(h_x) / 1000);
    println!("    H(X,Y) ペア = {} mbit", to_mbit(h_xy));
    println!("    H(Y|X) ペア = {} mbit", to_mbit(h_cond));
    println!("    I(X;Y) ペア = {} mbit  (= {} bit)", to_mbit(mi), to_mbit(mi) / 1000);
    let red_pct = (mi * 1000) / h_x_pair.max(1);
    println!("    ペア圧縮余地 = I/H(X) = {}.{}%", red_pct / 10, red_pct % 10);
}

fn main() -> ExitCode {
    let here = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|p| p.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."));
    let exp_dir = here.ancestors().nth(2).map(|p| p.to_path_buf()).unwrap_or(here.clone());
    let bitrag_dir = exp_dir.parent().map(|p| p.to_path_buf()).unwrap_or(exp_dir.clone());

    println!("=== E169-OUT-START F-β Sign2 digram + 条件付きエントロピー ===");
    analyse("corpora/*.txt", &collect_files(&bitrag_dir.join("corpora"), &["txt"]));
    analyse(
        "experiment-36/github_corpus/*",
        &collect_files(&bitrag_dir.join("experiment-36").join("github_corpus"), &[]),
    );
    analyse(
        "experiment-38/rust_ui_dataset/*.rs",
        &collect_files(&bitrag_dir.join("experiment-38").join("rust_ui_dataset"), &["rs"]),
    );
    println!("=== E169-OUT-END ===");
    ExitCode::from(0)
}
