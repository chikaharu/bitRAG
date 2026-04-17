/// E77-GOLDXCORR-FICTIVE: GOLD循環XCORR × 虚構挿入 (v2)
///
/// GOLD位相空間で buggy↔gold 差分信号の位相オフセット k* を求め、
/// k* 位相整列ペアによる「GOLD誘導スワップ」を実装する。
///
/// 核心:
///   Gi_only の gram g_i と Gj_only の gram g_j が GOLD空間で
///   φ(g_j) ≈ φ(g_i) + k* mod L を満たすとき → GOLD位相ペア
///   これをスワップ (同一操作で delete g_i + insert g_j) する。
///
/// 3方式比較:
///   (A) GOLD誘導スワップ: k*整列ペアを優先、残余はIDF順
///   (B) IDF降順 (E74): 挿入と削除を独立に処理
///   (C) 均一 baseline
///
/// 被覆指標:
///   uniform: inter(Gv, Gg) / |Gg|
///   idf2:    Σ_{g∈inter} idf(g)² / Σ_{g∈Gg} idf(g)²  (IDF²重み付き)
///
/// 出力:
///   results/xcorr_<name>.png          … 差分GOLD xcorr プロファイル
///   results/coverage_<name>.png       … 3方式 idf²重み被覆 曲線
///   results/result.md

use plotters::prelude::*;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::path::Path;

const DATASET:    &str = "artifacts/bitrag/experiment-38/rust_ui_dataset";
const GOLD_DIR:   &str = "artifacts/bitrag/experiment-59/gold";
const CORPUS_DIR: &str = "artifacts/bitrag/experiment-36/github_corpus";
const OUT_DIR:    &str = "artifacts/bitrag/experiment-77/results";

const FILES: &[&str] = &[
    "type-ascription",
    "type-check-defaults",
    "type-unsatisfiable",
    "typeid-consistency",
    "verbose",
];

// α ステップ数 (0..=STEPS で STEPS+1 点)
const STEPS: usize = 200;
// GOLD位相ペアと判定する許容距離 (循環距離)
const PHASE_WINDOW: usize = 32;

// ── GOLD 系列 (L=1023) ───────────────────────────────────────────────────────

fn m_seq_10(tap_poly: u32) -> Vec<i32> {
    let mut state: u32 = 1;
    let l = (1u32 << 10) - 1;
    let mut seq = Vec::with_capacity(l as usize);
    for _ in 0..l {
        let bit = (state >> 9) & 1;
        seq.push(if bit == 1 { 1i32 } else { -1i32 });
        let fb = (state & tap_poly).count_ones() & 1;
        state = ((state << 1) | fb) & 0x3FF;
    }
    seq
}

fn gold_seq() -> Vec<i32> {
    let m1 = m_seq_10(0x09);
    let l  = m1.len();
    let d  = 65usize;
    let m2: Vec<i32> = (0..l).map(|i| m1[(d * i) % l]).collect();
    (0..l).map(|i| m1[i] * m2[i]).collect()
}

// ── Gram / IDF ───────────────────────────────────────────────────────────────

fn ngram_set(text: &str) -> BTreeSet<String> {
    let ch: Vec<char> = text.chars().collect();
    let mut s = BTreeSet::new();
    for n in [2usize, 3, 4] {
        if ch.len() >= n {
            for i in 0..=ch.len() - n {
                s.insert(ch[i..i + n].iter().collect());
            }
        }
    }
    s
}

fn load_corpus(dir: &str) -> Vec<String> {
    let mut docs = Vec::new();
    fn walk(p: &Path, out: &mut Vec<String>) {
        if p.is_dir() {
            let mut es: Vec<_> = fs::read_dir(p).unwrap().filter_map(|e| e.ok()).collect();
            es.sort_by_key(|e| e.path());
            for e in es { walk(&e.path(), out); }
        } else if p.extension().map_or(false, |x| x == "rs") {
            if let Ok(t) = fs::read_to_string(p) { out.push(t); }
        }
    }
    walk(Path::new(dir), &mut docs);
    docs
}

fn build_idf(corpus_grams: &[BTreeSet<String>], n_docs: usize) -> HashMap<String, f64> {
    let mut df: HashMap<String, usize> = HashMap::new();
    for g in corpus_grams { for t in g { *df.entry(t.clone()).or_default() += 1; } }
    df.into_iter()
        .map(|(g, d)| {
            let idf = ((n_docs as f64 + 1.0) / (d as f64 + 1.0)).ln() + 1.0;
            (g, idf)
        })
        .collect()
}

// ── GOLD 位相割当 φ ──────────────────────────────────────────────────────────

fn build_phi(
    vocab:   &[&str],
    idf_map: &HashMap<String, f64>,
    l:       usize,
) -> HashMap<String, usize> {
    let mut order: Vec<(&str, f64)> = vocab.iter()
        .map(|&g| (g, *idf_map.get(g).unwrap_or(&1.0)))
        .collect();
    order.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    order.iter().enumerate()
        .map(|(rank, (g, _))| (g.to_string(), rank % l))
        .collect()
}

// ── GOLD エンコード & XCORR ──────────────────────────────────────────────────

fn gold_encode_set(
    grams: &BTreeSet<String>,
    phi:   &HashMap<String, usize>,
    gold:  &[i32],
) -> Vec<f64> {
    let l = gold.len();
    let mut d = vec![0.0f64; l];
    for g in grams {
        if let Some(&j) = phi.get(g.as_str()) {
            d[j] = gold[j] as f64;
        }
    }
    d
}

fn gold_xcorr(da: &[f64], db: &[f64]) -> Vec<f64> {
    let l = da.len().min(db.len());
    (0..l).map(|k| {
        da.iter().enumerate()
            .map(|(j, &aj)| aj * db[(j + k) % l])
            .sum::<f64>()
    }).collect()
}

fn xcorr_k_star(xcorr: &[f64]) -> (usize, f64) {
    xcorr.iter().enumerate()
        .max_by(|a, b| a.1.partial_cmp(b.1).unwrap_or(std::cmp::Ordering::Equal))
        .map(|(k, &v)| (k, v))
        .unwrap_or((0, 0.0))
}

fn phase_dist(a: usize, b: usize, l: usize) -> usize {
    let d = if a >= b { a - b } else { b - a };
    d.min(l - d)
}

// ── IDF² 重み付き coverage ───────────────────────────────────────────────────

fn idf2_coverage(
    gv:       &BTreeSet<String>,
    gold_set: &BTreeSet<String>,
    idf_map:  &HashMap<String, f64>,
) -> f64 {
    let denom: f64 = gold_set.iter().map(|g| {
        let v = *idf_map.get(g.as_str()).unwrap_or(&1.0);
        v * v
    }).sum();
    if denom < 1e-12 { return 1.0; }
    let num: f64 = gv.intersection(gold_set).map(|g| {
        let v = *idf_map.get(g.as_str()).unwrap_or(&1.0);
        v * v
    }).sum();
    num / denom
}

fn uniform_coverage(gv: &BTreeSet<String>, gold_set: &BTreeSet<String>) -> f64 {
    let inter = gv.intersection(gold_set).count();
    let denom = gold_set.len();
    if denom == 0 { 1.0 } else { inter as f64 / denom as f64 }
}

// ── GOLD 誘導スワップ構築 ────────────────────────────────────────────────────

/// k* 整列ペア (gi, gj): φ(gj) ≈ φ(gi) + k* mod L (誤差 PHASE_WINDOW 以内)
/// 残余 gi/gj は unmatched として別途処理
struct SwapPlan {
    /// (buggy-only gram, gold-only gram) のペア (GOLD整列順)
    matched_pairs: Vec<(String, String)>,
    /// ペアにならなかった gj_only gram (IDF降順)
    unmatched_gj:  Vec<String>,
    /// ペアにならなかった gi_only gram
    unmatched_gi:  Vec<String>,
}

fn build_swap_plan(
    gi_only: &[String],
    gj_only: &[String],
    phi:     &HashMap<String, usize>,
    k_star:  usize,
    l:       usize,
    idf_map: &HashMap<String, f64>,
) -> SwapPlan {
    // gj_only を位相でインデックス
    // 各 gj に対して target_phase = φ(gj)
    // 対応 gi_phase = (target_phase + L - k_star) % L  (xcorr: da[j]·db[(j+k) mod L] のため)

    // gj の位相 → gj リスト (複数 gj が同位相を持つ可能性)
    let mut gj_by_phase: BTreeMap<usize, Vec<&str>> = BTreeMap::new();
    for gj in gj_only {
        let phase = *phi.get(gj.as_str()).unwrap_or(&0);
        gj_by_phase.entry(phase).or_default().push(gj.as_str());
    }

    let mut matched_gi: BTreeSet<usize> = BTreeSet::new();
    let mut matched_gj: BTreeSet<usize> = BTreeSet::new();
    let mut pairs: Vec<(String, String, usize)> = Vec::new(); // (gi, gj, phase_score)

    for (gi_idx, gi) in gi_only.iter().enumerate() {
        let phi_gi = *phi.get(gi.as_str()).unwrap_or(&0);
        // gi が削除されると、対応 gold gram の期待位相 = (phi_gi + k_star) % L
        let target = (phi_gi + k_star) % l;
        // PHASE_WINDOW 内の gj を探す
        let mut best_gj_idx = None;
        let mut best_dist   = PHASE_WINDOW + 1;
        for (gj_idx, gj) in gj_only.iter().enumerate() {
            if matched_gj.contains(&gj_idx) { continue; }
            let phi_gj = *phi.get(gj.as_str()).unwrap_or(&0);
            let dist   = phase_dist(phi_gj, target, l);
            if dist < best_dist {
                best_dist   = dist;
                best_gj_idx = Some(gj_idx);
            }
        }
        if let Some(gj_idx) = best_gj_idx {
            matched_gi.insert(gi_idx);
            matched_gj.insert(gj_idx);
            let gj = &gj_only[gj_idx];
            pairs.push((gi.clone(), gj.clone(), best_dist));
        }
    }

    // IDF² * GOLD相関スコア順でソート (phase_dist 昇順 = より整列したペアを先に)
    pairs.sort_by_key(|(_, _, d)| *d);

    let unmatched_gj: Vec<String> = gj_only.iter().enumerate()
        .filter(|(i, _)| !matched_gj.contains(i))
        .map(|(_, g)| g.clone())
        .collect();
    let mut unmatched_gj_sorted = unmatched_gj;
    // 非マッチ gj は IDF降順
    unmatched_gj_sorted.sort_by(|a, b| {
        let ia = *idf_map.get(a.as_str()).unwrap_or(&1.0);
        let ib = *idf_map.get(b.as_str()).unwrap_or(&1.0);
        ib.partial_cmp(&ia).unwrap_or(std::cmp::Ordering::Equal)
    });

    let unmatched_gi: Vec<String> = gi_only.iter().enumerate()
        .filter(|(i, _)| !matched_gi.contains(i))
        .map(|(_, g)| g.clone())
        .collect();

    SwapPlan {
        matched_pairs: pairs.into_iter().map(|(gi, gj, _)| (gi, gj)).collect(),
        unmatched_gj:  unmatched_gj_sorted,
        unmatched_gi,
    }
}

// ── α sweep ──────────────────────────────────────────────────────────────────

fn make_gv_gold(
    buggy:    &BTreeSet<String>,
    plan:     &SwapPlan,
    alpha:    f64,
    n_gi:     usize,
    n_gj:     usize,
) -> BTreeSet<String> {
    let n_swap = ((alpha * plan.matched_pairs.len() as f64).round() as usize)
        .min(plan.matched_pairs.len());
    let n_extra_ins = {
        let total_ins = (alpha * n_gj as f64).round() as usize;
        total_ins.saturating_sub(n_swap).min(plan.unmatched_gj.len())
    };
    let n_extra_del = {
        let total_del = (alpha * n_gi as f64).round() as usize;
        total_del.saturating_sub(n_swap).min(plan.unmatched_gi.len())
    };

    let mut gv = buggy.clone();
    for (gi, gj) in plan.matched_pairs.iter().take(n_swap) {
        gv.remove(gi);
        gv.insert(gj.clone());
    }
    for gj in plan.unmatched_gj.iter().take(n_extra_ins) {
        gv.insert(gj.clone());
    }
    for gi in plan.unmatched_gi.iter().take(n_extra_del) {
        gv.remove(gi);
    }
    gv
}

fn make_gv_idf(
    buggy:   &BTreeSet<String>,
    gj_idf:  &[String],
    gi_idf:  &[String],
    alpha:   f64,
    n_gi:    usize,
    n_gj:    usize,
) -> BTreeSet<String> {
    let n_ins = (alpha * n_gj as f64).round() as usize;
    let n_del = (alpha * n_gi as f64).round() as usize;
    let mut gv = buggy.clone();
    for g in gj_idf.iter().take(n_ins) { gv.insert(g.clone()); }
    for g in gi_idf.iter().take(n_del) { gv.remove(g); }
    gv
}

fn make_gv_rank(
    buggy:   &BTreeSet<String>,
    gj_rank: &[String],
    gi_rank: &[String],
    alpha:   f64,
    n_gi:    usize,
    n_gj:    usize,
) -> BTreeSet<String> {
    let n_ins = (alpha * n_gj as f64).round() as usize;
    let n_del = (alpha * n_gi as f64).round() as usize;
    let mut gv = buggy.clone();
    for g in gj_rank.iter().take(n_ins) { gv.insert(g.clone()); }
    for g in gi_rank.iter().take(n_del) { gv.remove(g); }
    gv
}

// ── Plotters ─────────────────────────────────────────────────────────────────

fn plot_xcorr(xcorr: &[f64], k_star: usize, name: &str) {
    let path = format!("{OUT_DIR}/xcorr_{name}.png");
    let root = BitMapBackend::new(&path, (800, 300)).into_drawing_area();
    root.fill(&WHITE).unwrap();
    let max_v = xcorr.iter().cloned().fold(f64::NEG_INFINITY, f64::max).max(1.0);
    let min_v = xcorr.iter().cloned().fold(f64::INFINITY,     f64::min).min(-1.0);
    let mut chart = ChartBuilder::on(&root)
        .margin(20)
        .x_label_area_size(0)
        .y_label_area_size(0)
        .build_cartesian_2d(0usize..xcorr.len(), min_v..max_v)
        .unwrap();
    chart.configure_mesh().disable_mesh().draw().unwrap();
    chart.draw_series(LineSeries::new(
        xcorr.iter().enumerate().map(|(k, &v)| (k, v)),
        &BLUE.mix(0.6),
    )).unwrap();
    if k_star < xcorr.len() {
        chart.draw_series(std::iter::once(Circle::new(
            (k_star, xcorr[k_star]), 5, RED.filled(),
        ))).unwrap();
    }
}

fn plot_coverage_curves(
    cov_gold: &[f64],
    cov_idf:  &[f64],
    cov_rank: &[f64],
    name:     &str,
) {
    let path = format!("{OUT_DIR}/coverage_{name}.png");
    let root = BitMapBackend::new(&path, (800, 400)).into_drawing_area();
    root.fill(&WHITE).unwrap();
    let steps = cov_gold.len();
    let ymin = cov_gold.iter().chain(cov_idf.iter()).chain(cov_rank.iter())
        .cloned().fold(f64::INFINITY, f64::min);
    let ymin = (ymin - 0.02).max(0.0);
    let mut chart = ChartBuilder::on(&root)
        .margin(20)
        .x_label_area_size(0)
        .y_label_area_size(0)
        .build_cartesian_2d(0usize..steps, ymin..1.05)
        .unwrap();
    chart.configure_mesh().disable_mesh().draw().unwrap();
    chart.draw_series(LineSeries::new(
        cov_gold.iter().enumerate().map(|(i, &v)| (i, v)), &RED,
    )).unwrap();
    chart.draw_series(LineSeries::new(
        cov_idf.iter().enumerate().map(|(i, &v)| (i, v)), &BLUE,
    )).unwrap();
    chart.draw_series(LineSeries::new(
        cov_rank.iter().enumerate().map(|(i, &v)| (i, v)), &GREEN,
    )).unwrap();
}

fn auc(curve: &[f64]) -> f64 {
    if curve.len() < 2 { return 0.0; }
    let n = curve.len() - 1;
    curve.windows(2).map(|w| (w[0] + w[1]) / 2.0).sum::<f64>() / n as f64
}

fn k1_step(curve: &[f64]) -> usize {
    curve.iter().position(|&v| v >= 1.0 - 1e-9).unwrap_or(curve.len() - 1)
}

// ── メイン ───────────────────────────────────────────────────────────────────

fn main() {
    fs::create_dir_all(OUT_DIR).unwrap();

    let gold_g = gold_seq();
    let l = gold_g.len(); // 1023

    // IDF
    let corpus_docs = load_corpus(CORPUS_DIR);
    let n_corpus = corpus_docs.len();
    let corpus_grams: Vec<BTreeSet<String>> = corpus_docs.iter().map(|t| ngram_set(t)).collect();
    let idf = build_idf(&corpus_grams, n_corpus);

    // 全語彙 & φ
    let buggy_docs: Vec<String> = FILES.iter()
        .filter_map(|&f| fs::read_to_string(format!("{DATASET}/{f}.rs")).ok())
        .collect();
    let gold_docs: Vec<String> = FILES.iter()
        .filter_map(|&f| fs::read_to_string(format!("{GOLD_DIR}/{f}.rs")).ok())
        .collect();

    let mut all_grams: BTreeSet<String> = BTreeSet::new();
    for t in buggy_docs.iter().chain(gold_docs.iter()).chain(corpus_docs.iter()) {
        all_grams.extend(ngram_set(t));
    }
    let vocab_vec: Vec<&str> = all_grams.iter().map(|s| s.as_str()).collect();
    let phi = build_phi(&vocab_vec, &idf, l);

    println!("# 実験No.77: GOLD循環XCORR × 虚構挿入 (v2)\n");
    println!("GOLD L={l}  |vocab|={}", phi.len());
    println!("PHASE_WINDOW={PHASE_WINDOW}");
    println!();

    let mut md = String::new();
    md.push_str("# E77: GOLD循環XCORR × 虚構挿入 (v2)\n\n");
    md.push_str(&format!("GOLD L={l}  |vocab|={}  PHASE_WINDOW={PHASE_WINDOW}\n\n", phi.len()));
    md.push_str("## 設計\n\n");
    md.push_str("```\n");
    md.push_str("差分GOLD xcorr:\n");
    md.push_str("  da[j] = G[j] if ∃g∈Gi_only: φ(g)=j,  else 0\n");
    md.push_str("  db[j] = G[j] if ∃g∈Gj_only: φ(g)=j,  else 0\n");
    md.push_str("  xcorr[k] = Σ_j da[j] · db[(j+k) mod L]  ← 差分信号のみ\n");
    md.push_str("  k* = argmax xcorr\n");
    md.push_str("\n");
    md.push_str("GOLD誘導スワップ (方式A):\n");
    md.push_str("  gi∈Gi_only と gj∈Gj_only が phase_dist(φ(gj),(φ(gi)+k*)%L) ≤ W のとき\n");
    md.push_str("  同時に gi を削除し gj を挿入 (GOLD整列置換)\n");
    md.push_str("  非マッチ gj → IDF降順で追加挿入\n");
    md.push_str("\n");
    md.push_str("被覆指標: IDF²重み付き coverage\n");
    md.push_str("  cov_idf2 = Σ_{g∈inter(Gv,Gg)} idf(g)² / Σ_{g∈Gg} idf(g)²\n");
    md.push_str("```\n\n");
    md.push_str("## ペア別結果\n\n");

    let mut summary: Vec<(String, usize, f64, f64, usize, f64, f64, f64, f64, f64)> = Vec::new();

    for &name in FILES {
        let buggy_src = fs::read_to_string(format!("{DATASET}/{name}.rs")).unwrap_or_default();
        let gold_src  = fs::read_to_string(format!("{GOLD_DIR}/{name}.rs")).unwrap_or_default();
        let bg = ngram_set(&buggy_src);
        let gg = ngram_set(&gold_src);

        let gi_only: Vec<String> = bg.difference(&gg).cloned().collect();
        let gj_only: Vec<String> = gg.difference(&bg).cloned().collect();
        let gi_set: BTreeSet<String> = gi_only.iter().cloned().collect();
        let gj_set: BTreeSet<String> = gj_only.iter().cloned().collect();
        let n_gi = gi_only.len();
        let n_gj = gj_only.len();

        // 差分 GOLD xcorr
        let da = gold_encode_set(&gi_set, &phi, &gold_g);
        let db = gold_encode_set(&gj_set, &phi, &gold_g);
        let xcorr = gold_xcorr(&da, &db);
        let (k_star, xcorr_peak) = xcorr_k_star(&xcorr);
        let psr = if n_gi + n_gj > 0 { xcorr_peak / (n_gi + n_gj) as f64 } else { 0.0 };

        // スワップ計画
        let plan = build_swap_plan(&gi_only, &gj_only, &phi, k_star, l, &idf);
        let n_matched = plan.matched_pairs.len();

        // IDF順 gi_only
        let mut gi_idf: Vec<String> = gi_only.clone();
        gi_idf.sort_by(|a, b| {
            let ia = *idf.get(a.as_str()).unwrap_or(&1.0);
            let ib = *idf.get(b.as_str()).unwrap_or(&1.0);
            ib.partial_cmp(&ia).unwrap_or(std::cmp::Ordering::Equal)
        });
        let mut gj_idf: Vec<String> = gj_only.clone();
        gj_idf.sort_by(|a, b| {
            let ia = *idf.get(a.as_str()).unwrap_or(&1.0);
            let ib = *idf.get(b.as_str()).unwrap_or(&1.0);
            ib.partial_cmp(&ia).unwrap_or(std::cmp::Ordering::Equal)
        });

        // rank (辞書順)
        let gi_rank = gi_only.clone(); // BTreeSet → sorted
        let gj_rank = gj_only.clone();

        let init_u  = uniform_coverage(&bg, &gg);
        let init_i2 = idf2_coverage(&bg, &gg, &idf);

        // α sweep
        let mut cov_gold_i2 = vec![0.0f64; STEPS + 1];
        let mut cov_idf_i2  = vec![0.0f64; STEPS + 1];
        let mut cov_rank_i2 = vec![0.0f64; STEPS + 1];
        cov_gold_i2[0] = init_i2;
        cov_idf_i2[0]  = init_i2;
        cov_rank_i2[0] = init_i2;

        for step in 1..=STEPS {
            let alpha = step as f64 / STEPS as f64;
            let gv_g = make_gv_gold(&bg, &plan, alpha, n_gi, n_gj);
            let gv_i = make_gv_idf(&bg, &gj_idf, &gi_idf, alpha, n_gi, n_gj);
            let gv_r = make_gv_rank(&bg, &gj_rank, &gi_rank, alpha, n_gi, n_gj);
            cov_gold_i2[step] = idf2_coverage(&gv_g, &gg, &idf);
            cov_idf_i2[step]  = idf2_coverage(&gv_i, &gg, &idf);
            cov_rank_i2[step] = idf2_coverage(&gv_r, &gg, &idf);
        }

        let auc_g  = auc(&cov_gold_i2);
        let auc_i  = auc(&cov_idf_i2);
        let auc_r  = auc(&cov_rank_i2);
        let k1_g   = k1_step(&cov_gold_i2);
        let k1_i   = k1_step(&cov_idf_i2);
        let diff_gi = auc_g - auc_i;

        plot_xcorr(&xcorr, k_star, name);
        plot_coverage_curves(&cov_gold_i2, &cov_idf_i2, &cov_rank_i2, name);

        println!("### {name}");
        println!("  |Gi_only|={n_gi} |Gj_only|={n_gj} 初期被覆(idf2)={init_i2:.4}");
        println!("  k*={k_star} xcorr_peak={xcorr_peak:.2} PSR={psr:.4}");
        println!("  GOLD整列ペア={n_matched}/{n_gi} (/{n_gi}のgi側)");
        println!("  AUC: GOLD={auc_g:.4} IDF={auc_i:.4} rank={auc_r:.4}  A-B={diff_gi:+.4}");
        println!("  idf2=1.0到達: GOLD={k1_g} IDF={k1_i}");
        println!();

        md.push_str(&format!("### ペア: {name}\n\n"));
        md.push_str(&format!("|Gi_only|={n_gi} |Gj_only|={n_gj} 初期被覆(idf2)={init_i2:.4} 初期被覆(uniform)={init_u:.4}\n\n"));
        md.push_str("**差分GOLD xcorr:**\n\n");
        md.push_str(&format!("- k* = {k_star}\n"));
        md.push_str(&format!("- xcorr_peak = {xcorr_peak:.2}\n"));
        md.push_str(&format!("- PSR = {psr:.4}\n\n"));
        md.push_str("**GOLD誘導スワップ計画:**\n\n");
        md.push_str(&format!("- 整列ペア数 = {n_matched} / {n_gi} (gi側)\n"));
        md.push_str(&format!("- 非マッチ gj = {}\n\n", plan.unmatched_gj.len()));
        md.push_str("**IDF²重み付き coverage (α=0→1):**\n\n");
        md.push_str("| 方式 | AUC | idf2=1.0到達ステップ |\n");
        md.push_str("|------|-----|--------------------|\n");
        md.push_str(&format!("| (A) GOLD誘導スワップ | {auc_g:.4} | {k1_g} |\n"));
        md.push_str(&format!("| (B) IDF降順 独立処理 | {auc_i:.4} | {k1_i} |\n"));
        md.push_str(&format!("| (C) 辞書順 baseline | {auc_r:.4} | {} |\n\n",
            k1_step(&cov_rank_i2)));
        md.push_str(&format!("グラフ: `{OUT_DIR}/xcorr_{name}.png`, `{OUT_DIR}/coverage_{name}.png`\n\n"));

        let _ = init_u;
        summary.push((
            name.to_string(), k_star, xcorr_peak, psr,
            n_matched, auc_g, auc_i, auc_r, diff_gi,
            n_matched as f64 / n_gi.max(1) as f64,
        ));
    }

    println!("## 総括");
    println!("| ペア | k* | PSR | マッチ率 | AUC(A) | AUC(B) | A-B |");
    println!("|------|----|-----|---------|--------|--------|-----|");
    for (nm, ks, _pk, psr, nm_pairs, ag, ai, _ar, diff, mr) in &summary {
        println!("| {} | {} | {:.4} | {:.2} ({}ペア) | {:.4} | {:.4} | {:+.4} |",
            nm, ks, psr, mr, nm_pairs, ag, ai, diff);
    }

    md.push_str("## 総括\n\n");
    md.push_str("| ペア | k* | PSR | GOLD整列ペア | AUC(A)GOLD | AUC(B)IDF | A-B差 |\n");
    md.push_str("|------|-----|-----|------------|-----------|----------|-------|\n");
    for (nm, ks, pk, psr, nm_, ag, ai, _ar, diff, _mr) in &summary {
        md.push_str(&format!("| {} | {} | {:.4} ({:.1}) | {} | {:.4} | {:.4} | {:+.4} |\n",
            nm, ks, psr, pk, nm_, ag, ai, diff));
    }

    md.push_str("\n## 考察\n\n");
    let gold_wins = summary.iter().filter(|s| s.8 > 0.0005).count();
    let idf_wins  = summary.iter().filter(|s| s.8 < -0.0005).count();
    md.push_str("### GOLD誘導スワップ vs IDF独立処理\n\n");
    md.push_str(&format!("- A > B: {gold_wins}/5  B > A: {idf_wins}/5\n\n"));
    md.push_str("```\n");
    md.push_str("IDF²重み付き coverage での差が生じる条件:\n");
    md.push_str("  GOLD誘導スワップが有利 ← 高IDF gramが k*整列ペアに多く含まれる\n");
    md.push_str("  IDF独立処理が有利 ← 高IDF gramが位相的に分散 (整列ペアに入らない)\n");
    md.push_str("\n");
    md.push_str("PSR (peak / |Gi_only|+|Gj_only|) は xcorr の集中度:\n");
    md.push_str("  PSR高 → gi_only と gj_only が GOLD空間で一点に集中\n");
    md.push_str("        → k*整列ペアが多い → GOLD誘導スワップ有効\n");
    md.push_str("  PSR低 → 位相散在 → GOLD誘導効果小\n");
    md.push_str("```\n");

    let result_path = format!("{OUT_DIR}/result.md");
    fs::write(&result_path, &md).unwrap();
    println!("\n=== 保存: {result_path} ===");
}
