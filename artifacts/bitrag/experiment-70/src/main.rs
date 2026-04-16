/// E70-XCORR: xcorr_idf 誘導 nibble 置換ウォーク K=10/20/50 比較
///
/// 設計:
///   1. gold コーパス DocBits から xcorr_weight[i] を事前計算
///   2. 全変異候補を delta xcorr_idf スコアでランク付け (O(候補×|Δgram|))
///   3. K=10/20/50 × 5ファイル = 15ウォーク (各100試行) を 1パスで実行
///   4. K比較テーブル・ファイル別詳細・受理ソース差分を result.md に出力

use bitrag_core::{idf::Vocab, ngram::gram_set};
use std::collections::BTreeSet;
use std::fs;
use std::process::Command;

const DATASET:    &str = "artifacts/bitrag/experiment-38/rust_ui_dataset";
const GOLD_DIR:   &str = "artifacts/bitrag/experiment-59/gold";
const CORPUS_DIR: &str = "artifacts/bitrag/experiment-36/github_corpus";
const OUT_DIR:    &str = "artifacts/bitrag/experiment-70/results";
const TMP_RS:     &str = "/tmp/e70_xcorr.rs";

const FILES: &[&str] = &[
    "type-ascription",
    "type-check-defaults",
    "type-unsatisfiable",
    "typeid-consistency",
    "verbose",
];

const K_VALUES:  &[usize] = &[10, 20, 50];
const TRIALS:    usize    = 100;
const MAX_K:     usize    = 4;
const DECAY:     f32      = 0.5;
const SEED_BASE: u64      = 0x0070_0000_cafe_babe;

const E68_GC_H:  f64 = 0.2714;
const E68_GC_U4: f64 = 0.0049;
const E68_ACC:   &[usize] = &[0, 2, 0, 1, 0];

// ── LCG ─────────────────────────────────────────────────────────────────────

struct Lcg64 { state: u64 }
impl Lcg64 {
    fn new(s: u64) -> Self { Self { state: s.wrapping_add(1) } }
    fn next(&mut self) -> u64 {
        self.state = self.state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        self.state
    }
    fn next_usize(&mut self, n: usize) -> usize { (self.next() as usize) % n }
    fn next_u4(&mut self) -> u8 { (self.next() & 0x0f) as u8 }
    fn next_bit(&mut self) -> bool { (self.next() & 1) == 0 }
}

// ── 前処理 ────────────────────────────────────────────────────────────────────

fn strip_annotations(src: &str) -> String {
    src.lines()
        .filter(|l| {
            let t = l.trim();
            !t.starts_with("//@")
                && !t.starts_with("//~")
                && !t.starts_with("// compile-flags")
                && !t.starts_with("// edition")
                && !t.starts_with("// revisions")
                && !t.starts_with("// aux-build")
        })
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_string()
}

fn rustc_run(src: &[u8]) -> (u32, String) {
    fs::write(TMP_RS, src).expect("tmp write");
    let out = Command::new("rustc")
        .args(["--edition=2021", "--error-format=short", TMP_RS])
        .output()
        .expect("rustc");
    let stderr = String::from_utf8_lossy(&out.stderr).to_string();
    let count = stderr
        .lines()
        .find_map(|l| {
            l.strip_prefix("error: aborting due to ")
                .and_then(|r| r.split_whitespace().next())
                .and_then(|t| t.parse::<u32>().ok())
        })
        .unwrap_or_else(|| {
            stderr.lines().filter(|l| l.starts_with("error[")).count() as u32
        });
    (count, stderr)
}

// ── nibble 変換 ─────────────────────────────────────────────────────────────

fn nibble_apply(src: &[u8], pos: usize, upper: bool, nib: u8) -> Vec<u8> {
    let mut out = src.to_vec();
    if upper { out[pos] = (out[pos] & 0x0f) | (nib << 4); }
    else      { out[pos] = (out[pos] & 0xf0) | nib; }
    out
}

fn nibble_rng(rng: &mut Lcg64, src: &[u8]) -> (Vec<u8>, usize, bool) {
    let pos   = rng.next_usize(src.len());
    let upper = rng.next_bit();
    let nib   = rng.next_u4();
    (nibble_apply(src, pos, upper, nib), pos, upper)
}

// ── コーパス読み込み ────────────────────────────────────────────────────────

fn collect_rs_texts(dir: &str) -> Vec<String> {
    let mut texts = Vec::new();
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                texts.extend(collect_rs_texts(&path.to_string_lossy()));
            } else if path.extension().map(|e| e == "rs").unwrap_or(false) {
                if let Ok(t) = fs::read_to_string(&path) { texts.push(t); }
            }
        }
    }
    texts
}

// ── xcorr_weight 事前計算 ────────────────────────────────────────────────────

/// xcorr_weight[i] = idf^2(i) * sum_{k=-MAX_K}^{MAX_K} decay^|k| * gold_bits[i-k]
///
/// delta_score(added, removed) = sum_{g in added} xcorr_weight[idx(g)]
///                             - sum_{g in removed} xcorr_weight[idx(g)]
///
/// これは xcorr_idf の全 shift 項を含む exact delta 計算である。
fn precompute_xcorr_weight(vocab: &Vocab, gold_words: &[u64]) -> Vec<f32> {
    let vsz = vocab.nw * 64;
    let mut weight = vec![0.0f32; vsz];
    for i in 0..vsz {
        if vocab.idf_sq[i] < 1e-12 { continue; }
        let mut w = 0.0f32;
        for ki in -(MAX_K as i32)..=(MAX_K as i32) {
            let j = i as i64 - ki as i64;
            if j < 0 || j as usize >= vsz { continue; }
            let j = j as usize;
            if (gold_words[j / 64] >> (j % 64)) & 1 == 1 {
                w += DECAY.powi(ki.abs());
            }
        }
        weight[i] = vocab.idf_sq[i] * w;
    }
    weight
}

// ── 変異候補ランク付け ─────────────────────────────────────────────────────

fn rank_mutations(
    src: &[u8],
    vocab: &Vocab,
    xcorr_weight: &[f32],
) -> Vec<(f32, usize, bool, u8)> {
    let mut cands = Vec::with_capacity(src.len() * 2 * 15);

    for pos in 0..src.len() {
        let w_s = pos.saturating_sub(3);
        let w_e = (pos + 4).min(src.len());
        let old_gs = gram_set(&String::from_utf8_lossy(&src[w_s..w_e]));

        for upper in [true, false] {
            let cur_nib = if upper { src[pos] >> 4 } else { src[pos] & 0x0f };
            for nib in 0u8..16 {
                if nib == cur_nib { continue; }
                let mut nw = src[w_s..w_e].to_vec();
                let lp = pos - w_s;
                if upper { nw[lp] = (nw[lp] & 0x0f) | (nib << 4); }
                else      { nw[lp] = (nw[lp] & 0xf0) | nib; }
                let new_gs = gram_set(&String::from_utf8_lossy(&nw));

                let mut score = 0.0f32;
                for g in new_gs.difference(&old_gs) {
                    if let Some(&i) = vocab.idx.get(g) { score += xcorr_weight[i]; }
                }
                for g in old_gs.difference(&new_gs) {
                    if let Some(&i) = vocab.idx.get(g) { score -= xcorr_weight[i]; }
                }
                cands.push((score, pos, upper, nib));
            }
        }
    }

    cands.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    cands
}

// ── ソース差分 ──────────────────────────────────────────────────────────────

fn source_line(src: &[u8], pos: usize) -> (usize, String) {
    let text = String::from_utf8_lossy(src);
    let mut off = 0usize;
    let mut ln  = 1usize;
    for line in text.lines() {
        let end = off + line.len() + 1;
        if pos < end { return (ln, line.to_string()); }
        off = end;
        ln += 1;
    }
    (ln, String::new())
}

fn source_diff(before: &[u8], after: &[u8], pos: usize) -> String {
    let (ln, bline) = source_line(before, pos);
    let (_,  aline) = source_line(after,  pos);
    let bc = before.get(pos).copied().unwrap_or(0) as char;
    let ac = after.get(pos).copied().unwrap_or(0) as char;
    format!("L{ln}: {bline:?} -> {aline:?}  [byte[{pos}]: {:?}->{:?}]", bc, ac)
}

// ── AcceptRec ────────────────────────────────────────────────────────────────

/// rustc stderr を 3行に要約する
fn err_summary(s: &str) -> String {
    s.lines().filter(|l| l.contains("error[")).take(3).collect::<Vec<_>>().join(" | ")
}

struct AcceptRec {
    trial:       usize,
    phase:       &'static str,
    xcorr_rank:  Option<usize>,
    xcorr_score: Option<f32>,
    h_before:    u32,
    h_after:     u32,
    src_diff:    String,
    err_before:  String, // 変異前 error 要約 (3行)
    err_after:   String, // 変異後 error 要約 (3行)
}

// ── ウォーク ─────────────────────────────────────────────────────────────────

struct WalkResult {
    k:                usize,
    h_start:          u32,
    h_min:            u32,
    h_final:          u32, // 全試行後の最終 H (貪欲降下なので h_final == h_min)
    xcorr_acc:        usize,
    random_acc:       usize,
    xcorr_trial_sum:  usize, // xcorr 受理した trial 番号の合計
    random_trial_sum: usize, // random 受理した trial 番号の合計
    accepts:          Vec<AcceptRec>,
    best_bytes:       Vec<u8>,
}

fn k_walk(
    buggy:  &[u8],
    ranked: &[(f32, usize, bool, u8)],
    k:      usize,
    seed:   u64,
) -> WalkResult {
    let mut rng  = Lcg64::new(seed);
    let (h0, e0) = rustc_run(buggy);
    let mut cur      = buggy.to_vec();
    let mut h        = h0;
    let mut cur_err  = e0;
    let mut hmin     = h0;
    let mut best     = cur.clone();
    let mut xacc     = 0usize;
    let mut racc     = 0usize;
    let mut xtrials  = 0usize;
    let mut rtrials  = 0usize;
    let mut recs     = Vec::new();

    // Phase1: xcorr 誘導 (上位 K 件を試行)
    for (rank, &(score, pos, upper, nib)) in ranked.iter().take(k).enumerate() {
        let cand = nibble_apply(&cur, pos, upper, nib);
        let (hc, ec) = rustc_run(&cand);
        if hc < h {
            recs.push(AcceptRec {
                trial: rank + 1, phase: "xcorr",
                xcorr_rank: Some(rank), xcorr_score: Some(score),
                h_before: h, h_after: hc,
                src_diff: source_diff(&cur, &cand, pos),
                err_before: err_summary(&cur_err),
                err_after:  err_summary(&ec),
            });
            cur = cand; h = hc; cur_err = ec;
            xacc += 1; xtrials += rank + 1;
            if hc < hmin { hmin = hc; best = cur.clone(); }
        }
    }

    // Phase2: ランダム ((TRIALS-K) 件試行)
    for i in 0..(TRIALS - k) {
        let (cand, pos, _upper) = nibble_rng(&mut rng, &cur);
        let (hc, ec) = rustc_run(&cand);
        if hc < h {
            recs.push(AcceptRec {
                trial: k + i + 1, phase: "random",
                xcorr_rank: None, xcorr_score: None,
                h_before: h, h_after: hc,
                src_diff: source_diff(&cur, &cand, pos),
                err_before: err_summary(&cur_err),
                err_after:  err_summary(&ec),
            });
            cur = cand; h = hc; cur_err = ec;
            racc += 1; rtrials += k + i + 1;
            if hc < hmin { hmin = hc; best = cur.clone(); }
        }
    }

    WalkResult {
        k, h_start: h0, h_min: hmin, h_final: h,
        xcorr_acc: xacc, random_acc: racc,
        xcorr_trial_sum: xtrials, random_trial_sum: rtrials,
        accepts: recs, best_bytes: best,
    }
}

// ── u4 距離 ──────────────────────────────────────────────────────────────────

fn u4_freq(d: &[u8]) -> [u32; 16] {
    let mut h = [0u32; 16];
    for &b in d { h[(b>>4) as usize] += 1; h[(b&0xf) as usize] += 1; }
    h
}

fn l2_u4(a: &[u32; 16], b: &[u32; 16]) -> f64 {
    a.iter().zip(b).map(|(&x,&y)| { let d=x as i64-y as i64; (d*d) as f64 }).sum::<f64>().sqrt()
}

// ── main ─────────────────────────────────────────────────────────────────────

fn main() {
    fs::create_dir_all(OUT_DIR).unwrap();

    println!("E70-XCORR: xcorr_idf 誘導 nibble 置換ウォーク K=10/20/50 比較");
    println!("TRIALS={TRIALS}  MAX_K={MAX_K}  DECAY={DECAY}  シード=0x{SEED_BASE:016x}");
    println!("{}", "=".repeat(72));

    // ── コーパス → Vocab → gold DocBits ─────────────────────────────────────
    print!("\n[1] コーパス構築...");
    let corpus = collect_rs_texts(CORPUS_DIR);
    let grams: Vec<BTreeSet<String>> = corpus.iter().map(|t| gram_set(t)).collect();
    let vocab  = Vocab::build(&grams, corpus.len(), 0);
    let mut gold_words = vec![0u64; vocab.nw];
    for gl in &grams {
        let db = vocab.to_docbits(gl);
        for i in 0..vocab.nw { gold_words[i] |= db.words[i]; }
    }
    let xcorr_weight = precompute_xcorr_weight(&vocab, &gold_words);
    println!(" {} ファイル  Vocab={}  nw={}", corpus.len(), vocab.terms.len(), vocab.nw);

    // ── 全ウォーク実行 (キャッシュ) ──────────────────────────────────────────
    // results[fi][ki] = WalkResult
    println!("\n[2] ウォーク実行 ({} K × {} ファイル × {} 試行 = {} rustc 呼び出し)...\n",
        K_VALUES.len(), FILES.len(), TRIALS, K_VALUES.len() * FILES.len() * TRIALS);

    let mut file_gold: Vec<Vec<u8>> = Vec::new();
    let mut file_buggy: Vec<Vec<u8>> = Vec::new();
    let mut all_results: Vec<Vec<WalkResult>> = Vec::new();

    for (fi, &name) in FILES.iter().enumerate() {
        let buggy_raw = fs::read_to_string(format!("{DATASET}/{name}.rs"))
            .unwrap_or_else(|e| panic!("{name}: {e}"));
        let buggy     = strip_annotations(&buggy_raw);
        let buggy_b   = buggy.into_bytes();

        let gold_src  = fs::read_to_string(format!("{GOLD_DIR}/{name}.rs"))
            .unwrap_or_else(|e| panic!("gold/{name}: {e}"));
        let gold_b    = gold_src.into_bytes();

        println!("  FILE: {name}  ({} bytes)", buggy_b.len());

        // NOTE: ランク付けは初期 buggy 状態で一度だけ計算する。
        // 各受理後に再計算する「動的再ランク付け」はより正確だが
        // 計算コストが増大するため E70 では静的ランク付けを採用する。
        // TODO(E72以降): 受理ごとに delta_xcorr を更新して再ランク付けを行う。
        let ranked = rank_mutations(&buggy_b, &vocab, &xcorr_weight);

        let mut file_walks = Vec::new();
        for &k in K_VALUES {
            print!("    K={k}... ");
            let seed = SEED_BASE
                .wrapping_add(fi as u64 * 0xdead_beef_1337)
                .wrapping_add(k   as u64 * 0x0000_cafe_1234);
            let res = k_walk(&buggy_b, &ranked, k, seed);
            println!("H={}->{} xcorr={}/{k} random={}/{} gc_H={:+.4}",
                res.h_start, res.h_min, res.xcorr_acc, res.random_acc, TRIALS - k,
                if res.h_start == 0 { 0.0 }
                else { (res.h_start as f64 - res.h_min as f64) / res.h_start as f64 });
            file_walks.push(res);
        }

        file_buggy.push(buggy_b);
        file_gold.push(gold_b);
        all_results.push(file_walks);
    }

    // ── result.md 生成 ────────────────────────────────────────────────────────
    let mut md = String::new();
    md.push_str("# E70-XCORR 結果: xcorr_idf 誘導 nibble 置換ウォーク K=10/20/50 比較\n\n");
    md.push_str(&format!("- **シード**: 0x{SEED_BASE:016x}\n"));
    md.push_str(&format!("- **MAX_K**: {MAX_K}  **DECAY**: {DECAY}  **試行数**: {TRIALS}/ウォーク\n"));
    md.push_str("- **xcorr_idf delta スコア**: `xcorr_weight[i] = idf^2(i) * sum_k decay^|k| * gold_bits[i-k]`\n");
    md.push_str("- **Gold コーパス**: experiment-36/github_corpus/ 全 .rs ファイルの DocBits union\n\n");

    // ── K×ファイル サマリ ─────────────────────────────────────────────────────
    md.push_str("## K × ファイル サマリ\n\n");
    md.push_str("| K | ファイル | H_start | H_final | xcorr受理/K | random受理/(T-K) | gc_H | gc_u4 |\n");
    md.push_str("|---|---------|---------|---------|------------|-----------------|------|-------|\n");

    for (ki, &k) in K_VALUES.iter().enumerate() {
        let mut sum_h = 0.0f64;
        let mut sum_u = 0.0f64;
        for (fi, &name) in FILES.iter().enumerate() {
            let res = &all_results[fi][ki];
            let fp_buggy = u4_freq(&file_buggy[fi]);
            let fp_gold  = u4_freq(&file_gold[fi]);
            let d_bg     = l2_u4(&fp_buggy, &fp_gold).max(1.0);
            let d_best   = l2_u4(&u4_freq(&res.best_bytes), &fp_gold);
            let gc_h = if res.h_start == 0 { 0.0 }
                       else { (res.h_start as f64 - res.h_final as f64) / res.h_start as f64 };
            let gc_u4 = 1.0 - d_best / d_bg;
            sum_h += gc_h; sum_u += gc_u4;
            md.push_str(&format!(
                "| {k} | {name} | {} | {} | {}/{k} | {}/{} | {gc_h:+.4} | {gc_u4:+.4} |\n",
                res.h_start, res.h_final, res.xcorr_acc, res.random_acc, TRIALS - k
            ));
        }
        let n = FILES.len() as f64;
        md.push_str(&format!(
            "| {k} | **平均** | — | — | — | — | **{:+.4}** | **{:+.4}** |\n",
            sum_h / n, sum_u / n
        ));
    }

    // ── K 比較テーブル: 受理率 + 平均受理試行数 + gc_H ─────────────────────────
    md.push_str("\n## K 比較テーブル: xcorr 誘導受理率 vs random 受理率\n\n");
    md.push_str("| K | xcorr受理 | xcorr受理率 | xcorr平均受理trial | random受理 | random受理率 | random平均受理trial | 総受理率 | 平均gc_H |\n");
    md.push_str("|---|----------|------------|------------------|----------|------------|------------------|--------|--------|\n");

    for (ki, &k) in K_VALUES.iter().enumerate() {
        let x_total:  usize = all_results.iter().map(|fw| fw[ki].xcorr_acc).sum();
        let r_total:  usize = all_results.iter().map(|fw| fw[ki].random_acc).sum();
        let x_tsum:   usize = all_results.iter().map(|fw| fw[ki].xcorr_trial_sum).sum();
        let r_tsum:   usize = all_results.iter().map(|fw| fw[ki].random_trial_sum).sum();
        let x_trials  = k * FILES.len();
        let r_trials  = (TRIALS - k) * FILES.len();
        let t_trials  = TRIALS * FILES.len();
        let x_avg = if x_total > 0 { format!("{:.1}", x_tsum as f64 / x_total as f64) } else { "—".to_string() };
        let r_avg = if r_total > 0 { format!("{:.1}", r_tsum as f64 / r_total as f64) } else { "—".to_string() };
        let avg_gc_h: f64 = all_results.iter().map(|fw| {
            let r = &fw[ki];
            if r.h_start == 0 { 0.0 }
            else { (r.h_start as f64 - r.h_final as f64) / r.h_start as f64 }
        }).sum::<f64>() / FILES.len() as f64;
        md.push_str(&format!(
            "| {k} | {x_total}/{x_trials} | {:.2}% | {x_avg} | {r_total}/{r_trials} | {:.2}% | {r_avg} | {:.2}% | {:+.4} |\n",
            x_total as f64 / x_trials as f64 * 100.0,
            r_total as f64 / r_trials as f64 * 100.0,
            (x_total + r_total) as f64 / t_trials as f64 * 100.0,
            avg_gc_h,
        ));
    }
    let e68_total: usize = E68_ACC.iter().sum();
    let e68_trials = 100 * FILES.len();
    md.push_str(&format!(
        "| E68-rand | 0/{e68_trials} | 0.00% | — | {e68_total}/{e68_trials} | {:.2}% | — | {:.2}% |\n",
        e68_total as f64 / e68_trials as f64 * 100.0,
        e68_total as f64 / e68_trials as f64 * 100.0,
    ));

    // ── ファイル別詳細: 受理ステップ & ソース差分 ────────────────────────────
    md.push_str("\n## ファイル別詳細\n\n");

    for (fi, &name) in FILES.iter().enumerate() {
        md.push_str(&format!("### {name}\n\n"));
        for (ki, &k) in K_VALUES.iter().enumerate() {
            let res = &all_results[fi][ki];
            md.push_str(&format!("#### K={k}  H: {}->{}  xcorr受理={}/{k}  random受理={}/{}\n\n",
                res.h_start, res.h_min, res.xcorr_acc, res.random_acc, TRIALS - k));
            if res.accepts.is_empty() {
                md.push_str("*受理なし*\n\n");
            } else {
                for acc in &res.accepts {
                    let rank_info = match (acc.xcorr_rank, acc.xcorr_score) {
                        (Some(r), Some(s)) => format!("  xcorr-rank={r} score={s:+.4}"),
                        _ => String::new(),
                    };
                    md.push_str(&format!(
                        "- **trial={} ({})** H {}->{}{}  \n  diff: `{}`\n  err_before: `{}`\n  err_after:  `{}`\n",
                        acc.trial, acc.phase, acc.h_before, acc.h_after,
                        rank_info, acc.src_diff,
                        acc.err_before.chars().take(120).collect::<String>(),
                        acc.err_after.chars().take(120).collect::<String>(),
                    ));
                }
                md.push('\n');
            }
        }
    }

    // ── E68 比較 ─────────────────────────────────────────────────────────────
    md.push_str("## E68 比較\n\n");
    md.push_str("| 手法 | 誘導/ランダム | 平均 gc_H | 平均 gc_u4 |\n");
    md.push_str("|------|------------|----------|----------|\n");
    md.push_str(&format!("| E68 (ランダム100) | 0+100 | {:+.4} | {:+.4} |\n", E68_GC_H, E68_GC_U4));
    for (ki, &k) in K_VALUES.iter().enumerate() {
        let sum_h: f64 = all_results.iter().enumerate().map(|(fi, fw)| {
            let r = &fw[ki];
            if r.h_start == 0 { 0.0 }
            else { (r.h_start as f64 - r.h_min as f64) / r.h_start as f64 }
        }).sum();
        let sum_u: f64 = all_results.iter().enumerate().map(|(fi, fw)| {
            let r = &fw[ki];
            let fp_b = u4_freq(&file_buggy[fi]);
            let fp_g = u4_freq(&file_gold[fi]);
            let d_bg = l2_u4(&fp_b, &fp_g).max(1.0);
            let d_bs = l2_u4(&u4_freq(&r.best_bytes), &fp_g);
            1.0 - d_bs / d_bg
        }).sum();
        let n = FILES.len() as f64;
        md.push_str(&format!(
            "| E70 K={k} | {k}+{} | {:+.4} | {:+.4} |\n",
            TRIALS - k, sum_h / n, sum_u / n
        ));
    }

    md.push_str("\n## 考察\n\n");
    md.push_str("### xcorr_idf delta スコアの計算\n\n");
    md.push_str("xcorr_weight[i] = idf^2(i) * Σ_{k=-MAX_K}^{MAX_K} decay^|k| * gold_bits[i-k]\n\n");
    md.push_str("を語彙全体で事前計算し、各変異の gram delta (window +-3 bytes) から\n");
    md.push_str("delta_score = Σ_{g in added} xcorr_weight[idx(g)] - Σ_{g in removed} xcorr_weight[idx(g)]\n");
    md.push_str("を O(|delta|) で計算する。これは xcorr_idf の全 shift 項を含む exact delta である。\n\n");
    md.push_str("### K=10/20/50 比較\n\n");
    md.push_str("xcorr 誘導受理率が random 受理率を上回れば xcorr_idf スコアが有効。\n");
    md.push_str("K が大きいほど誘導候補を多く試行するが、その分ランダム探索が減る。\n");

    let out_path = format!("{OUT_DIR}/result.md");
    fs::write(&out_path, &md).unwrap();

    println!("\n========================================================================");
    println!("完了: result.md -> {out_path}");
}
