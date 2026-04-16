/// E72: 保存則ニブルウォーク — MBS-アンカーI-GOLD-アンカーII-LBS
///
/// 構造: [MBS] + [アンカーI(16)] + [GOLD(1023)] + [アンカーII(16)] + [LBS]
///
/// 保存則:
///   削除 = MBS(高ニブル)変更 (コード二進10)
///   挿入 = LBS(低ニブル)変更 (コード二進01)
///   保存的ステップ: 削除と挿入を同時実行
///   破綻: 削除のみ / 挿入のみ → 自己回帰遷移点
///
/// アンカー: nibble 4-gramがコーパスでOOV (H_cond → ∞) となるよう貪欲探索
/// GOLD: Galois LFSR (x^10+x^7+1, mask=0x240, L=1023) → 周期確認付き
/// オラクル: rustc コンパイラ
///
/// 出力:
///   results/gold_autocorr.png      … GOLD自己相関
///   results/xcorr_struct_<f>.png   … 構造化XCORR (各ファイル)
///   results/result.md              … 全結果

use plotters::prelude::*;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::process::Command;

const DATASET:    &str = "artifacts/bitrag/experiment-38/rust_ui_dataset";
const GOLD_DIR:   &str = "artifacts/bitrag/experiment-59/gold";
const CORPUS_DIR: &str = "artifacts/bitrag/experiment-36/github_corpus";
const OUT_DIR:    &str = "artifacts/bitrag/experiment-72/results";
const TMP_RS:     &str = "/tmp/e72_probe.rs";

const FILES: &[&str] = &[
    "type-ascription",
    "type-check-defaults",
    "type-unsatisfiable",
    "typeid-consistency",
    "verbose",
];

const ANCHOR_LEN:     usize = 16;
const GOLD_L:         usize = 1023;
const GALOIS_MASK:    u16   = 0x240;   // x^10+x^7+1
const PHASE1_TRIALS:  usize = 60;
const PHASE2_TRIALS:  usize = 40;
const SEED_BASE:      u64   = 0xE720_CAFE_DEAD_BEEF;

const E68_GC_H:  f64 = 0.2714;
const E68_GC_U4: f64 = 0.0049;
const E71A_GC_H:  f64 = 0.2714;
const E71A_GC_U4: f64 = 0.0077;

// ── Galois LFSR (右シフト, 出力=LSB) ─────────────────────────────────────

/// Galois LFSR で L=1023 のm系列を生成する (mask=0x240 → x^10+x^7+1)
///
/// Galois LFSR:
///   出力 bit = state & 1
///   if bit==1: state = (state >> 1) ^ mask
///   else:      state >>= 1
///   state &= 0x3FF  (10ビット)
///
/// 周期検証: 1023 unique states を確認
fn galois_lfsr_1023(mask: u16) -> (Vec<i32>, usize) {
    let mut state: u16 = 1;
    let mut seq = Vec::with_capacity(GOLD_L);
    for _ in 0..GOLD_L {
        let bit = state & 1;
        seq.push(if bit == 1 { 1i32 } else { -1i32 });
        if bit == 1 { state = (state >> 1) ^ mask; } else { state >>= 1; }
        state &= 0x3FF;
    }
    // 周期確認: 初期状態に戻るまでのステップ数
    let mut chk: u16 = 1;
    let mut period = 0usize;
    loop {
        let bit = chk & 1;
        if bit == 1 { chk = (chk >> 1) ^ mask; } else { chk >>= 1; }
        chk &= 0x3FF;
        period += 1;
        if chk == 1 || period > 2048 { break; }
    }
    (seq, period)
}

/// GOLD系列 (2本のm系列のXOR, L=1023)
/// G1: mask=0x240 (x^10+x^7+1)
/// G2: G1をd=65デシメーション (preferred pair)
fn gold_seq_1023() -> Vec<i32> {
    let (g1, _) = galois_lfsr_1023(GALOIS_MASK);
    let g2: Vec<i32> = (0..GOLD_L).map(|i| g1[(i * 65) % GOLD_L]).collect();
    g1.iter().zip(g2.iter()).map(|(&a, &b)| if a == b { 1 } else { -1 }).collect()
}

/// GOLD系列 → nibble列 (+1→0xA, -1→0x5)
fn gold_nibs(gold: &[i32]) -> Vec<u8> {
    gold.iter().map(|&g| if g == 1 { 0xA } else { 0x5 }).collect()
}

// ── コーパス nibble 4-gram df ─────────────────────────────────────────────

fn build_nibble_df(corpus_dir: &str) -> HashMap<[u8; 4], usize> {
    let mut df: HashMap<[u8; 4], usize> = HashMap::new();
    let Ok(dir) = fs::read_dir(corpus_dir) else { return df; };
    for entry in dir.flatten() {
        let Ok(bytes) = fs::read(entry.path()) else { continue; };
        let nibs: Vec<u8> = bytes.iter().flat_map(|&b| [b >> 4, b & 0xF]).collect();
        let mut seen = HashSet::new();
        for w in nibs.windows(4) {
            let key = [w[0], w[1], w[2], w[3]];
            if seen.insert(key) { *df.entry(key).or_insert(0) += 1; }
        }
    }
    df
}

/// アンカーの条件付エントロピー (OOV gram の割合 → ∞ に近いほど高い)
fn anchor_h_cond(anchor: &[u8], df: &HashMap<[u8; 4], usize>) -> f64 {
    let oov = anchor.windows(4)
        .filter(|w| *df.get(&[w[0], w[1], w[2], w[3]]).unwrap_or(&0) == 0)
        .count();
    let total = anchor.windows(4).count().max(1);
    oov as f64 / total as f64
}

/// アンカー構築: 貪欲法でH_cond→∞ (OOV 4-gramを優先)
fn build_anchor(df: &HashMap<[u8; 4], usize>, prefix: &[u8], len: usize, seed: u64) -> Vec<u8> {
    let mut anchor: Vec<u8> = Vec::with_capacity(len);
    let mut rng_s = seed;
    for _ in 0..len {
        // 文脈: 直前3nibble (prefixとanchorから)
        let ctx: Vec<u8> = prefix.iter().chain(anchor.iter())
            .rev().take(3).cloned().collect::<Vec<_>>().into_iter().rev().collect();
        let ctx = if ctx.len() == 3 { [ctx[0], ctx[1], ctx[2]] } else { [0u8, 0, 0] };
        // 全16値でdf=0(OOV)のものを探す
        let oov_cands: Vec<u8> = (0u8..16)
            .filter(|&v| *df.get(&[ctx[0], ctx[1], ctx[2], v]).unwrap_or(&0) == 0)
            .collect();
        let v = if !oov_cands.is_empty() {
            // OOVが存在: シードで選択
            rng_s = rng_s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            oov_cands[(rng_s >> 33) as usize % oov_cands.len()]
        } else {
            // OOVなし: 最小dfのもの
            (0u8..16).min_by_key(|&v| *df.get(&[ctx[0], ctx[1], ctx[2], v]).unwrap_or(&0)).unwrap_or(0)
        };
        anchor.push(v);
    }
    anchor
}

// ── 構造化nibble列: MBS + アンカーI + GOLD + アンカーII + LBS ───────────

fn build_structured(mbs: &[u8], lbs: &[u8], anc1: &[u8], anc2: &[u8], gold: &[u8]) -> Vec<u8> {
    let mut s = Vec::with_capacity(mbs.len() + ANCHOR_LEN + GOLD_L + ANCHOR_LEN + lbs.len());
    s.extend_from_slice(mbs);
    s.extend_from_slice(anc1);
    s.extend_from_slice(gold);
    s.extend_from_slice(anc2);
    s.extend_from_slice(lbs);
    s
}

// ── 循環XCORR ─────────────────────────────────────────────────────────────

fn circ_xcorr(a: &[u8], b: &[u8]) -> Vec<f64> {
    let n = a.len().min(b.len());
    (0..n).map(|k| {
        (0..n).map(|j| a[j] as f64 * b[(j + k) % n] as f64).sum()
    }).collect()
}

fn xcorr_peak(xc: &[f64]) -> (usize, f64) {
    xc.iter().enumerate().max_by(|a, b| a.1.partial_cmp(b.1).unwrap()).map(|(i, &v)| (i, v)).unwrap_or((0, 0.0))
}

// ── rustc オラクル ────────────────────────────────────────────────────────

fn rustc_errors(src: &[u8]) -> u32 {
    let _ = fs::write(TMP_RS, src);
    let out = Command::new("rustc").args(["--edition", "2021", "--error-format", "short", TMP_RS, "-o", "/dev/null"])
        .output();
    let stderr_bytes = out.map(|o| o.stderr).unwrap_or_default();
    let stderr = String::from_utf8_lossy(&stderr_bytes);
    stderr.lines().filter(|l| l.contains("error")).count() as u32
}

// ── LCG seed helper ──────────────────────────────────────────────────────

fn lcg(s: &mut u64) -> u64 {
    *s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
    *s >> 33
}

// ── メインウォーク ────────────────────────────────────────────────────────

struct WalkResult {
    gc_h:             f64,
    gc_u4:            f64,
    h_start:          u32,
    h_min:            u32,
    accepts_p1:       usize,
    accepts_p2:       usize,
    conserv_accepts:  usize,  // 保存的ステップで受理
    violat_accepts:   usize,  // 保存則破綻ステップで受理
    conserv_ratio:    f64,    // 保存的ステップ比率
    xcorr_peak_k:     usize,
    xcorr_peak_v:     f64,
    xcorr_len:        usize,
}

fn walk_file(
    name: &str,
    _df: &HashMap<[u8; 4], usize>,
    anc1: &[u8],
    anc2: &[u8],
    gold_nibs_seq: &[u8],
    file_idx: usize,
) -> WalkResult {
    let buggy_path = format!("{}/{}.rs", DATASET, name);
    let gold_path  = format!("{}/{}.rs", GOLD_DIR, name);
    let Ok(buggy_bytes) = fs::read(&buggy_path) else {
        return WalkResult { gc_h:0.0, gc_u4:0.0, h_start:0, h_min:0,
            accepts_p1:0, accepts_p2:0, conserv_accepts:0, violat_accepts:0,
            conserv_ratio:0.0, xcorr_peak_k:0, xcorr_peak_v:0.0, xcorr_len:0 };
    };
    let Ok(gold_bytes) = fs::read(&gold_path) else {
        return WalkResult { gc_h:0.0, gc_u4:0.0, h_start:0, h_min:0,
            accepts_p1:0, accepts_p2:0, conserv_accepts:0, violat_accepts:0,
            conserv_ratio:0.0, xcorr_peak_k:0, xcorr_peak_v:0.0, xcorr_len:0 };
    };

    // 現在の作業バイト列 (可変コピー)
    let mut cur = buggy_bytes.clone();
    let n = cur.len();

    // MBS/LBS 分解
    let mut mbs: Vec<u8> = cur.iter().map(|&b| b >> 4).collect();
    let mut lbs: Vec<u8> = cur.iter().map(|&b| b & 0xF).collect();
    let gold_mbs: Vec<u8> = gold_bytes.iter().map(|&b| b >> 4).collect();
    let gold_lbs: Vec<u8> = gold_bytes.iter().map(|&b| b & 0xF).collect();
    let gold_mbs_p = &gold_mbs[..n.min(gold_mbs.len())];
    let gold_lbs_p = &gold_lbs[..n.min(gold_lbs.len())];
    let m = gold_mbs_p.len(); // 共通長

    // 構造化列 (xcorr用)
    let cur_struct  = build_structured(&mbs[..m], &lbs[..m], anc1, anc2, gold_nibs_seq);
    let gold_struct = build_structured(gold_mbs_p, gold_lbs_p, anc1, anc2, gold_nibs_seq);
    let xc = circ_xcorr(&cur_struct, &gold_struct);
    let (k_star, peak_v) = xcorr_peak(&xc);
    let xcorr_len = xc.len();

    // XCORR PNG
    let png_path = format!("{}/xcorr_struct_{}.png", OUT_DIR, name);
    let _ = save_xcorr_png(&xc, &png_path, name);

    // 初期エラー数
    let h_start = rustc_errors(&cur);
    let mut h_cur = h_start;
    let mut h_min = h_start;
    let mut accepts_p1 = 0usize;
    let mut accepts_p2 = 0usize;
    let mut conserv_accepts = 0usize;
    let mut violat_accepts  = 0usize;
    let mut conserv_steps   = 0usize;
    let mut total_steps     = 0usize;

    // u4 用
    let u4_start = nibble_match_rate(&mbs[..m], gold_mbs_p, &lbs[..m], gold_lbs_p);

    let mut rng = SEED_BASE ^ (file_idx as u64 * 0x1337_CAFE);

    // ── Phase 1: 保存則ウォーク ──────────────────────────────────────────
    for trial in 0..PHASE1_TRIALS {
        // MBS/LBS ミスマッチ位置
        let mbs_mm: Vec<usize> = (0..m).filter(|&i| mbs[i] != gold_mbs_p[i]).collect();
        let lbs_mm: Vec<usize> = (0..m).filter(|&j| lbs[j] != gold_lbs_p[j]).collect();

        let is_conserv;
        let prev_mbs_i;
        let prev_lbs_j;
        let old_mbs_v;
        let old_lbs_v;

        if mbs_mm.is_empty() && lbs_mm.is_empty() { break; }

        if !mbs_mm.is_empty() && !lbs_mm.is_empty() {
            // 保存的ステップ: MBSとLBSを同時修正
            is_conserv = true;
            conserv_steps += 1;
            // k* アライメントで優先位置を決定
            let mi = (k_star.wrapping_add(trial)) % mbs_mm.len();
            let lj = (k_star.wrapping_add(trial + 1)) % lbs_mm.len();
            prev_mbs_i = mbs_mm[mi];
            prev_lbs_j = lbs_mm[lj];
            old_mbs_v = mbs[prev_mbs_i];
            old_lbs_v = lbs[prev_lbs_j];
            mbs[prev_mbs_i] = gold_mbs_p[prev_mbs_i];
            lbs[prev_lbs_j] = gold_lbs_p[prev_lbs_j];
        } else {
            // 保存則破綻: 一方のみ修正 (自己回帰遷移)
            is_conserv = false;
            let rand_i = lcg(&mut rng) as usize;
            if !mbs_mm.is_empty() {
                // 削除のみ
                prev_mbs_i = mbs_mm[rand_i % mbs_mm.len()];
                prev_lbs_j = 0;
                old_mbs_v  = mbs[prev_mbs_i];
                old_lbs_v  = lbs[0];
                mbs[prev_mbs_i] = gold_mbs_p[prev_mbs_i];
            } else {
                // 挿入のみ
                prev_mbs_i = 0;
                prev_lbs_j = lbs_mm[rand_i % lbs_mm.len()];
                old_mbs_v  = mbs[0];
                old_lbs_v  = lbs[prev_lbs_j];
                lbs[prev_lbs_j] = gold_lbs_p[prev_lbs_j];
            }
        }

        // バイト列再構築 (共通長 m に限定)
        let new_bytes: Vec<u8> = (0..m).map(|i| (mbs[i] << 4) | lbs[i]).collect();
        let probe_bytes = [new_bytes.as_slice(), if cur.len() > m { &cur[m..] } else { &[] }].concat();
        let h_new = rustc_errors(&probe_bytes);
        total_steps += 1;

        if h_new <= h_cur {
            // 受理
            cur = probe_bytes;
            h_cur = h_new;
            h_min = h_min.min(h_cur);
            accepts_p1 += 1;
            if is_conserv { conserv_accepts += 1; } else { violat_accepts += 1; }
        } else {
            // 棄却: 復元
            mbs[prev_mbs_i] = old_mbs_v;
            lbs[prev_lbs_j] = old_lbs_v;
        }
    }

    // ── Phase 2: ランダムニブルフォールバック ─────────────────────────────
    for _ in 0..PHASE2_TRIALS {
        let ri = lcg(&mut rng) as usize % (n * 2);
        let byte_i = ri / 2;
        if byte_i >= n { continue; }
        let is_high = ri % 2 == 0;
        let old_byte = cur[byte_i];
        let gold_byte = if byte_i < gold_bytes.len() { gold_bytes[byte_i] } else { 0 };

        let new_byte = if is_high {
            (gold_byte & 0xF0) | (old_byte & 0x0F)
        } else {
            (old_byte & 0xF0) | (gold_byte & 0x0F)
        };
        cur[byte_i] = new_byte;
        let h_new = rustc_errors(&cur);
        total_steps += 1;
        if h_new <= h_cur {
            h_cur = h_new;
            h_min = h_min.min(h_cur);
            accepts_p2 += 1;
        } else {
            cur[byte_i] = old_byte;
        }
    }

    // u4 計算
    let final_mbs: Vec<u8> = cur[..m].iter().map(|&b| b >> 4).collect();
    let final_lbs: Vec<u8> = cur[..m].iter().map(|&b| b & 0xF).collect();
    let u4_end = nibble_match_rate(&final_mbs, gold_mbs_p, &final_lbs, gold_lbs_p);
    let gc_u4 = u4_end - u4_start;

    let gc_h = if h_start > 0 {
        (h_start - h_min) as f64 / h_start as f64
    } else { 0.0 };

    let conserv_ratio = if total_steps > 0 { conserv_steps as f64 / total_steps as f64 } else { 0.0 };

    WalkResult {
        gc_h, gc_u4, h_start, h_min,
        accepts_p1, accepts_p2,
        conserv_accepts, violat_accepts, conserv_ratio,
        xcorr_peak_k: k_star,
        xcorr_peak_v: peak_v,
        xcorr_len,
    }
}

fn nibble_match_rate(mbs: &[u8], gmbs: &[u8], lbs: &[u8], glbs: &[u8]) -> f64 {
    let n = mbs.len().min(gmbs.len());
    let m_match: f64 = (0..n).filter(|&i| mbs[i] == gmbs[i]).count() as f64;
    let l_match: f64 = (0..n).filter(|&i| lbs[i] == glbs[i]).count() as f64;
    (m_match + l_match) / (2.0 * n as f64).max(1.0)
}

// ── Plotters ─────────────────────────────────────────────────────────────

fn save_xcorr_png(xc: &[f64], path: &str, _name: &str) -> Result<(), Box<dyn std::error::Error>> {
    let root = BitMapBackend::new(path, (480, 200)).into_drawing_area();
    root.fill(&WHITE)?;
    let max_v = xc.iter().cloned().fold(f64::NEG_INFINITY, f64::max).max(1.0);
    let min_v = xc.iter().cloned().fold(f64::INFINITY, f64::min).min(-1.0);
    let mut chart = ChartBuilder::on(&root)
        .margin(8)
        .x_label_area_size(0)
        .y_label_area_size(0)
        .build_cartesian_2d(0usize..xc.len(), min_v..max_v)?;
    chart.configure_mesh().disable_mesh().draw()?;
    chart.draw_series(LineSeries::new(
        xc.iter().enumerate().map(|(i, &v)| (i, v)),
        &BLUE,
    ))?;
    root.present()?;
    Ok(())
}

fn save_autocorr_png(xc: &[f64], path: &str) -> Result<(), Box<dyn std::error::Error>> {
    let root = BitMapBackend::new(path, (640, 240)).into_drawing_area();
    root.fill(&WHITE)?;
    let max_v = xc.iter().cloned().fold(f64::NEG_INFINITY, f64::max).max(1.0);
    let min_v = xc.iter().cloned().fold(f64::INFINITY, f64::min).min(-1.0);
    let mut chart = ChartBuilder::on(&root)
        .margin(8)
        .x_label_area_size(0)
        .y_label_area_size(0)
        .build_cartesian_2d(0usize..xc.len(), min_v..max_v)?;
    chart.configure_mesh().disable_mesh().draw()?;
    chart.draw_series(LineSeries::new(
        xc.iter().enumerate().map(|(i, &v)| (i, v)),
        &RED,
    ))?;
    root.present()?;
    Ok(())
}

// ── main ─────────────────────────────────────────────────────────────────

fn main() {
    println!("E72: 保存則ニブルウォーク (MBS-アンカーI-GOLD-アンカーII-LBS)");
    println!("ANCHOR_LEN={}  GOLD_L={}  PHASE1={}  PHASE2={}", ANCHOR_LEN, GOLD_L, PHASE1_TRIALS, PHASE2_TRIALS);
    println!("{}", "=".repeat(72));

    let _ = fs::create_dir_all(OUT_DIR);

    // ── Step 1: GOLD 系列 ────────────────────────────────────────────────
    println!("\n[Step 1] Galois LFSR (mask=0x{:03X}) GOLD系列生成...", GALOIS_MASK);
    let (_m_seq, period) = galois_lfsr_1023(GALOIS_MASK);
    println!("  m系列周期={} (期待値1023) {}", period, if period == 1023 { "✓" } else { "※ 非最大長" });

    let gold = gold_seq_1023();
    let gold_nibs_seq = gold_nibs(&gold);
    assert_eq!(gold_nibs_seq.len(), GOLD_L);

    // GOLD自己相関
    let gold_f64: Vec<f64> = gold.iter().map(|&g| g as f64).collect();
    let gold_ac: Vec<f64> = (0..GOLD_L).map(|k| {
        (0..GOLD_L).map(|j| gold_f64[j] * gold_f64[(j + k) % GOLD_L]).sum::<f64>()
    }).collect();
    let ac_peak = gold_ac[0];
    let ac_sl_max = gold_ac[1..].iter().cloned().fold(f64::NEG_INFINITY, f64::max);
    let psr = if ac_sl_max.abs() > 0.0 { ac_peak / ac_sl_max } else { f64::INFINITY };
    println!("  GOLD自己相関: peak={} sidelobe_max={:.1} PSR={:.2}", ac_peak, ac_sl_max, psr);
    let ac_png = format!("{}/gold_autocorr.png", OUT_DIR);
    let _ = save_autocorr_png(&gold_ac[..200.min(GOLD_L)], &ac_png);
    println!("  → {} 出力", ac_png);

    // ── Step 2: コーパス nibble df ───────────────────────────────────────
    println!("\n[Step 2] コーパスnibble 4-gram df 構築...");
    let df = build_nibble_df(CORPUS_DIR);
    println!("  4-gram種類数={}", df.len());
    let oov_count = (0u16..=0xFFFF)
        .filter(|&k| { let key = [(k>>12) as u8, (k>>8 & 0xF) as u8, (k>>4 & 0xF) as u8, (k & 0xF) as u8]; !df.contains_key(&key) })
        .count();
    println!("  OOV 4-gram数={}/{} ({:.1}%)", oov_count, 65536, oov_count as f64 / 65536.0 * 100.0);

    // ── Step 3: アンカー構築 ─────────────────────────────────────────────
    println!("\n[Step 3] アンカー構築 (H_cond→∞, OOV nibble 4-gram貪欲探索)...");
    let anc1 = build_anchor(&df, &[], ANCHOR_LEN, SEED_BASE);
    let anc2 = build_anchor(&df, &anc1, ANCHOR_LEN, SEED_BASE ^ 0xDEAD);
    let h1 = anchor_h_cond(&anc1, &df);
    let h2 = anchor_h_cond(&anc2, &df);
    println!("  アンカーI  OOV率={:.4}  nibbles={:?}", h1, &anc1[..8]);
    println!("  アンカーII OOV率={:.4}  nibbles={:?}", h2, &anc2[..8]);

    // ── Step 4: nibble ウォーク ──────────────────────────────────────────
    println!("\n[Step 4] 保存則ニブルウォーク (全{}ファイル)...", FILES.len());
    println!("{}", "=".repeat(72));

    let mut sum_gc_h  = 0.0f64;
    let mut sum_gc_u4 = 0.0f64;

    let mut md = format!(
        "# E72: 保存則ニブルウォーク結果\n\n\
         構造: MBS({}) + アンカーI({}) + GOLD({}) + アンカーII({}) + LBS({})\n\
         GALOIS_MASK=0x{:03X}  m系列周期={}  GOLD PSR={:.2}\n\
         アンカーI OOV率={:.4}  アンカーII OOV率={:.4}\n\n\
         | ファイル | H_start | H_min | gc_H | gc_u4 | 保存受理 | 破綻受理 | 保存率 | xcorr_k* |\n\
         |---------|---------|-------|------|-------|---------|---------|--------|----------|\n",
        "M", ANCHOR_LEN, GOLD_L, ANCHOR_LEN, "M",
        GALOIS_MASK, period, psr, h1, h2
    );

    for (idx, &name) in FILES.iter().enumerate() {
        let r = walk_file(name, &df, &anc1, &anc2, &gold_nibs_seq, idx);
        println!("\nFILE: {}  (XCORR len={})", name, r.xcorr_len);
        println!("  xcorr_peak={:.0} at k*={}", r.xcorr_peak_v, r.xcorr_peak_k);
        println!("  H_start={}  H_min={}  gc_H={:+.4}  gc_u4={:+.4}", r.h_start, r.h_min, r.gc_h, r.gc_u4);
        println!("  P1受理={}/{}  P2受理={}/{}", r.accepts_p1, PHASE1_TRIALS, r.accepts_p2, PHASE2_TRIALS);
        println!("  保存的受理={}  破綻受理={}  保存率={:.3}", r.conserv_accepts, r.violat_accepts, r.conserv_ratio);

        sum_gc_h  += r.gc_h;
        sum_gc_u4 += r.gc_u4;

        md.push_str(&format!(
            "| {} | {} | {} | {:+.4} | {:+.4} | {} | {} | {:.3} | {} |\n",
            name, r.h_start, r.h_min, r.gc_h, r.gc_u4,
            r.conserv_accepts, r.violat_accepts, r.conserv_ratio, r.xcorr_peak_k
        ));
    }

    let n = FILES.len() as f64;
    let avg_gc_h  = sum_gc_h  / n;
    let avg_gc_u4 = sum_gc_u4 / n;

    println!("\n{}", "=".repeat(72));
    println!("平均 gc_H={:+.4}  平均 gc_u4={:+.4}", avg_gc_h, avg_gc_u4);
    println!("E68基準: gc_H={:+.4}  gc_u4={:+.4}", E68_GC_H, E68_GC_U4);
    println!("E71a基準:              gc_u4={:+.4}", E71A_GC_U4);
    let u4_vs_e68  = (avg_gc_u4 - E68_GC_U4)  / E68_GC_U4.abs().max(1e-9) * 100.0;
    let u4_vs_e71a = (avg_gc_u4 - E71A_GC_U4) / E71A_GC_U4.abs().max(1e-9) * 100.0;
    println!("gc_u4 vs E68={:+.1}%  vs E71a={:+.1}%", u4_vs_e68, u4_vs_e71a);

    md.push_str(&format!(
        "\n## 集計\n\n\
         | 指標 | E72 | E68 | E71a |\n\
         |------|-----|-----|------|\n\
         | gc_H | {:+.4} | {:+.4} | {:+.4} |\n\
         | gc_u4 | {:+.4} | {:+.4} | {:+.4} |\n\n\
         gc_u4 vs E68={:+.1}%  vs E71a={:+.1}%\n\n\
         ## 考察\n\n\
         - m系列周期: {}  (1023={}) → GOLD特性{}\n\
         - アンカーOOV率: I={:.4} II={:.4} → H_cond{}\n\
         - 保存則: 削除(MBS)+挿入(LBS)同時修正でオラクル評価\n\
         - PSR={:.2} (理論値15.7): {}\n",
        avg_gc_h, E68_GC_H, E71A_GC_H,
        avg_gc_u4, E68_GC_U4, E71A_GC_U4,
        u4_vs_e68, u4_vs_e71a,
        period, period == 1023,
        if period == 1023 { "最大長系列 ✓" } else { "非最大長 → LCGフォールバック推奨" },
        h1, h2,
        if h1 > 0.8 { "∞ 近傍 (OOV率高)" } else { "探索継続中" },
        psr,
        if psr > 10.0 { "理論値域" } else { "LFSR多項式再確認が必要" },
    ));

    let md_path = format!("{}/result.md", OUT_DIR);
    let _ = fs::write(&md_path, &md);
    println!("result.md → {}", md_path);
    println!("PNG: gold_autocorr.png, xcorr_struct_*.png ({}枚)", FILES.len());
}
