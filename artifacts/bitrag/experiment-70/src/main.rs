/// E70-XCORR: xcorr 誘導 nibble 置換ウォーク
///
/// 全変異候補を「gold コーパス IDF-delta スコア」で事前ランク付けし、
/// 上位 PHASE1 件を優先試行した後ランダム PHASE2 件を試行する。
/// Phase1 (誘導) と Phase2 (ランダム) の受理率を比較する。
///
/// IDF-delta スコア:
///   mutation m を byte[pos] の nibble 変換として定義する。
///   変化した byte 前後の gram ウィンドウ (pos±3) 内で
///   追加された gram の Σ idf²(g) - 削除された gram の Σ idf²(g) を計算する。
///   これは xcorr_idf(k=0) の変化量の近似であり、
///   「コーパス高 IDF gram をより多く含む変異」を優先する。
///
/// 実行: cargo run --release --bin xcorr_walker \
///            --manifest-path artifacts/bitrag/experiment-70/Cargo.toml

use bitrag_core::{idf::Vocab, ngram::gram_set};
use std::collections::BTreeSet;
use std::fmt::Write as FmtWrite;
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

/// Phase1: IDF-delta 上位候補を優先試行する回数
const PHASE1: usize = 50;
/// Phase2: ランダム nibble 変換を試行する回数
const PHASE2: usize = 50;

/// 固定シード (0x00700000cafebabe)
const SEED_BASE: u64 = 0x0070_0000_cafe_babe;

/// E68-walker 実測値 (比較基準)
const E68_GC_H:  f64 = 0.2714;
const E68_GC_U4: f64 = 0.0049;
/// E68 各ファイルの受理数 (100試行)
const E68_ACCEPTS: &[usize] = &[0, 2, 0, 1, 0];

// ── LCG 乱数 ────────────────────────────────────────────────────────────────

struct Lcg64 { state: u64 }
impl Lcg64 {
    fn new(s: u64) -> Self { Self { state: s.wrapping_add(1) } }
    fn next(&mut self) -> u64 {
        self.state = self.state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        self.state
    }
    fn next_usize(&mut self, n: usize) -> usize {
        if n == 0 { 0 } else { (self.next() as usize) % n }
    }
    fn next_u4(&mut self) -> u8 { (self.next() & 0x0f) as u8 }
    fn next_bit(&mut self) -> bool { (self.next() & 1) == 0 }
}

// ── ユーティリティ ──────────────────────────────────────────────────────────

fn strip_annotations(src: &str) -> String {
    src.lines()
        .filter(|l| {
            let t = l.trim();
            !t.starts_with("//@") && !t.starts_with("//~")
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

/// rustc を実行して (エラー数, stderr 先頭部分) を返す
fn rustc_run(src: &[u8]) -> (u32, String) {
    fs::write(TMP_RS, src).expect("tmp write");
    let out = Command::new("rustc")
        .args(["--edition=2021", "--error-format=short", TMP_RS])
        .output()
        .expect("rustc not found");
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

/// nibble 適用: byte[pos] の上位/下位 nibble を nib に置き換える
fn nibble_apply(src: &[u8], pos: usize, upper: bool, nib: u8) -> Vec<u8> {
    let mut out = src.to_vec();
    if upper { out[pos] = (out[pos] & 0x0f) | (nib << 4); }
    else      { out[pos] = (out[pos] & 0xf0) | nib; }
    out
}

/// ランダム nibble 変換を生成する
fn nibble_mutate_rng(rng: &mut Lcg64, src: &[u8]) -> (Vec<u8>, usize, bool, u8) {
    let pos   = rng.next_usize(src.len());
    let upper = rng.next_bit();
    let nib   = rng.next_u4();
    (nibble_apply(src, pos, upper, nib), pos, upper, nib)
}

// ── コーパス読み込み ─────────────────────────────────────────────────────────

/// dir 以下の全 .rs ファイルのテキストを収集する
fn collect_rs_texts(dir: &str) -> Vec<String> {
    let mut texts = Vec::new();
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                texts.extend(collect_rs_texts(&path.to_string_lossy()));
            } else if path.extension().map(|e| e == "rs").unwrap_or(false) {
                if let Ok(t) = fs::read_to_string(&path) {
                    texts.push(t);
                }
            }
        }
    }
    texts
}

/// gold コーパスから Vocab を構築する
fn build_vocab_from_corpus(corpus_texts: &[String]) -> Vocab {
    let gram_lists: Vec<BTreeSet<String>> =
        corpus_texts.iter().map(|t| gram_set(t)).collect();
    Vocab::build(&gram_lists, corpus_texts.len(), 0)
}

// ── IDF-delta ランク付け ─────────────────────────────────────────────────────

/// 全変異候補を IDF-delta スコアでランク付けする (高速・delta 近似)
///
/// 各変異 (pos, upper, nib) に対して:
///   window = bytes[max(0, pos-3) .. min(len, pos+4)]
///   delta = Σ_{g ∈ new_grams - old_grams} idf²(g)
///         - Σ_{g ∈ old_grams - new_grams} idf²(g)
///
/// gram の idf²(g) はコーパス vocab で未登録なら 0。
/// スコアが高い候補 = コーパス高 IDF gram をより多く含む変異。
fn rank_mutations_idf_delta(
    src: &[u8],
    vocab: &Vocab,
) -> Vec<(f32, usize, bool, u8)> {
    let mut candidates = Vec::new();

    for pos in 0..src.len() {
        // window: pos±3 (グラム長 4 以内の全 gram を網羅)
        let w_start = pos.saturating_sub(3);
        let w_end   = (pos + 4).min(src.len());
        let old_window_bytes = &src[w_start..w_end];

        for upper in [true, false] {
            let cur_nib = if upper { src[pos] >> 4 } else { src[pos] & 0x0f };
            for nib in 0u8..16 {
                if nib == cur_nib { continue; }

                // 変異後 window バイト列
                let mut new_window_bytes = old_window_bytes.to_vec();
                let local_pos = pos - w_start;
                if upper {
                    new_window_bytes[local_pos] =
                        (new_window_bytes[local_pos] & 0x0f) | (nib << 4);
                } else {
                    new_window_bytes[local_pos] =
                        (new_window_bytes[local_pos] & 0xf0) | nib;
                }

                let old_grams = gram_set(&String::from_utf8_lossy(old_window_bytes));
                let new_grams = gram_set(&String::from_utf8_lossy(&new_window_bytes));

                let mut delta = 0.0f32;
                for g in new_grams.difference(&old_grams) {
                    if let Some(&i) = vocab.idx.get(g) {
                        delta += vocab.idf_sq[i];
                    }
                }
                for g in old_grams.difference(&new_grams) {
                    if let Some(&i) = vocab.idx.get(g) {
                        delta -= vocab.idf_sq[i];
                    }
                }

                candidates.push((delta, pos, upper, nib));
            }
        }
    }

    // 降順ソート (最高 delta を先頭に)
    candidates.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    candidates
}

// ── ウォーク ────────────────────────────────────────────────────────────────

/// 変異受理の記録
struct AcceptRec {
    trial:       usize,
    phase:       u8,   // 1=xcorr誘導, 2=ランダム
    rank:        Option<usize>,
    delta_score: Option<f32>,
    pos:         usize,
    upper:       bool,
    nib:         u8,
    h_before:    u32,
    h_after:     u32,
    err_before:  String,
    err_after:   String,
}

struct PhaseStats {
    accepts: usize,
    h_min:   u32,
}

struct WalkResult {
    h_start:       u32,
    h_min:         u32,
    phase1:        PhaseStats,
    phase2:        PhaseStats,
    accepts:       Vec<AcceptRec>,
    best_bytes:    Vec<u8>,
    n_candidates:  usize,
}

/// xcorr 誘導ウォーク (Phase1: IDF-delta 上位 PHASE1 試行 / Phase2: ランダム PHASE2 試行)
fn xcorr_walk(
    buggy: &[u8],
    vocab: &Vocab,
    seed:  u64,
) -> WalkResult {
    println!("    IDF-delta ランク付け計算中 ({} bytes × 2 × 15)...", buggy.len());
    let ranked = rank_mutations_idf_delta(buggy, vocab);
    let n_candidates = ranked.len();
    let top: Vec<(f32, usize, bool, u8)> =
        ranked.into_iter().take(PHASE1).collect();
    println!("    候補数: {}  top-{}: delta=[{:.3}, {:.3}]",
        n_candidates, PHASE1,
        top.first().map(|x| x.0).unwrap_or(0.0),
        top.last().map(|x| x.0).unwrap_or(0.0));

    let mut rng = Lcg64::new(seed);
    let (h_start, err_start) = rustc_run(buggy);

    let mut cur      = buggy.to_vec();
    let mut h_cur    = h_start;
    let mut cur_err  = err_start;
    let mut h_min    = h_start;
    let mut best     = cur.clone();
    let mut accepts: Vec<AcceptRec> = Vec::new();

    // ── Phase 1: IDF-delta 誘導 ──
    let mut p1_accepts = 0usize;
    let mut p1_h_min   = h_start;

    for (rank, &(delta, pos, upper, nib)) in top.iter().enumerate() {
        let cand = nibble_apply(&cur, pos, upper, nib);
        let (h_cand, err_cand) = rustc_run(&cand);
        if h_cand < h_cur {
            accepts.push(AcceptRec {
                trial: rank + 1, phase: 1,
                rank: Some(rank), delta_score: Some(delta),
                pos, upper, nib,
                h_before: h_cur, h_after: h_cand,
                err_before: cur_err.lines().take(8).collect::<Vec<_>>().join("\n"),
                err_after:  err_cand.lines().take(8).collect::<Vec<_>>().join("\n"),
            });
            cur     = cand;
            h_cur   = h_cand;
            cur_err = err_cand;
            p1_accepts += 1;
            if h_cand < h_min { h_min = h_cand; best = cur.clone(); }
        }
        if h_cur < p1_h_min { p1_h_min = h_cur; }
    }
    let phase1 = PhaseStats { accepts: p1_accepts, h_min: p1_h_min };

    // ── Phase 2: ランダム ──
    let mut p2_accepts = 0usize;
    let mut p2_h_min   = h_cur;

    for i in 0..PHASE2 {
        let (cand, pos, upper, nib) = nibble_mutate_rng(&mut rng, &cur);
        let (h_cand, err_cand) = rustc_run(&cand);
        if h_cand < h_cur {
            accepts.push(AcceptRec {
                trial: PHASE1 + i + 1, phase: 2,
                rank: None, delta_score: None,
                pos, upper, nib,
                h_before: h_cur, h_after: h_cand,
                err_before: cur_err.lines().take(8).collect::<Vec<_>>().join("\n"),
                err_after:  err_cand.lines().take(8).collect::<Vec<_>>().join("\n"),
            });
            cur     = cand;
            h_cur   = h_cand;
            cur_err = err_cand;
            p2_accepts += 1;
            if h_cand < h_min { h_min = h_cand; best = cur.clone(); }
        }
        if h_cur < p2_h_min { p2_h_min = h_cur; }
    }
    let phase2 = PhaseStats { accepts: p2_accepts, h_min: p2_h_min };

    WalkResult { h_start, h_min, phase1, phase2, accepts, best_bytes: best, n_candidates }
}

// ── u4 頻度メトリクス (E68 互換) ─────────────────────────────────────────────

fn u4_freq(data: &[u8]) -> [u32; 16] {
    let mut h = [0u32; 16];
    for &b in data { h[(b >> 4) as usize] += 1; h[(b & 0x0f) as usize] += 1; }
    h
}

fn l2_u4(a: &[u32; 16], b: &[u32; 16]) -> f64 {
    a.iter().zip(b.iter())
        .map(|(&x, &y)| { let d = x as i64 - y as i64; (d * d) as f64 })
        .sum::<f64>().sqrt()
}

// ── レポート生成 ─────────────────────────────────────────────────────────────

fn build_report(
    rows: &[(String, WalkResult, f64, f64)],
    corpus_size: usize,
) -> String {
    let mut md = String::new();

    writeln!(md, "# E70-XCORR 結果: IDF-delta 誘導 nibble 置換ウォーク\n").ok();
    writeln!(md, "**日付**: 2026-04-16  ").ok();
    writeln!(md, "**Phase1**: IDF-delta 上位 {PHASE1} 候補を優先試行  ").ok();
    writeln!(md, "**Phase2**: ランダム nibble 変換 {PHASE2} 試行  ").ok();
    writeln!(md, "**固定シード**: 0x{SEED_BASE:016x}  ").ok();
    writeln!(md, "**Gold コーパス**: experiment-36/github_corpus/ ({corpus_size} ファイル)  ").ok();
    writeln!(md, "**IDF-delta**: Σ idf²(added_grams) - Σ idf²(removed_grams) (window=±3 bytes)\n").ok();

    // サマリテーブル
    writeln!(md, "## 結果サマリ\n").ok();
    writeln!(md, "| ファイル | H_start | H_min | P1受理/{PHASE1} | P2受理/{PHASE2} | E68受理/100 | gc_H | gc_u4 |").ok();
    writeln!(md, "|---------|---------|-------|--------------|--------------|-------------|------|-------|").ok();

    let mut total_gc_h  = 0.0f64;
    let mut total_gc_u4 = 0.0f64;
    let mut total_p1    = 0usize;
    let mut total_p2    = 0usize;

    for (i, (name, res, gc_h, gc_u4)) in rows.iter().enumerate() {
        writeln!(md,
            "| {} | {} | {} | {} | {} | {} | {:+.4} | {:+.4} |",
            name, res.h_start, res.h_min,
            res.phase1.accepts, res.phase2.accepts,
            E68_ACCEPTS[i], gc_h, gc_u4
        ).ok();
        total_gc_h  += gc_h;
        total_gc_u4 += gc_u4;
        total_p1    += res.phase1.accepts;
        total_p2    += res.phase2.accepts;
    }

    let n = rows.len() as f64;
    writeln!(md,
        "| **平均** | — | — | **{:.1}** | **{:.1}** | **{:.1}** | **{:+.4}** | **{:+.4}** |",
        total_p1 as f64 / n,
        total_p2 as f64 / n,
        E68_ACCEPTS.iter().sum::<usize>() as f64 / n,
        total_gc_h / n,
        total_gc_u4 / n,
    ).ok();

    // E68 比較
    writeln!(md, "\n## E68-walker との比較\n").ok();
    writeln!(md, "| 手法 | Phase/種別 | 平均受理数/50試行 | 平均 gc_H | 平均 gc_u4 |").ok();
    writeln!(md, "|------|-----------|----------------|----------|-----------|").ok();
    writeln!(md,
        "| E68-walker (random 100) | ランダム×100 | {:.1} | {:+.4} | {:+.4} |",
        E68_ACCEPTS.iter().sum::<usize>() as f64 / rows.len() as f64,
        E68_GC_H, E68_GC_U4
    ).ok();
    writeln!(md,
        "| **E70 Phase1** | IDF-delta 誘導×{PHASE1} | {:.2} | — | — |",
        total_p1 as f64 / n
    ).ok();
    writeln!(md,
        "| **E70 Phase2** | ランダム×{PHASE2} | {:.2} | — | — |",
        total_p2 as f64 / n
    ).ok();

    // 考察
    writeln!(md, "\n## 考察\n").ok();
    let p1_rate = total_p1 as f64 / (n * PHASE1 as f64) * 100.0;
    let p2_rate = total_p2 as f64 / (n * PHASE2 as f64) * 100.0;
    let e68_rate = E68_ACCEPTS.iter().sum::<usize>() as f64 / (n * 100.0) * 100.0;

    writeln!(md, "### 受理率比較\n").ok();
    writeln!(md, "- **Phase1 (IDF-delta 誘導)**: {:.2}% ({}/{}試行)",
        p1_rate, total_p1, rows.len() * PHASE1).ok();
    writeln!(md, "- **Phase2 (ランダム)**: {:.2}% ({}/{}試行)",
        p2_rate, total_p2, rows.len() * PHASE2).ok();
    writeln!(md, "- **E68 ランダム基準**: {:.2}% ({}/{}試行)\n",
        e68_rate, E68_ACCEPTS.iter().sum::<usize>(), rows.len() * 100).ok();

    if p1_rate > p2_rate + 0.1 {
        writeln!(md, "IDF-delta 誘導 (Phase1) の受理率 **{:.2}%** はランダム (Phase2) の\
            **{:.2}%** を上回り、コーパス誘導が有効であることを示す。",
            p1_rate, p2_rate).ok();
    } else if p1_rate < p2_rate - 0.1 {
        writeln!(md, "Phase1 ({:.2}%) < Phase2 ({:.2}%)。IDF-delta 誘導はランダムより\
            受理率が低く、k=0 近似では有効な変異を選別できていない。",
            p1_rate, p2_rate).ok();
        writeln!(md, "考えられる原因: nibble 変換で生じる gram の大半はコーパス外であり、\
            IDF-delta の符号が実際の構文的有効性と相関しない可能性がある。").ok();
    } else {
        writeln!(md, "Phase1 ({:.2}%) ≈ Phase2 ({:.2}%)。IDF-delta 誘導の効果は\
            統計的に有意でない。nibble 変換の有効性は gram 統計で予測困難。",
            p1_rate, p2_rate).ok();
    }

    writeln!(md, "\n### E68 基準値との整合\n").ok();
    writeln!(md,
        "- 平均 gc_H: {:+.4}  (E68: {:+.4})",
        total_gc_h / n, E68_GC_H).ok();
    writeln!(md,
        "- 平均 gc_u4: {:+.4}  (E68: {:+.4})\n",
        total_gc_u4 / n, E68_GC_U4).ok();

    // ファイルごとの詳細
    writeln!(md, "## ファイル別詳細\n").ok();

    for (i, (name, res, gc_h, gc_u4)) in rows.iter().enumerate() {
        writeln!(md, "### {name}\n").ok();
        writeln!(md, "- H_start={} H_min={} gc_H={:+.4} gc_u4={:+.4}",
            res.h_start, res.h_min, gc_h, gc_u4).ok();
        writeln!(md, "- Phase1受理={}/{PHASE1}  Phase2受理={}/{PHASE2}  \
            E68受理={}/100  候補総数={}",
            res.phase1.accepts, res.phase2.accepts,
            E68_ACCEPTS[i], res.n_candidates).ok();

        if res.accepts.is_empty() {
            writeln!(md, "- *受理なし*\n").ok();
        } else {
            writeln!(md).ok();
            for acc in &res.accepts {
                let phase_str = match acc.phase {
                    1 => format!("Phase1-xcorr (rank={}, delta={:+.4})",
                            acc.rank.unwrap_or(0),
                            acc.delta_score.unwrap_or(0.0)),
                    _ => "Phase2-random".to_string(),
                };
                writeln!(md, "#### 受理 trial={} ({})", acc.trial, phase_str).ok();
                writeln!(md, "- H: {} → {}  nibble: byte[{}] {} = 0x{:x}",
                    acc.h_before, acc.h_after, acc.pos,
                    if acc.upper { "上位" } else { "下位" }, acc.nib).ok();
                writeln!(md, "- rustc 差分:").ok();
                writeln!(md, "  - Before (先頭8行):").ok();
                for line in acc.err_before.lines() {
                    writeln!(md, "    ```{line}```").ok();
                }
                writeln!(md, "  - After (先頭8行):").ok();
                for line in acc.err_after.lines() {
                    writeln!(md, "    ```{line}```").ok();
                }
                writeln!(md).ok();
            }
        }
    }

    md
}

// ── main ─────────────────────────────────────────────────────────────────────

fn main() {
    fs::create_dir_all(OUT_DIR).unwrap();

    println!("E70-XCORR: IDF-delta 誘導 nibble 置換ウォーク");
    println!("固定シード: 0x{SEED_BASE:016x}");
    println!("Phase1={PHASE1}(IDF-delta誘導) / Phase2={PHASE2}(ランダム)");
    println!("{}", "=".repeat(72));

    // コーパス読み込みと Vocab 構築
    println!("\n[1] gold コーパス読み込み中 ({CORPUS_DIR})...");
    let corpus_texts = collect_rs_texts(CORPUS_DIR);
    println!("    {}ファイル読み込み完了", corpus_texts.len());
    let vocab = build_vocab_from_corpus(&corpus_texts);
    println!("    Vocab: {} terms, nw={}", vocab.terms.len(), vocab.nw);

    println!("\n[2] 各ファイルのウォーク開始...\n");

    let mut rows: Vec<(String, WalkResult, f64, f64)> = Vec::new();

    for (fi, &name) in FILES.iter().enumerate() {
        let buggy_raw = fs::read_to_string(format!("{DATASET}/{name}.rs"))
            .unwrap_or_else(|e| panic!("buggy {name}: {e}"));
        let buggy       = strip_annotations(&buggy_raw);
        let buggy_bytes = buggy.as_bytes();

        let gold_src  = fs::read_to_string(format!("{GOLD_DIR}/{name}.rs"))
            .unwrap_or_else(|e| panic!("gold {name}: {e}"));

        let fp_buggy  = u4_freq(buggy_bytes);
        let fp_gold   = u4_freq(gold_src.as_bytes());
        let d_bg      = l2_u4(&fp_buggy, &fp_gold);

        println!("FILE: {name}  ({} bytes, u4_L2={d_bg:.2})", buggy_bytes.len());

        let seed = SEED_BASE.wrapping_add(fi as u64 * 0xdead_beef_1337);
        let res  = xcorr_walk(buggy_bytes, &vocab, seed);

        // gc_H
        let gc_h = if res.h_start == 0 { 0.0 }
                   else { (res.h_start as f64 - res.h_min as f64) / res.h_start as f64 };
        // gc_u4
        let fp_best = u4_freq(&res.best_bytes);
        let d_best  = l2_u4(&fp_best, &fp_gold);
        let gc_u4   = 1.0 - d_best / d_bg.max(1.0);

        println!("  H_start={} H_min={}", res.h_start, res.h_min);
        println!("  Phase1: {}/{PHASE1}受理  Phase2: {}/{PHASE2}受理  E68: {}/100",
            res.phase1.accepts, res.phase2.accepts, E68_ACCEPTS[fi]);
        println!("  gc_H={gc_h:+.4}  gc_u4={gc_u4:+.4}");

        rows.push((name.to_string(), res, gc_h, gc_u4));
    }

    // 集計
    let n  = rows.len() as f64;
    let avg_gc_h  = rows.iter().map(|r| r.2).sum::<f64>() / n;
    let avg_gc_u4 = rows.iter().map(|r| r.3).sum::<f64>() / n;
    let tot_p1    = rows.iter().map(|r| r.1.phase1.accepts).sum::<usize>();
    let tot_p2    = rows.iter().map(|r| r.1.phase2.accepts).sum::<usize>();

    println!("\n{}", "=".repeat(72));
    println!("平均 gc_H={avg_gc_h:+.4}  平均 gc_u4={avg_gc_u4:+.4}");
    println!("Phase1合計受理={tot_p1}/{PHASE1}×{}  Phase2合計受理={tot_p2}/{PHASE2}×{}",
        FILES.len(), FILES.len());
    println!("E68合計受理={}/{}", E68_ACCEPTS.iter().sum::<usize>(), 100 * FILES.len());

    let md = build_report(&rows, corpus_texts.len());
    let path = format!("{OUT_DIR}/result.md");
    fs::write(&path, &md).unwrap();
    println!("\n✓ result.md → {path}");
}
