/// E115-REPAIR-XCORR: 実験22/23 の shift+popcount 相互相関を Rust 行修復へ
///
/// 背景:
///   E115-REPAIR-GOLD (T4) は popcount(A & B) (= xcorr[0]) で pool 最近傍置換 → .00 pass
///   実験22/23 によれば xcorr[k] = popcount(A & (B << k)) で
///   「隣接 gram ずれ」を吸収できる → 「ほぼ同じだが 1 トークン違う行」が拾えるはず
///
/// 検証仮説:
///   H1. xcorr の K を増やすと pool 内に「修正候補に近い行」が見つかりやすくなる
///   H2. K∈{0,1,2,3} で pred_gold の jaccard / pass が改善する
///   H3. 過度の K は「全く別の行」まで拾い、構造をさらに破壊する (劣化)
///
/// 戦略:
///   各 buggy 行の bitset bs について、削除予測なら pool で
///       sim(p) = max_{k∈[-K,K]} popcount(bs & rot_k(pbs))
///   が最大の p を選ぶ。閾値 ≥ ceil(0.7 × pop(bs)) で置換 / それ未満は削除。
///   左右シフトは bitset を 256bit 整数として論理シフト (循環でなく境界ゼロ詰め)
///
/// 評価軸:
///   K∈{0,1,2,3} × 5 ペア (typeid 除外で 4 ペア)
///   - rustc 通過率
///   - 行集合 Jaccard vs gold
///   - composite = rate × jaccard
///   - typeid 除外の集計

use std::collections::HashSet;
use std::fs;
use std::path::PathBuf;
use std::process::{Command, Stdio};

const NW: usize = 4;
const NBITS: usize = NW * 64;
const OUT_DIR: &str = "artifacts/bitrag/experiment-115/results";
const TMP_DIR: &str = "artifacts/bitrag/experiment-115/srctarget/repair_xcorr";
const PAIRS: &[&str] = &[
    "type-ascription", "typeid-consistency", "type-check-defaults",
    "type-unsatisfiable", "verbose",
];
const BUGGY_DIR: &str = "artifacts/bitrag/experiment-38/rust_ui_dataset";
const GOLD_DIR:  &str = "artifacts/bitrag/experiment-59/gold";
const CORPUS_DIR: &str = "artifacts/bitrag/experiment-36/github_corpus";
const KS: &[usize] = &[0, 1, 2, 3];

fn fnv64(b: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for &c in b { h ^= c as u64; h = h.wrapping_mul(0x100000001b3); }
    h
}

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
fn pop(a: &[u64; NW]) -> u32 {
    let mut s = 0u32; for i in 0..NW { s += a[i].count_ones(); } s
}

/// 256bit を左 k bit シフト (上位を捨てる、下位ゼロ埋め)
fn shl(a: &[u64; NW], k: usize) -> [u64; NW] {
    let mut r = [0u64; NW];
    if k >= NBITS { return r; }
    let word = k / 64;
    let bit  = k % 64;
    for i in (word..NW).rev() {
        let lo = a[i - word] << bit;
        let hi = if bit > 0 && i - word > 0 { a[i - word - 1] >> (64 - bit) } else { 0 };
        r[i] = lo | hi;
    }
    r
}
/// 256bit を右 k bit シフト
fn shr(a: &[u64; NW], k: usize) -> [u64; NW] {
    let mut r = [0u64; NW];
    if k >= NBITS { return r; }
    let word = k / 64;
    let bit  = k % 64;
    for i in 0..(NW - word) {
        let lo = a[i + word] >> bit;
        let hi = if bit > 0 && i + word + 1 < NW { a[i + word + 1] << (64 - bit) } else { 0 };
        r[i] = lo | hi;
    }
    r
}
#[inline]
fn and_pop(a: &[u64; NW], b: &[u64; NW]) -> u32 {
    let mut s = 0u32; for i in 0..NW { s += (a[i] & b[i]).count_ones(); } s
}

/// xcorr_max[K] = max_{k=-K..=K} popcount(a & shift_k(b))
fn xcorr_max(a: &[u64; NW], b: &[u64; NW], k_max: usize) -> u32 {
    let mut best = and_pop(a, b);
    for k in 1..=k_max {
        let s1 = and_pop(a, &shl(b, k));
        let s2 = and_pop(a, &shr(b, k));
        if s1 > best { best = s1; }
        if s2 > best { best = s2; }
    }
    best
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
fn xcorr_keep_score(x: &[u64; NW], w: &[u32], agg: &[u32]) -> u128 {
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

fn list_rs(dir: &str) -> Vec<PathBuf> {
    let mut out = Vec::new();
    fn walk(dir: &PathBuf, out: &mut Vec<PathBuf>) {
        if let Ok(entries) = fs::read_dir(dir) {
            for e in entries.flatten() {
                let p = e.path();
                if p.is_dir() { walk(&p, out); }
                else if p.extension().map(|s| s == "rs").unwrap_or(false) { out.push(p); }
            }
        }
    }
    walk(&PathBuf::from(dir), &mut out);
    out.sort(); out
}

fn rustc_check(path: &PathBuf) -> (bool, String) {
    let tmp_out = PathBuf::from(TMP_DIR).join("out");
    fs::create_dir_all(&tmp_out).ok();
    let out = Command::new("rustc")
        .args(["--edition=2021","--crate-type","lib","--emit=metadata","-A","warnings","--out-dir"])
        .arg(&tmp_out).arg(path)
        .stdout(Stdio::null()).stderr(Stdio::piped())
        .output();
    match out {
        Ok(o) => {
            let pass = o.status.success();
            let err = String::from_utf8_lossy(&o.stderr).to_string();
            let first = err.lines().find(|l| l.starts_with("error")).unwrap_or("").chars().take(80).collect::<String>();
            (pass, first)
        }
        Err(e) => (false, format!("spawn err: {e}")),
    }
}

fn main() {
    fs::create_dir_all(OUT_DIR).unwrap();
    fs::create_dir_all(TMP_DIR).unwrap();
    println!("=== E115-REPAIR-XCORR-OUT-START ===");
    println!("# E115-REPAIR-XCORR: shift+popcount 相互相関による pool 置換修復\n");
    println!("実験22/23 由来: xcorr[k] = popcount(A & (B<<k))  K∈{:?}\n", KS);

    struct PairData {
        name: String,
        buggy_lines: Vec<String>,
        gold_lines: Vec<String>,
        labels: Vec<bool>,
        bsets: Vec<[u64; NW]>,
        gold_set: HashSet<String>,
    }
    let mut pairs: Vec<PairData> = Vec::new();
    for &name in PAIRS {
        let buggy = fs::read_to_string(format!("{BUGGY_DIR}/{name}.rs")).unwrap();
        let gold  = fs::read_to_string(format!("{GOLD_DIR}/{name}.rs")).unwrap();
        let gold_set: HashSet<String> = gold.lines().map(|l| l.trim().to_string()).collect();
        let blines: Vec<String> = buggy.lines().map(|s| s.to_string()).collect();
        let glines: Vec<String> = gold.lines().map(|s| s.to_string()).collect();
        let labels: Vec<bool> = blines.iter().map(|l| gold_set.contains(l.trim())).collect();
        let bsets: Vec<[u64; NW]> = blines.iter().map(|l| line_bitset(l.trim())).collect();
        pairs.push(PairData{ name: name.to_string(), buggy_lines: blines, gold_lines: glines, labels, bsets, gold_set });
    }

    let mut corpus_pool: Vec<(String, [u64; NW])> = Vec::new();
    for p in list_rs(CORPUS_DIR) {
        if let Ok(s) = fs::read_to_string(&p) {
            for line in s.lines() {
                let t = line.trim();
                if t.is_empty() || t.len() < 5 { continue; }
                corpus_pool.push((line.to_string(), line_bitset(t)));
            }
        }
    }
    println!("corpus 行プール: {} 行 (35 .rs)\n", corpus_pool.len());

    println!("## K 別集計 (typeid-consistency 除外)\n");
    println!("| K | pass/4 | rate | avg jaccard | composite |");
    println!("|---|--------|------|-------------|-----------|");

    let mut summary_rows: Vec<(usize, u32, f64, f64)> = Vec::new();
    let mut detail_md = String::new();
    detail_md.push_str("\n## 詳細 (per K, per pair)\n\n| K | pair | LOC | pass | jaccard | first_error |\n|---|------|-----|------|---------|-------------|\n");

    for &k_max in KS {
        let mut pass_cnt = 0u32;
        let mut jacc_sum = 0f64;
        let mut total = 0u32;

        for hold in 0..pairs.len() {
            let mut keep_bs: Vec<[u64; NW]> = Vec::new();
            let mut del_bs:  Vec<[u64; NW]> = Vec::new();
            let mut pool: Vec<(String, [u64; NW])> = corpus_pool.clone();
            for (i, p) in pairs.iter().enumerate() {
                if i == hold { continue; }
                for (bs, &lab) in p.bsets.iter().zip(p.labels.iter()) {
                    if lab { keep_bs.push(*bs); } else { del_bs.push(*bs); }
                }
                for line in &p.gold_lines {
                    let t = line.trim();
                    if t.is_empty() || t.len() < 5 { continue; }
                    pool.push((line.clone(), line_bitset(t)));
                }
            }
            let nk = keep_bs.len() as u128;
            let nd = del_bs.len() as u128;
            let agg_k = col_sum(&keep_bs);
            let agg_d = col_sum(&del_bs);
            let mut df = vec![0u32; NBITS];
            for b in 0..NBITS { df[b] = agg_k[b] + agg_d[b]; }
            let weight = idf2(&df, (nk + nd) as u32);

            let p = &pairs[hold];

            // T_xcorr_K: KEEP/DELETE 予測 + DELETE は pool xcorr_max で置換
            let mut out_lines: Vec<String> = Vec::new();
            for (line, bs) in p.buggy_lines.iter().zip(p.bsets.iter()) {
                if line.trim().is_empty() { out_lines.push(line.clone()); continue; }
                let sk = xcorr_keep_score(bs, &weight, &agg_k);
                let sd = xcorr_keep_score(bs, &weight, &agg_d);
                let pred_keep = sk * nd > sd * nk;
                if pred_keep { out_lines.push(line.clone()); }
                else {
                    let pop_b = pop(bs);
                    if pop_b == 0 { continue; }
                    let threshold = (pop_b * 7 + 9) / 10;
                    let mut best_sim: u32 = 0;
                    let mut best_idx: Option<usize> = None;
                    for (idx, (_, pbs)) in pool.iter().enumerate() {
                        let s = xcorr_max(bs, pbs, k_max);
                        if s > best_sim { best_sim = s; best_idx = Some(idx); }
                    }
                    if best_sim >= threshold {
                        if let Some(idx) = best_idx { out_lines.push(pool[idx].0.clone()); }
                    }
                }
            }
            let src = out_lines.join("\n");
            let path = PathBuf::from(TMP_DIR).join(format!("K{}_{}.rs", k_max, p.name));
            fs::write(&path, &src).unwrap();
            let (pass, fe) = rustc_check(&path);
            let pred_set: HashSet<String> = src.lines().map(|l| l.trim().to_string()).collect();
            let inter = pred_set.intersection(&p.gold_set).count() as f64;
            let union = pred_set.union(&p.gold_set).count() as f64;
            let jacc = if union > 0.0 { inter / union } else { 0.0 };
            let loc = src.lines().count();
            detail_md.push_str(&format!("| {} | {} | {} | {} | {:.3} | {} |\n", k_max, p.name, loc, if pass {"✅"} else {"❌"}, jacc, fe.replace('|',"/")));

            if p.name == "typeid-consistency" { continue; } // aux crate 欠落で gold すら fail
            if pass { pass_cnt += 1; }
            jacc_sum += jacc;
            total += 1;
        }
        let rate = pass_cnt as f64 / total as f64;
        let aj = jacc_sum / total as f64;
        let comp = rate * aj;
        println!("| K={} | {}/{} | **{:.2}** | **{:.3}** | **{:.3}** |", k_max, pass_cnt, total, rate, aj, comp);
        summary_rows.push((k_max, pass_cnt, aj, comp));
    }

    // ── 比較ベースライン (E115-REPAIR-COMPILE T3.pred_del = .50/.130, GOLD T4 = .00/.092)
    println!("\n## 比較ベースライン (typeid 除外、E115 既存)\n");
    println!("| 戦略 | rate | jaccard | composite |");
    println!("|------|------|---------|-----------|");
    println!("| E115-REPAIR-COMPILE T3.pred_del (削除のみ) | 0.50 | 0.130 | 0.065 |");
    println!("| E115-REPAIR-GOLD    T4.pred_gold (K=0 置換) | 0.00 | 0.092 | 0.000 |");

    // markdown 保存
    let mut md = String::new();
    md.push_str("# E115-REPAIR-XCORR — 実験22/23 由来 shift+popcount による Rust 修復\n\n");
    md.push_str("## 仮説\n\n");
    md.push_str("- H1. K を増やすと隣接 gram ずれを吸収し pool 内マッチが増える\n");
    md.push_str("- H2. K∈{1,2,3} で T4.pred_gold (K=0) より jaccard/pass が改善\n");
    md.push_str("- H3. 過度の K は構造破壊で劣化\n\n");
    md.push_str("## K 別集計 (typeid 除外)\n\n| K | pass | rate | jaccard | composite |\n|---|---|---|---|---|\n");
    for (k, pc, aj, comp) in &summary_rows {
        md.push_str(&format!("| {} | {}/4 | {:.2} | {:.3} | {:.3} |\n", k, pc, *pc as f64/4.0, aj, comp));
    }
    md.push_str("\n## ベースライン比較\n\n| 戦略 | rate | jaccard | comp |\n|---|---|---|---|\n");
    md.push_str("| T3.pred_del (削除のみ) | 0.50 | 0.130 | 0.065 |\n");
    md.push_str("| T4.pred_gold K=0 置換 | 0.00 | 0.092 | 0.000 |\n");
    md.push_str(&detail_md);
    fs::write(format!("{OUT_DIR}/repair_xcorr.md"), md).unwrap();

    println!("\n保存: {OUT_DIR}/repair_xcorr.md");
    println!("=== E115-REPAIR-XCORR-OUT-END ===");
}
