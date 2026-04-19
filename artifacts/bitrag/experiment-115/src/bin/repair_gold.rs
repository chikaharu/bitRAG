/// E115-REPAIR-GOLD: GOLD ファイル推定 (削除 + 最近傍プールから置換)
///
/// 行レベル削除のみでは ADD 修復ができない (E115-REPAIR-COMPILE)。
/// ここでは「行プール」を導入し、buggy の各行を:
///   (a) KEEP            : pool 内に十分似た行が無く、削除予測も無い
///   (b) DELETE          : 削除予測 (E115-REPAIR-COMPILE と同じ XCORR)
///   (c) REPLACE-WITH-P  : pool 内に高類似行 p* がある場合 p* で置換
///
/// 行プール = train pairs の gold 行 (4 ペア) + corpus 35 .rs の全行
/// 類似度 = popcount(line_bs AND pool_bs) / popcount(line_bs)  (整数比較)
/// 閾値 τ: 整数比較 sim_num · pop_b > τ_num · pop_b の形で除算なし
///   採用ルール: max_sim ≥ ceil(0.7 × pop_b) のとき置換
///
/// 戦略 5:
///   T0.buggy        原本
///   T1.gold         原本
///   T2.oracle_del   真ラベル KEEP のみ (deletion-only 上限)
///   T3.pred_del     予測 KEEP のみ (E115-REPAIR-COMPILE と同等)
///   T4.pred_gold    予測 KEEP + 予測 DELETE 行を pool 最近傍で復元
///                   (REPLACE-WITH-P を導入)
///
/// 評価:
///   - rustc 通過率
///   - 行集合 Jaccard vs gold (semantic 類似度)
///   - 出力 LOC / gold LOC

use std::collections::HashSet;
use std::fs;
use std::path::PathBuf;
use std::process::{Command, Stdio};

const NW: usize = 4;
const NBITS: usize = NW * 64;
const OUT_DIR: &str = "artifacts/bitrag/experiment-115/results";
const TMP_DIR: &str = "artifacts/bitrag/experiment-115/srctarget/repair_gold";
const PAIRS: &[&str] = &[
    "type-ascription", "typeid-consistency", "type-check-defaults",
    "type-unsatisfiable", "verbose",
];
const BUGGY_DIR: &str = "artifacts/bitrag/experiment-38/rust_ui_dataset";
const GOLD_DIR:  &str = "artifacts/bitrag/experiment-59/gold";
const CORPUS_DIR: &str = "artifacts/bitrag/experiment-36/github_corpus";

fn fnv64(b: &[u8]) -> u64 { let mut h: u64 = 0xcbf29ce484222325; for &c in b { h ^= c as u64; h = h.wrapping_mul(0x100000001b3); } h }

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
#[inline]
fn pop(a: &[u64; NW]) -> u32 { let mut s = 0u32; for i in 0..NW { s += a[i].count_ones(); } s }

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
    out.sort();
    out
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
    println!("=== E115-REPAIR-GOLD-OUT-START ===");
    println!("# E115-REPAIR-GOLD: 削除 + プール最近傍で GOLD 推定\n");

    // ── 1. ペアデータ
    struct PairData {
        name: String,
        buggy_lines: Vec<String>,
        gold_lines: Vec<String>,
        labels: Vec<bool>,    // is_keep per buggy line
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

    // ── 2. corpus 行プール (全 corpus 行)
    let mut corpus_pool: Vec<(String, [u64; NW])> = Vec::new();
    for p in list_rs(CORPUS_DIR) {
        if let Ok(s) = fs::read_to_string(&p) {
            for line in s.lines() {
                let t = line.trim();
                if t.is_empty() || t.len() < 5 { continue; }  // 短すぎる行は除外
                corpus_pool.push((line.to_string(), line_bitset(t)));
            }
        }
    }
    println!("corpus 行プール: {} 行 (35 .rs)\n", corpus_pool.len());

    // ── 3. 各 pair LOPO
    let strategies = ["T0.buggy", "T1.gold", "T2.oracle_del", "T3.pred_del", "T4.pred_gold"];
    let mut pass_counts = vec![0u32; strategies.len()];
    let mut jaccard_sums = vec![0f64; strategies.len()];
    let mut total = 0u32;

    println!("## 結果\n");
    println!("| pair | strategy | LOC | rustc | jaccard_vs_gold | first_error |");
    println!("|------|----------|-----|-------|-----------------|-------------|");
    let mut all_rows: Vec<(String,String,usize,bool,f64,String)> = Vec::new();

    for hold in 0..pairs.len() {
        // train: 4 pairs
        let mut keep_bs: Vec<[u64; NW]> = Vec::new();
        let mut del_bs: Vec<[u64; NW]> = Vec::new();
        // 行プール = train gold 全行 + corpus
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

        // ── 戦略別ソース
        let src_t0 = p.buggy_lines.join("\n");
        let src_t1 = p.gold_lines.join("\n");
        let src_t2: String = p.buggy_lines.iter().zip(p.labels.iter())
            .filter(|(_, &l)| l).map(|(l, _)| l.clone()).collect::<Vec<_>>().join("\n");

        // T3: pred deletion-only
        let mut t3_lines: Vec<String> = Vec::new();
        // T4: pred + replace from pool
        let mut t4_lines: Vec<String> = Vec::new();
        for (line, bs) in p.buggy_lines.iter().zip(p.bsets.iter()) {
            if line.trim().is_empty() {
                t3_lines.push(line.clone()); t4_lines.push(line.clone()); continue;
            }
            let sk = xcorr(bs, &weight, &agg_k);
            let sd = xcorr(bs, &weight, &agg_d);
            let pred_keep = sk * nd > sd * nk;
            if pred_keep {
                t3_lines.push(line.clone());
                t4_lines.push(line.clone());
            } else {
                // T3: 削除
                // T4: pool 最近傍を探す。max sim ≥ ceil(0.7 * pop(line)) なら置換、なければ完全削除
                let pop_b = pop(bs);
                if pop_b == 0 { continue; }
                let threshold = (pop_b * 7 + 9) / 10; // ceil(0.7 * pop_b)
                let mut best_sim: u32 = 0;
                let mut best_idx: Option<usize> = None;
                for (idx, (_, pbs)) in pool.iter().enumerate() {
                    let s = and_pop(bs, pbs);
                    if s > best_sim { best_sim = s; best_idx = Some(idx); }
                }
                if best_sim >= threshold {
                    if let Some(idx) = best_idx {
                        t4_lines.push(pool[idx].0.clone());
                    }
                }
                // else: T4 も削除
            }
        }
        let src_t3 = t3_lines.join("\n");
        let src_t4 = t4_lines.join("\n");

        let gold_lc = p.gold_set.len() as f64;
        for (si, (sname, src)) in strategies.iter().zip([&src_t0,&src_t1,&src_t2,&src_t3,&src_t4].iter()).enumerate() {
            let path = PathBuf::from(TMP_DIR).join(format!("{}__{}.rs", p.name, sname.replace('.', "_")));
            fs::write(&path, src).unwrap();
            let (pass, fe) = rustc_check(&path);
            // jaccard: 行集合 (trim) 同士
            let pred_set: HashSet<String> = src.lines().map(|l| l.trim().to_string()).collect();
            let inter = pred_set.intersection(&p.gold_set).count() as f64;
            let union = pred_set.union(&p.gold_set).count() as f64;
            let jacc = if union > 0.0 { inter / union } else { 0.0 };
            let loc = src.lines().count();
            println!("| {} | {} | {} | {} | {:.3} | {} |",
                p.name, sname, loc, if pass {"✅"} else {"❌"}, jacc,
                fe.replace('|',"/").chars().take(70).collect::<String>());
            if pass { pass_counts[si] += 1; }
            jaccard_sums[si] += jacc;
            all_rows.push((p.name.clone(), sname.to_string(), loc, pass, jacc, fe));
            let _ = gold_lc;
        }
        total += 1;
    }

    println!("\n## 集計 — 通過率 + 平均 Jaccard\n");
    println!("| strategy | pass | rate | avg jaccard | composite (pass·jacc) |");
    println!("|----------|------|------|-------------|----------------------|");
    for (i, s) in strategies.iter().enumerate() {
        let rate = pass_counts[i] as f64 / total as f64;
        let aj = jaccard_sums[i] / total as f64;
        let comp = rate * aj;
        println!("| {} | {} | **{:.2}** | **{:.3}** | {:.3} |", s, pass_counts[i], rate, aj, comp);
    }

    // typeid-consistency 除外
    let mut pc2 = vec![0u32; strategies.len()];
    let mut js2 = vec![0f64; strategies.len()];
    let mut t2 = 0u32;
    for (i, s) in strategies.iter().enumerate() {
        for r in &all_rows {
            if r.0 == "typeid-consistency" { continue; }
            if &r.1 == s {
                if r.3 { pc2[i] += 1; }
                js2[i] += r.4;
                if i == 0 { t2 += 1; }
            }
        }
    }
    println!("\n## typeid-consistency 除外集計 (aux crate 欠落)\n");
    println!("| strategy | pass | rate | avg jaccard | composite |");
    println!("|----------|------|------|-------------|-----------|");
    for (i, s) in strategies.iter().enumerate() {
        let rate = pc2[i] as f64 / t2 as f64;
        let aj = js2[i] / t2 as f64;
        println!("| {} | {} | **{:.2}** | **{:.3}** | {:.3} |", s, pc2[i], rate, aj, rate * aj);
    }

    // Markdown
    let mut md = String::new();
    md.push_str("# E115-REPAIR-GOLD — GOLD 推定 (削除+プール置換)\n\n## 集計\n\n");
    md.push_str("| strategy | pass | rate | jaccard | composite |\n|---|---|---|---|---|\n");
    for (i, s) in strategies.iter().enumerate() {
        let rate = pass_counts[i] as f64 / total as f64;
        let aj = jaccard_sums[i] / total as f64;
        md.push_str(&format!("| {} | {} | {:.2} | {:.3} | {:.3} |\n", s, pass_counts[i], rate, aj, rate*aj));
    }
    md.push_str("\n## 詳細\n\n| pair | strategy | LOC | pass | jaccard | first_error |\n|---|---|---|---|---|---|\n");
    for r in &all_rows {
        md.push_str(&format!("| {} | {} | {} | {} | {:.3} | {} |\n", r.0, r.1, r.2, if r.3 {"✅"} else {"❌"}, r.4, r.5.replace('|',"/")));
    }
    fs::write(format!("{OUT_DIR}/repair_gold.md"), md).unwrap();

    println!("\n保存: {OUT_DIR}/repair_gold.md");
    println!("=== E115-REPAIR-GOLD-OUT-END ===");
}
