/// E115-REPAIR-COMPILE: 行レベル KEEP/DELETE → .rs 再構成 → rustc 通過率
///
/// 順序保持できる粒度として「行」を採用 (gram は順序を持たない)。
///
/// 各 buggy 行について二値ラベル:
///   KEEP   = trim 後の行が gold の trim 行集合に含まれる
///   DELETE = それ以外
///
/// per-line 256-bit char-bigram signature → XCORR baseline
/// leave-one-pair-out で予測し、buggy のうち KEEP と判定された行を順序保持で連結 → tmp/.rs
/// 4 つの再構成戦略を rustc で実コンパイル比較:
///   T0. buggy 原本               (ベースライン下限)
///   T1. gold 原本                (上限)
///   T2. ORACLE  : 真ラベル KEEP のみ連結 (deletion-only 上限)
///   T3. PRED    : モデル予測 KEEP のみ連結
///
/// pair × 戦略 表を出力 + 通過率集計

use std::collections::HashSet;
use std::fs;
use std::path::PathBuf;
use std::process::{Command, Stdio};

const NW: usize = 4;
const NBITS: usize = NW * 64;
const OUT_DIR: &str = "artifacts/bitrag/experiment-115/results";
const TMP_DIR: &str = "artifacts/bitrag/experiment-115/srctarget/repair_compile";

const PAIRS: &[&str] = &[
    "type-ascription", "typeid-consistency", "type-check-defaults",
    "type-unsatisfiable", "verbose",
];
const BUGGY_DIR: &str = "artifacts/bitrag/experiment-38/rust_ui_dataset";
const GOLD_DIR:  &str = "artifacts/bitrag/experiment-59/gold";

fn fnv64(b: &[u8]) -> u64 { let mut h: u64 = 0xcbf29ce484222325; for &c in b { h ^= c as u64; h = h.wrapping_mul(0x100000001b3); } h }

/// 行 → 256-bit char-bigram signature
fn line_bitset(line: &str) -> [u64; NW] {
    let mut bs = [0u64; NW];
    let chars: Vec<char> = line.chars().collect();
    if chars.is_empty() { return bs; }
    if chars.len() < 2 {
        let bit = (fnv64(line.as_bytes()) as usize) % NBITS;
        bs[bit/64] |= 1u64 << (bit%64); return bs;
    }
    for i in 0..chars.len()-1 {
        let s: String = chars[i..i+2].iter().collect();
        let bit = (fnv64(s.as_bytes()) as usize) % NBITS;
        bs[bit/64] |= 1u64 << (bit%64);
    }
    bs
}
#[inline]
fn and_pop(a: &[u64; NW], b: &[u64; NW]) -> u32 {
    let mut s = 0u32; for i in 0..NW { s += (a[i] & b[i]).count_ones(); } s
}
fn col_sum(rows: &[[u64; NW]]) -> Vec<u32> {
    let mut s = vec![0u32; NBITS];
    for r in rows { for b in 0..NBITS { if (r[b/64] >> (b%64)) & 1 == 1 { s[b] += 1; } } }
    s
}
fn idf2(df: &[u32], n: u32) -> Vec<u32> {
    let mut v = vec![0u32; NBITS];
    for b in 0..NBITS {
        if df[b] == 0 { continue; }
        let r = n.max(1) / df[b].max(1);
        if r <= 1 { continue; }
        let l = 31 - r.leading_zeros();
        v[b] = l * l;
    }
    v
}
fn xcorr(x: &[u64; NW], w: &[u32], agg: &[u32]) -> u128 {
    let mut s: u128 = 0;
    for word in 0..NW {
        let mut wv = x[word];
        while wv != 0 {
            let j = wv.trailing_zeros() as usize;
            let b = word*64 + j;
            s += (w[b] as u128) * (agg[b] as u128);
            wv &= wv - 1;
        }
    }
    s
}

/// rustc lib コンパイル → (pass, err_lines, first_error)
fn rustc_check(path: &PathBuf) -> (bool, usize, String) {
    let tmp_out = PathBuf::from(TMP_DIR).join("out");
    fs::create_dir_all(&tmp_out).ok();
    let out = Command::new("rustc")
        .args(["--edition=2021","--crate-type","lib","--emit=metadata","-A","warnings","--out-dir"])
        .arg(&tmp_out)
        .arg(path)
        .stdout(Stdio::null()).stderr(Stdio::piped())
        .output();
    match out {
        Ok(o) => {
            let pass = o.status.success();
            let err = String::from_utf8_lossy(&o.stderr).to_string();
            let first = err.lines().find(|l| l.starts_with("error")).unwrap_or("").chars().take(120).collect::<String>();
            (pass, err.lines().count(), first)
        }
        Err(e) => (false, 0, format!("spawn err: {e}")),
    }
}

fn main() {
    fs::create_dir_all(OUT_DIR).unwrap();
    fs::create_dir_all(TMP_DIR).unwrap();
    println!("=== E115-REPAIR-COMPILE-OUT-START ===");
    println!("# E115-REPAIR-COMPILE: 行レベル KEEP/DELETE → 再構成 → rustc 通過率\n");

    // ── 1. 全ペアの行データ
    struct PairData {
        name: String,
        buggy_lines: Vec<String>,
        labels: Vec<bool>,    // is_keep per buggy line
        bsets: Vec<[u64; NW]>,
    }
    let mut pairs: Vec<PairData> = Vec::new();
    for &name in PAIRS {
        let buggy = fs::read_to_string(format!("{BUGGY_DIR}/{name}.rs")).unwrap();
        let gold  = fs::read_to_string(format!("{GOLD_DIR}/{name}.rs")).unwrap();
        let gold_set: HashSet<String> = gold.lines().map(|l| l.trim().to_string()).collect();
        let blines: Vec<String> = buggy.lines().map(|s| s.to_string()).collect();
        let labels: Vec<bool> = blines.iter().map(|l| gold_set.contains(l.trim())).collect();
        let bsets: Vec<[u64; NW]> = blines.iter().map(|l| line_bitset(l.trim())).collect();
        let n_keep = labels.iter().filter(|&&v| v).count();
        println!("{:25} 行数={:4} KEEP(in gold)={:4} DELETE={:4}", name, blines.len(), n_keep, blines.len()-n_keep);
        pairs.push(PairData{ name: name.to_string(), buggy_lines: blines, labels, bsets });
    }
    println!();

    // ── 2. 各 pair について再構成 + コンパイル
    let strategies = ["T0.buggy", "T1.gold", "T2.oracle", "T3.pred"];
    let mut pass_counts = vec![0u32; strategies.len()];
    let mut total_eval = 0u32;

    println!("## 再構成 + rustc 結果\n");
    println!("| pair | strategy | n_lines_out | rustc | first_error |");
    println!("|------|----------|-------------|-------|-------------|");

    let mut all_rows: Vec<(String, String, usize, bool, String)> = Vec::new();

    for hold in 0..pairs.len() {
        // ── train: 4 pairs の (bset, label)
        let mut keep_bs: Vec<[u64; NW]> = Vec::new();
        let mut del_bs: Vec<[u64; NW]> = Vec::new();
        for (i, p) in pairs.iter().enumerate() {
            if i == hold { continue; }
            for (bs, &lab) in p.bsets.iter().zip(p.labels.iter()) {
                if lab { keep_bs.push(*bs); } else { del_bs.push(*bs); }
            }
        }
        let nk = keep_bs.len() as u128;
        let nd = del_bs.len() as u128;
        let agg_k = col_sum(&keep_bs);
        let agg_d = col_sum(&del_bs);
        let mut df = vec![0u32; NBITS];
        for b in 0..NBITS { df[b] = agg_k[b] + agg_d[b]; }
        let n_train = (nk + nd) as u32;
        let weight = idf2(&df, n_train);

        let p = &pairs[hold];

        // ── 4 戦略のソース生成
        // T0: buggy 原本
        let src_t0 = p.buggy_lines.join("\n");
        // T1: gold 原本
        let src_t1 = fs::read_to_string(format!("{GOLD_DIR}/{}.rs", p.name)).unwrap();
        // T2: ORACLE — 真ラベル KEEP のみ
        let src_t2: String = p.buggy_lines.iter().zip(p.labels.iter())
            .filter(|(_, &lab)| lab).map(|(l, _)| l.clone()).collect::<Vec<_>>().join("\n");
        // T3: PRED — モデル予測
        let mut src_t3_lines: Vec<String> = Vec::new();
        for (line, bs) in p.buggy_lines.iter().zip(p.bsets.iter()) {
            // 空白行は常に KEEP (構造保持)
            if line.trim().is_empty() { src_t3_lines.push(line.clone()); continue; }
            let sk = xcorr(bs, &weight, &agg_k);
            let sd = xcorr(bs, &weight, &agg_d);
            let pred_keep = sk * nd > sd * nk;
            if pred_keep { src_t3_lines.push(line.clone()); }
        }
        let src_t3 = src_t3_lines.join("\n");

        for (si, (sname, src)) in strategies.iter().zip([&src_t0, &src_t1, &src_t2, &src_t3].iter()).enumerate() {
            let path = PathBuf::from(TMP_DIR).join(format!("{}__{}.rs", p.name, sname.replace('.', "_")));
            fs::write(&path, src).unwrap();
            let (pass, _el, fe) = rustc_check(&path);
            let n_lines_out = src.lines().count();
            println!("| {} | {} | {} | {} | {} |",
                p.name, sname, n_lines_out,
                if pass {"✅"} else {"❌"},
                fe.replace('|', "/").chars().take(80).collect::<String>());
            if pass { pass_counts[si] += 1; }
            all_rows.push((p.name.clone(), sname.to_string(), n_lines_out, pass, fe));
        }
        total_eval += 1;
    }

    println!("\n## 集計 — 通過率\n");
    println!("| strategy | pass | total | rate |");
    println!("|----------|------|-------|------|");
    for (i, s) in strategies.iter().enumerate() {
        let rate = pass_counts[i] as f64 / total_eval as f64;
        println!("| {} | {} | {} | **{:.2}** |", s, pass_counts[i], total_eval, rate);
    }

    // typeid-consistency 除外集計 (aux crate 欠落で gold 自体 fail)
    let exc = "typeid-consistency";
    let mut pc2 = vec![0u32; strategies.len()];
    let mut tot2 = 0u32;
    for (i, _) in strategies.iter().enumerate() {
        let mut any = false;
        for r in &all_rows {
            if r.0 == exc { continue; }
            if r.1 == strategies[i] {
                if r.3 { pc2[i] += 1; }
                any = true;
            }
        }
        if i == 0 && any { tot2 = all_rows.iter().filter(|r| r.0 != exc && r.1 == strategies[0]).count() as u32; }
    }
    println!("\n## 通過率 ({} 除外、aux crate 欠落のため)\n", exc);
    println!("| strategy | pass | total | rate |");
    println!("|----------|------|-------|------|");
    for (i, s) in strategies.iter().enumerate() {
        let rate = pc2[i] as f64 / tot2 as f64;
        println!("| {} | {} | {} | **{:.2}** |", s, pc2[i], tot2, rate);
    }

    // Markdown 保存
    let mut md = String::new();
    md.push_str("# E115-REPAIR-COMPILE — 行レベル再構成 + rustc 通過率\n\n## 通過率\n\n| strategy | pass | total | rate |\n|---|---|---|---|\n");
    for (i, s) in strategies.iter().enumerate() {
        md.push_str(&format!("| {} | {} | {} | **{:.2}** |\n", s, pass_counts[i], total_eval, pass_counts[i] as f64 / total_eval as f64));
    }
    md.push_str(&format!("\n## 通過率 ({} 除外)\n\n| strategy | pass | total | rate |\n|---|---|---|---|\n", exc));
    for (i, s) in strategies.iter().enumerate() {
        md.push_str(&format!("| {} | {} | {} | **{:.2}** |\n", s, pc2[i], tot2, pc2[i] as f64 / tot2 as f64));
    }
    md.push_str("\n## 詳細\n\n| pair | strategy | lines | pass | first_error |\n|---|---|---|---|---|\n");
    for r in &all_rows {
        md.push_str(&format!("| {} | {} | {} | {} | {} |\n", r.0, r.1, r.2, if r.3 {"✅"} else {"❌"}, r.4.replace('|', "/")));
    }
    fs::write(format!("{OUT_DIR}/repair_compile.md"), md).unwrap();

    println!("\n保存: {OUT_DIR}/repair_compile.md");
    println!("=== E115-REPAIR-COMPILE-OUT-END ===");
}
