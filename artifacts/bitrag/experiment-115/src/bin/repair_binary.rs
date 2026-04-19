/// E115-REPAIR-BINARY: bitRAG コード修正タスクを gram-level 二値分類に分解
///
/// ペア: 5 (buggy, gold) 組
///   buggy = artifacts/bitrag/experiment-38/rust_ui_dataset/<name>.rs
///   gold  = artifacts/bitrag/experiment-59/gold/<name>.rs
/// コーパス: artifacts/bitrag/experiment-36/github_corpus/**/*.rs (35 件)
///
/// 各 buggy gram について二値ラベル:
///   KEEP   (positive) = gram ∈ Gi ∩ Gj  (gold に残る = 修正後も保持)
///   DELETE (negative) = gram ∈ Gi \ Gj  (gold で消える = 削除すべき)
///
/// 整数特徴 (per-gram, NBITS=256 char-bigram bitset):
///   各 char-bigram を fnv64 して mod 256 で 1 bit 立てる
///
/// モデル: XCORR baseline (E115-XCORR-BLOCK と同等、整数のみ)
///   keep_agg[b] = KEEP gram のうち bit b を立てる数
///   del_agg[b]  = DELETE gram の同様
///   global_idf2[b] = log2((|train|/df[b]))²  (整数)
///   score(g, c) = Σ_{b ∈ g.bs} idf2[b] · agg_c[b]
///   pred = (score_keep · |del_train| > score_del · |keep_train|)
///
/// 評価: leave-one-pair-out (5-fold)
///   per-pair P/R/F1 + macro

use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;

const NW: usize = 4;
const NBITS: usize = NW * 64; // 256
const OUT_DIR: &str = "artifacts/bitrag/experiment-115/results";

const PAIRS: &[&str] = &[
    "type-ascription",
    "typeid-consistency",
    "type-check-defaults",
    "type-unsatisfiable",
    "verbose",
];
const BUGGY_DIR: &str = "artifacts/bitrag/experiment-38/rust_ui_dataset";
const GOLD_DIR:  &str = "artifacts/bitrag/experiment-59/gold";
const CORPUS_DIR: &str = "artifacts/bitrag/experiment-36/github_corpus";

fn fnv64(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for &b in bytes { h ^= b as u64; h = h.wrapping_mul(0x100000001b3); }
    h
}

/// E73 と同等: char n-gram (n=2,3,4) 全集合
fn gram_set(text: &str) -> BTreeSet<String> {
    let ch: Vec<char> = text.chars().collect();
    let mut g = BTreeSet::new();
    for n in [2usize, 3, 4] {
        if ch.len() >= n {
            for i in 0..=ch.len() - n {
                g.insert(ch[i..i + n].iter().collect::<String>());
            }
        }
    }
    g
}

/// gram → 256-bit signature: gram 内の各 char-bigram を fnv64 → bit
fn gram_bitset(gram: &str) -> [u64; NW] {
    let mut bs = [0u64; NW];
    let chars: Vec<char> = gram.chars().collect();
    if chars.len() < 2 {
        // 1文字 gram は無いはずだが安全に: gram 全体を 1 bit に
        let bit = (fnv64(gram.as_bytes()) as usize) % NBITS;
        bs[bit/64] |= 1u64 << (bit%64);
        return bs;
    }
    for i in 0..chars.len()-1 {
        let s: String = chars[i..i+2].iter().collect();
        let bit = (fnv64(s.as_bytes()) as usize) % NBITS;
        bs[bit/64] |= 1u64 << (bit%64);
    }
    bs
}

fn read_file(p: &str) -> String {
    fs::read_to_string(p).unwrap_or_else(|e| panic!("read {}: {}", p, e))
}

fn list_corpus_rs() -> Vec<PathBuf> {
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
    walk(&PathBuf::from(CORPUS_DIR), &mut out);
    out.sort();
    out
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

fn main() {
    fs::create_dir_all(OUT_DIR).unwrap();
    println!("=== E115-REPAIR-BINARY-OUT-START ===");
    println!("# E115-REPAIR-BINARY: gram-level KEEP/DELETE 二値分類\n");

    // ── 1. データ読込
    let mut pair_grams: Vec<(String, Vec<([u64; NW], bool, String)>)> = Vec::new();
    // (pair_name, [(gram_bs, is_keep, gram_text)])

    let corpus_paths = list_corpus_rs();
    println!("コーパス .rs 件数: {}", corpus_paths.len());

    for &name in PAIRS {
        let buggy = read_file(&format!("{BUGGY_DIR}/{name}.rs"));
        let gold  = read_file(&format!("{GOLD_DIR}/{name}.rs"));
        let gi = gram_set(&buggy);
        let gj = gram_set(&gold);
        let mut grams = Vec::new();
        let mut n_keep = 0; let mut n_del = 0;
        for g in &gi {
            let is_keep = gj.contains(g);
            if is_keep { n_keep += 1; } else { n_del += 1; }
            grams.push((gram_bitset(g), is_keep, g.clone()));
        }
        println!("ペア {:25}: |Gi|={:5} KEEP={:5} DELETE={:4}", name, gi.len(), n_keep, n_del);
        pair_grams.push((name.to_string(), grams));
    }

    println!("\n## leave-one-pair-out 評価\n");
    println!("| held-out | n_test | KEEP_te | DEL_te | TP | FP | TN | FN | P | R | **F1** | acc |");
    println!("|----------|--------|---------|--------|----|----|----|----|---|---|--------|-----|");

    let mut macro_p = 0f64; let mut macro_r = 0f64; let mut macro_f1 = 0f64;
    let mut all_results = Vec::new();

    for hold in 0..PAIRS.len() {
        // train: 4 pairs
        let mut train_keep_bs: Vec<[u64; NW]> = Vec::new();
        let mut train_del_bs: Vec<[u64; NW]> = Vec::new();
        for (i, (_, grams)) in pair_grams.iter().enumerate() {
            if i == hold { continue; }
            for (bs, is_keep, _) in grams {
                if *is_keep { train_keep_bs.push(*bs); } else { train_del_bs.push(*bs); }
            }
        }
        let n_keep = train_keep_bs.len();
        let n_del = train_del_bs.len();
        let agg_keep = col_sum(&train_keep_bs);
        let agg_del = col_sum(&train_del_bs);
        // global df = sum of both
        let mut global_df = vec![0u32; NBITS];
        for b in 0..NBITS { global_df[b] = agg_keep[b] + agg_del[b]; }
        let n_train = (n_keep + n_del) as u32;
        let weight = idf2(&global_df, n_train);

        // test: held-out pair
        let (name, grams) = &pair_grams[hold];
        let mut tp = 0u32; let mut fp = 0u32; let mut tn = 0u32; let mut fn_ = 0u32;
        let mut keep_te = 0u32; let mut del_te = 0u32;
        for (bs, is_keep, _) in grams {
            if *is_keep { keep_te += 1; } else { del_te += 1; }
            let sk = xcorr(bs, &weight, &agg_keep);
            let sd = xcorr(bs, &weight, &agg_del);
            // sk/n_keep > sd/n_del  <=>  sk * n_del > sd * n_keep
            let pred_keep = sk * (n_del as u128) > sd * (n_keep as u128);
            match (is_keep, pred_keep) {
                (true,  true)  => tp += 1,
                (false, true)  => fp += 1,
                (false, false) => tn += 1,
                (true,  false) => fn_ += 1,
            }
        }
        let n_test = (tp + fp + tn + fn_) as f64;
        let p = if tp + fp > 0 { tp as f64 / (tp + fp) as f64 } else { 0.0 };
        let r = if tp + fn_ > 0 { tp as f64 / (tp + fn_) as f64 } else { 0.0 };
        let f1 = if p + r > 0.0 { 2.0 * p * r / (p + r) } else { 0.0 };
        let acc = (tp + tn) as f64 / n_test;
        macro_p += p; macro_r += r; macro_f1 += f1;

        println!("| {} | {} | {} | {} | {} | {} | {} | {} | {:.3} | {:.3} | **{:.3}** | {:.3} |",
            name, n_test as u32, keep_te, del_te, tp, fp, tn, fn_, p, r, f1, acc);
        all_results.push((name.clone(), n_test as u32, keep_te, del_te, tp, fp, tn, fn_, p, r, f1, acc));
    }

    let n = PAIRS.len() as f64;
    macro_p /= n; macro_r /= n; macro_f1 /= n;
    println!("\n## マクロ平均\n| precision | recall | F1 |\n|-----------|--------|-----|");
    println!("| {:.3} | {:.3} | **{:.3}** |", macro_p, macro_r, macro_f1);

    // chance baseline: 常に KEEP と予測
    println!("\n## chance baseline (常に KEEP 予測 = positive クラス比率)");
    println!("| held-out | base rate (KEEP%) | model acc | Δ |");
    println!("|----------|-------------------|-----------|----|");
    for r in &all_results {
        let chance = r.2 as f64 / r.1 as f64;
        let delta = r.11 - chance;
        println!("| {} | {:.3} | {:.3} | {:+.3} |", r.0, chance, r.11, delta);
    }

    // Markdown 保存
    let mut md = String::new();
    md.push_str("# E115-REPAIR-BINARY — gram-level KEEP/DELETE 二値分類\n\n");
    md.push_str("- 5 (buggy, gold) ペア × char n-gram (n=2,3,4)\n- per-gram 256-bit signature, XCORR baseline, leave-one-pair-out\n\n## 結果\n\n");
    md.push_str("| held-out | n_test | KEEP | DEL | TP | FP | TN | FN | P | R | F1 | acc |\n|----------|--------|------|-----|----|----|----|----|---|---|----|----|\n");
    for r in &all_results {
        md.push_str(&format!("| {} | {} | {} | {} | {} | {} | {} | {} | {:.3} | {:.3} | **{:.3}** | {:.3} |\n",
            r.0, r.1, r.2, r.3, r.4, r.5, r.6, r.7, r.8, r.9, r.10, r.11));
    }
    md.push_str(&format!("\n## マクロ平均\n- P {:.3} / R {:.3} / **F1 {:.3}**\n", macro_p, macro_r, macro_f1));
    fs::write(format!("{OUT_DIR}/repair_binary.md"), md).unwrap();

    println!("\n保存: {OUT_DIR}/repair_binary.md");
    println!("=== E115-REPAIR-BINARY-OUT-END ===");
}
