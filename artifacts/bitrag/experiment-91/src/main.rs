/// E91-CGBT: CyclicGoldBitTree
///
/// 実験目的:
///   n4_gram_circ → MBS-Gg-LBS フレーム → XOR バタフライ集約 →
///   深度別分割基準 (Gini/Tropical/Gradient/Laplacian/Sort) →
///   グリーディ決定木 + 7-seed ランダムフォレスト →
///   Plotters ヒートマップ/syndrome 棒グラフ出力
///
/// 制約:
///   - float 禁止 (整数/bit 演算のみ)
///   - ハイパーパラメータ禁止 (決定論的)
///   - 実プロセス起動なし
///   - LLM = Rust 内の決定論的 bit→分類器 (外部 API なし)
///
/// 数学的対応:
///   - XOR バタフライ ≅ WHT (Walsh-Hadamard 変換)
///   - MBS-Gg-LBS ≅ CDMA 拡散 (Gold コード搬送波)
///   - 根サンプル ≅ GF(2) シンドローム
///   - n4 循環シフト ≅ GF(2) 循環畳み込み
///   - 葉 ID 体系 ≅ Kademlia DHT (XNOR 距離空間)

use bitrag_core::gold_cycle::gold_seq;
use bitrag_core::object_capsule::n4_gram_circ;
use plotters::prelude::*;
use plotters::style::{register_font, FontStyle};
use std::fs;

// ── 定数 ────────────────────────────────────────────────────────────────────

const DEPTH: usize      = 8;               // 2^8 = 256 葉
const N_LEAVES: usize   = 1 << DEPTH;      // 256
const N_NODES: usize    = N_LEAVES * 2;    // 512 (0 番は未使用, 1..=511)
const N_FILES: usize    = 20;              // pass + fail それぞれ 20 件
const N_SEEDS: usize    = 7;              // ランダムフォレスト木の数
const GOLD_PHASE_STEP: usize = 146;        // gcd(146, 1023) = 1
const N_CRITERIA: usize = 6;              // 分割基準数

const PASS_DIR: &str    = "artifacts/bitrag/dataset-rustc-ui/pass";
const FAIL_DIR: &str    = "artifacts/bitrag/dataset-rustc-ui/fail";
const OUT_DIR:  &str    = "artifacts/bitrag/experiment-91/results";
const FONT_DIR: &str    = "artifacts/bitrag/assets/fonts";
const FAM_SANS: &str    = "Liberation Sans";

// ── フォント登録 ────────────────────────────────────────────────────────────

fn setup_fonts() {
    let reg = |name: &str, style: FontStyle, filename: &str| {
        let path = format!("{}/{}", FONT_DIR, filename);
        if let Ok(bytes) = fs::read(&path) {
            let _ = register_font(name, style, Box::leak(bytes.into_boxed_slice()));
        }
    };
    reg(FAM_SANS, FontStyle::Normal, "LiberationSans-Regular.ttf");
    reg(FAM_SANS, FontStyle::Bold,   "LiberationSans-Bold.ttf");
}

// ── n4 循環シフト (各 4-bit nibble を独立に 1-bit 右シフト・環状) ─────────

/// 64-bit ワードの各 nibble (4-bit) を 1-bit 右循環シフトする。
/// 右端ビット (bit0 of nibble) → 左端 (bit3 of nibble)。
#[allow(dead_code)]
#[inline]
fn n4_cyclic_right(w: u64) -> u64 {
    let mut r = 0u64;
    for i in 0..16usize {
        let nib = (w >> (4 * i)) & 0xF;
        let s   = ((nib >> 1) | ((nib & 1) << 3)) & 0xF;
        r |= s << (4 * i);
    }
    r
}

/// k 回の n4 右循環シフト (k=0..3 のみ使用)
#[allow(dead_code)]
#[inline]
fn n4_cyclic_right_k(w: u64, k: usize) -> u64 {
    let mut v = w;
    for _ in 0..k { v = n4_cyclic_right(v); }
    v
}

// ── MBS-Gg-LBS フレーマー ────────────────────────────────────────────────────

/// 64-bit 生ワードを MBS(16b)|Gg(32b)|LBS(16b) に組み立てる。
///
/// - MBS: bits 63-48 (nibble 12-15 のデータ)
/// - Gg:  bits 47-16 (GOLD 系列の連続 32 bit)
/// - LBS: bits 15- 0 (nibble 0-3 のデータ)
/// - Gg には seed_phase + leaf_idx * 4 から始まる GOLD bits を詰め、
///   8-nibble n4 右循環シフトを適用する。
#[inline]
fn frame_mbs_gg_lbs(raw: u64, leaf_idx: usize, gold_bits: &[u8], gold_phase: usize) -> u64 {
    let l   = gold_bits.len(); // 1023
    let mbs = (raw >> 48) & 0x0000_FFFF;
    let lbs =  raw        & 0x0000_FFFF;

    // 32-bit GOLD セグメント (8 nibble)
    let gg_raw: u64 = (0..32usize).fold(0u64, |acc, b| {
        let pos  = (gold_phase + leaf_idx * 4 + b) % l;
        let bit  = gold_bits[pos] as u64;
        acc | (bit << b)
    });

    // n4 右循環シフト (8 nibble 分)
    let gg_shifted = {
        let mut r = 0u64;
        for i in 0..8usize {
            let nib = (gg_raw >> (4 * i)) & 0xF;
            let s   = ((nib >> 1) | ((nib & 1) << 3)) & 0xF;
            r |= s << (4 * i);
        }
        r & 0xFFFF_FFFF
    };

    (mbs << 48) | (gg_shifted << 16) | lbs
}

// ── 葉ワード生成 ─────────────────────────────────────────────────────────────

/// bytes → n4_gram_circ → 16 grams/u64 パッキング → 葉ワード Vec<u64>
fn build_leaf_words(bytes: &[u8]) -> Vec<u64> {
    let grams = n4_gram_circ(bytes);
    let n     = (grams.len() + 15) / 16;
    let mut words = vec![0u64; n];
    for (idx, &g) in grams.iter().enumerate() {
        words[idx / 16] |= (g as u64) << (4 * (idx % 16));
    }
    words
}

// ── CyclicGoldBitTree ────────────────────────────────────────────────────────

struct CyclicGoldBitTree {
    nodes: Box<[u64; N_NODES]>,
}

impl CyclicGoldBitTree {
    fn build(bytes: &[u8], gold_bits: &[u8], gold_phase: usize) -> Self {
        // 葉ワード (256 個; 短いファイルは 0 パディング)
        let mut raw = build_leaf_words(bytes);
        raw.resize(N_LEAVES, 0);

        // MBS-Gg-LBS フレーミング
        let framed: Vec<u64> = raw.iter().enumerate()
            .map(|(i, &w)| frame_mbs_gg_lbs(w, i, gold_bits, gold_phase))
            .collect();

        // XOR バタフライ集約 (binary heap 1-indexed)
        let mut nodes = Box::new([0u64; N_NODES]);
        for (i, &f) in framed.iter().enumerate() {
            nodes[N_LEAVES + i] = f;
        }
        for id in (1..N_LEAVES).rev() {
            nodes[id] = nodes[2 * id] ^ nodes[2 * id + 1];
        }

        CyclicGoldBitTree { nodes }
    }

    #[inline] fn root(&self) -> u64 { self.nodes[1] }

    /// 深度 d の全ノードの popcount 平均 (整数: 総和 / 2^d)
    fn depth_mean_pc(&self, d: usize) -> u64 {
        let lo    = 1usize << d;
        let hi    = (1usize << (d + 1)).min(N_NODES);
        let count = (hi - lo) as u64;
        let sum: u64 = self.nodes[lo..hi].iter().map(|&w| w.count_ones() as u64).sum();
        sum / count.max(1)
    }

    /// 深度 d の全ノードの Gini 平均 (整数: 総和 / 2^d)
    fn depth_mean_gini(&self, d: usize) -> u64 {
        let lo    = 1usize << d;
        let hi    = (1usize << (d + 1)).min(N_NODES);
        let count = (hi - lo) as u64;
        let sum: u64 = self.nodes[lo..hi].iter().map(|&w| {
            let p = w.count_ones() as u64;
            2 * p * (64 - p)
        }).sum();
        sum / count.max(1)
    }

    /// 深度 d の全ノードの tropical_max 平均 (= 63 - leading_zeros, 最上位セットビット位置)
    fn depth_mean_trop_max(&self, d: usize) -> u64 {
        let lo    = 1usize << d;
        let hi    = (1usize << (d + 1)).min(N_NODES);
        let count = (hi - lo) as u64;
        let sum: u64 = self.nodes[lo..hi].iter().map(|&w| {
            63u64.saturating_sub(w.leading_zeros() as u64)
        }).sum();
        sum / count.max(1)
    }

    /// 深度 d の全ノードの tropical_min 平均 (= trailing_zeros, 最下位セットビット位置)
    fn depth_mean_trop_min(&self, d: usize) -> u64 {
        let lo    = 1usize << d;
        let hi    = (1usize << (d + 1)).min(N_NODES);
        let count = (hi - lo) as u64;
        let sum: u64 = self.nodes[lo..hi].iter().map(|&w| {
            w.trailing_zeros().min(63) as u64
        }).sum();
        sum / count.max(1)
    }

    /// 深度 d の全ノードの上位 16-bit popcount 平均 (sort_stat)
    fn depth_mean_sort_stat(&self, d: usize) -> u64 {
        let lo    = 1usize << d;
        let hi    = (1usize << (d + 1)).min(N_NODES);
        let count = (hi - lo) as u64;
        let sum: u64 = self.nodes[lo..hi].iter().map(|&w| {
            (w >> 48).count_ones() as u64
        }).sum();
        sum / count.max(1)
    }

    /// 深度 d の全ノード XNOR 多様性 (popcount(!(XOR(all_nodes)))): ノード同士の類似度指標
    fn depth_xnor_diversity(&self, d: usize) -> u64 {
        let lo  = 1usize << d;
        let hi  = (1usize << (d + 1)).min(N_NODES);
        let xor_all = self.nodes[lo..hi].iter().fold(0u64, |acc, &w| acc ^ w);
        (!xor_all).count_ones() as u64
    }
}

// ── 深度プロファイル ─────────────────────────────────────────────────────────

/// 1ファイル × 1 GOLD seed の深度別分割基準プロファイル
#[derive(Clone)]
#[allow(dead_code)]
struct DepthProfile {
    /// [d] = 深度 d での各基準値  (DEPTH+1 entries)
    mean_pc:       [u64; 9],
    mean_gini:     [u64; 9],
    mean_trop_max: [u64; 9],
    mean_trop_min: [u64; 9],
    mean_sort:     [u64; 9],
    xnor_div:      [u64; 9],
    /// gradient[d] = mean_pc[d] - mean_pc[d-1]  (len=DEPTH, index 0 = d:0→1)
    gradient:      [i64; 8],
    /// syndrome = root.count_ones()
    syndrome:      u32,
    root:          u64,
    label:         u8,  // 0=pass, 1=fail
}

impl DepthProfile {
    fn compute(tree: &CyclicGoldBitTree, label: u8) -> Self {
        let mut mean_pc       = [0u64; 9];
        let mut mean_gini     = [0u64; 9];
        let mut mean_trop_max = [0u64; 9];
        let mut mean_trop_min = [0u64; 9];
        let mut mean_sort     = [0u64; 9];
        let mut xnor_div      = [0u64; 9];

        for d in 0..=DEPTH {
            mean_pc[d]       = tree.depth_mean_pc(d);
            mean_gini[d]     = tree.depth_mean_gini(d);
            mean_trop_max[d] = tree.depth_mean_trop_max(d);
            mean_trop_min[d] = tree.depth_mean_trop_min(d);
            mean_sort[d]     = tree.depth_mean_sort_stat(d);
            xnor_div[d]      = tree.depth_xnor_diversity(d);
        }

        let mut gradient = [0i64; 8];
        for d in 0..DEPTH {
            gradient[d] = mean_pc[d + 1] as i64 - mean_pc[d] as i64;
        }

        let root     = tree.root();
        let syndrome = root.count_ones();

        DepthProfile {
            mean_pc, mean_gini, mean_trop_max, mean_trop_min,
            mean_sort, xnor_div, gradient, syndrome, root, label,
        }
    }

    /// 6 基準 × 深度 の2D配列 [criteria][depth] 形式で返す
    fn criteria_matrix(&self) -> [[u64; 9]; N_CRITERIA] {
        [
            self.mean_gini,
            self.mean_trop_max,
            self.mean_trop_min,
            self.mean_sort,
            self.xnor_div,
            self.mean_pc,
        ]
    }
}

// ── グリーディ決定木 (単一 GOLD seed) ────────────────────────────────────────

/// 最良分割深度を選ぶグリーディ決定木 (整数 Gini 平均の差最大化)。
/// 戻り値: (最良深度, pass_mean_gini_at_best, fail_mean_gini_at_best, 閾値)
fn greedy_best_depth(pass_profiles: &[DepthProfile], fail_profiles: &[DepthProfile]) -> (usize, u64, u64, u64) {
    let mut best_depth = 0usize;
    let mut best_diff  = 0u64;
    let mut best_pass  = 0u64;
    let mut best_fail  = 0u64;
    let mut best_thresh = 0u64;

    for d in 0..=DEPTH {
        let pass_mean: u64 = pass_profiles.iter().map(|p| p.mean_gini[d]).sum::<u64>()
            / pass_profiles.len().max(1) as u64;
        let fail_mean: u64 = fail_profiles.iter().map(|p| p.mean_gini[d]).sum::<u64>()
            / fail_profiles.len().max(1) as u64;
        let diff = if pass_mean > fail_mean { pass_mean - fail_mean } else { fail_mean - pass_mean };
        if diff > best_diff {
            best_diff   = diff;
            best_depth  = d;
            best_pass   = pass_mean;
            best_fail   = fail_mean;
            best_thresh = (pass_mean + fail_mean) / 2;
        }
    }
    (best_depth, best_pass, best_fail, best_thresh)
}

/// 閾値で分類する (Gini 値が閾値以上 → ラベルが「多様」= pass_or_fail 判定)
/// pass_mean > fail_mean のとき、Gini > thresh → pass 予測
fn classify_by_gini(profile: &DepthProfile, depth: usize, thresh: u64, pass_gini_is_larger: bool) -> u8 {
    let g = profile.mean_gini[depth];
    if pass_gini_is_larger {
        if g >= thresh { 0 } else { 1 }
    } else {
        if g <= thresh { 0 } else { 1 }
    }
}

// ── 精度計算 ─────────────────────────────────────────────────────────────────

fn accuracy(predictions: &[u8], labels: &[u8]) -> u32 {
    let correct = predictions.iter().zip(labels.iter()).filter(|(&p, &l)| p == l).count();
    (correct * 100 / predictions.len().max(1)) as u32
}

// ── ファイル読み込み ─────────────────────────────────────────────────────────

fn load_files(dir: &str, max_n: usize) -> Vec<(String, Vec<u8>)> {
    let mut entries: Vec<_> = fs::read_dir(dir)
        .expect("dir read")
        .flatten()
        .filter(|e| e.path().extension().map(|x| x == "rs").unwrap_or(false))
        .collect();
    entries.sort_by_key(|e| e.file_name());
    entries.into_iter()
        .take(max_n)
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            fs::read(e.path()).ok().map(|b| (name, b))
        })
        .collect()
}

// ── 集約ヘルパー ────────────────────────────────────────────────────────────

/// profiles から criteria_matrix を深度×基準で平均化した [DEPTH+1][N_CRITERIA] グリッド
fn mean_grid(profiles: &[DepthProfile]) -> [[u64; N_CRITERIA]; 9] {
    let n = profiles.len().max(1) as u64;
    let mut grid = [[0u64; N_CRITERIA]; 9];
    for d in 0..=DEPTH {
        for (c, col) in grid[d].iter_mut().enumerate() {
            let sum: u64 = profiles.iter().map(|p| p.criteria_matrix()[c][d]).sum();
            *col = sum / n;
        }
    }
    grid
}

// ── Plotters ヒートマップ ─────────────────────────────────────────────────────

fn plot_heatmap(
    path: &str,
    pass_grid: &[[u64; N_CRITERIA]; 9],
    fail_grid: &[[u64; N_CRITERIA]; 9],
) -> Result<(), Box<dyn std::error::Error>> {
    let root = BitMapBackend::new(path, (900, 500)).into_drawing_area();
    root.fill(&WHITE)?;

    let title = "E91-CGBT: 深度×分割基準ヒートマップ (左=pass, 右=fail)";
    root.draw_text(
        title,
        &TextStyle::from((FAM_SANS, 16).into_font()).color(&BLACK),
        (10, 10),
    )?;

    let (left_area, right_area) = root.split_horizontally(450);
    let criteria_labels = ["Gini", "TropMax", "TropMin", "Sort16", "XnorDiv", "AvgPC"];

    for (area, grid, label) in [
        (&left_area, pass_grid, "PASS"),
        (&right_area, fail_grid, "FAIL"),
    ] {
        // 全グリッドの最大値を基準に正規化
        let max_val: u64 = grid.iter().flat_map(|row| row.iter()).cloned().max().unwrap_or(1).max(1);

        let cell_w = 60usize;
        let cell_h = 42usize;
        let x_off  = 60usize;
        let y_off  = 50usize;

        area.draw_text(
            label,
            &TextStyle::from((FAM_SANS, 14).into_font()).color(&BLACK),
            (170, 30),
        )?;

        for (c, cname) in criteria_labels.iter().enumerate() {
            area.draw_text(
                cname,
                &TextStyle::from((FAM_SANS, 9).into_font()).color(&BLACK),
                ((x_off + c * cell_w + 4) as i32, (y_off - 15) as i32),
            )?;
        }

        for d in 0..=DEPTH {
            area.draw_text(
                &format!("d{}", d),
                &TextStyle::from((FAM_SANS, 9).into_font()).color(&BLACK),
                (2, (y_off + d * cell_h + cell_h / 2) as i32),
            )?;

            for c in 0..N_CRITERIA {
                let val  = grid[d][c];
                let norm = (val * 255 / max_val) as u8;
                // 青 (低) → 赤 (高) グラデーション
                let r = norm;
                let g = 0u8;
                let b = 255u8.saturating_sub(norm);
                let color = RGBColor(r, g, b);

                let x0 = (x_off + c * cell_w) as i32;
                let y0 = (y_off + d * cell_h) as i32;
                area.draw(&Rectangle::new(
                    [(x0, y0), (x0 + cell_w as i32 - 1, y0 + cell_h as i32 - 1)],
                    color.filled(),
                ))?;
                area.draw_text(
                    &format!("{}", val),
                    &TextStyle::from((FAM_SANS, 8).into_font()).color(&WHITE),
                    (x0 + 2, y0 + cell_h as i32 / 2 - 4),
                )?;
            }
        }
    }

    root.present()?;
    Ok(())
}

// ── 根サンプル棒グラフ (syndrome 分布) ────────────────────────────────────────

fn plot_root_sample(
    path: &str,
    pass_syndromes: &[u32],
    fail_syndromes: &[u32],
) -> Result<(), Box<dyn std::error::Error>> {
    let root = BitMapBackend::new(path, (720, 360)).into_drawing_area();
    root.fill(&WHITE)?;

    root.draw_text(
        "E91-CGBT: 根サンプル syndrome (root.count_ones()) 分布",
        &TextStyle::from((FAM_SANS, 14).into_font()).color(&BLACK),
        (10, 8),
    )?;

    let mut bins_pass = [0u32; 65];
    let mut bins_fail = [0u32; 65];
    for &s in pass_syndromes { bins_pass[s.min(64) as usize] += 1; }
    for &s in fail_syndromes { bins_fail[s.min(64) as usize] += 1; }
    let max_h = bins_pass.iter().chain(bins_fail.iter()).cloned().max().unwrap_or(1).max(1);

    let bar_w    = 5usize;
    let chart_h  = 280usize;
    let x_off    = 50usize;
    let y_base   = 310usize;

    for i in 0..65usize {
        let hp = (bins_pass[i] as usize * chart_h / max_h as usize).min(chart_h);
        let hf = (bins_fail[i] as usize * chart_h / max_h as usize).min(chart_h);
        let xp = x_off + i * bar_w * 2;
        let xf = xp + bar_w;

        if hp > 0 {
            root.draw(&Rectangle::new(
                [(xp as i32, (y_base - hp) as i32), ((xp + bar_w) as i32, y_base as i32)],
                BLUE.filled(),
            ))?;
        }
        if hf > 0 {
            root.draw(&Rectangle::new(
                [(xf as i32, (y_base - hf) as i32), ((xf + bar_w) as i32, y_base as i32)],
                RED.filled(),
            ))?;
        }
    }

    root.draw_text("0", &TextStyle::from((FAM_SANS, 9).into_font()).color(&BLACK), (x_off as i32, y_base as i32 + 5))?;
    root.draw_text("32", &TextStyle::from((FAM_SANS, 9).into_font()).color(&BLACK), ((x_off + 32 * bar_w * 2) as i32, y_base as i32 + 5))?;
    root.draw_text("64", &TextStyle::from((FAM_SANS, 9).into_font()).color(&BLACK), ((x_off + 64 * bar_w * 2) as i32, y_base as i32 + 5))?;
    root.draw_text("syndrome (popcount of 64-bit root XOR)", &TextStyle::from((FAM_SANS, 10).into_font()).color(&BLACK), (120, y_base as i32 + 22))?;
    root.draw_text("[BLUE=pass, RED=fail]", &TextStyle::from((FAM_SANS, 10).into_font()).color(&BLACK), (290, 28))?;

    root.present()?;
    Ok(())
}

// ── ランダムフォレスト精度棒グラフ ───────────────────────────────────────────

fn plot_rf_accuracy(
    path: &str,
    seed_accs: &[u32; N_SEEDS],
    majority_acc: u32,
) -> Result<(), Box<dyn std::error::Error>> {
    let root = BitMapBackend::new(path, (600, 320)).into_drawing_area();
    root.fill(&WHITE)?;

    root.draw_text(
        "E91-CGBT: ランダムフォレスト精度 (7-seed + 多数決)",
        &TextStyle::from((FAM_SANS, 14).into_font()).color(&BLACK),
        (10, 8),
    )?;

    let chart_h = 200usize;
    let bar_w   = 52usize;
    let x_off   = 30usize;
    let y_base  = 270usize;

    for (i, &acc) in seed_accs.iter().enumerate() {
        let h = (acc as usize * chart_h) / 100;
        let x = x_off + i * (bar_w + 8);
        root.draw(&Rectangle::new(
            [(x as i32, (y_base - h) as i32), ((x + bar_w) as i32, y_base as i32)],
            BLUE.filled(),
        ))?;
        root.draw_text(
            &format!("{}%", acc),
            &TextStyle::from((FAM_SANS, 10).into_font()).color(&BLACK),
            (x as i32 + 8, (y_base - h - 14) as i32),
        )?;
        root.draw_text(
            &format!("G{}", i),
            &TextStyle::from((FAM_SANS, 9).into_font()).color(&BLACK),
            (x as i32 + 14, y_base as i32 + 5),
        )?;
    }

    // 多数決バー
    let x_mv = x_off + N_SEEDS * (bar_w + 8);
    let h_mv = (majority_acc as usize * chart_h) / 100;
    root.draw(&Rectangle::new(
        [(x_mv as i32, (y_base - h_mv) as i32), ((x_mv + bar_w) as i32, y_base as i32)],
        RED.filled(),
    ))?;
    root.draw_text(
        &format!("{}%", majority_acc),
        &TextStyle::from((FAM_SANS, 10).into_font()).color(&BLACK),
        (x_mv as i32 + 6, (y_base - h_mv - 14) as i32),
    )?;
    root.draw_text(
        "MV",
        &TextStyle::from((FAM_SANS, 9).into_font()).color(&BLACK),
        (x_mv as i32 + 14, y_base as i32 + 5),
    )?;

    root.draw_text(
        "G0-G6: 各 GOLD seed, MV: 多数決",
        &TextStyle::from((FAM_SANS, 10).into_font()).color(&BLACK),
        (30, y_base as i32 + 24),
    )?;

    root.present()?;
    Ok(())
}

// ── メイン ───────────────────────────────────────────────────────────────────

fn main() -> Result<(), Box<dyn std::error::Error>> {
    fs::create_dir_all(OUT_DIR)?;
    setup_fonts();

    println!("E91-CGBT: CyclicGoldBitTree");
    println!("  DEPTH={}  N_LEAVES={}  N_FILES={}×2  N_SEEDS={}", DEPTH, N_LEAVES, N_FILES, N_SEEDS);
    println!("{}", "=".repeat(72));

    // Step 1: GOLD 系列 ({-1,+1} → {0,1} bit)
    println!("[Step 1] GOLD 系列生成 (L=1023)...");
    let gold_i32  = gold_seq();
    let gold_bits: Vec<u8> = gold_i32.iter().map(|&g| if g > 0 { 1 } else { 0 }).collect();
    let gold_len  = gold_bits.len();
    assert_eq!(gold_len, 1023);
    println!("  gold_len={}", gold_len);

    // Step 2: データセット読み込み
    println!("[Step 2] データセット読み込み ({} pass, {} fail)...", N_FILES, N_FILES);
    let pass_files = load_files(PASS_DIR, N_FILES);
    let fail_files = load_files(FAIL_DIR, N_FILES);
    println!("  loaded: {} pass, {} fail", pass_files.len(), fail_files.len());
    let n_pass = pass_files.len();
    let n_fail = fail_files.len();
    let n_total = n_pass + n_fail;

    // Step 3: 7 seed × (pass+fail) のプロファイル生成
    println!("[Step 3] プロファイル生成 ({} seeds × {} files)...", N_SEEDS, n_total);

    // [seed][file_idx] = DepthProfile
    let mut all_pass_profs: Vec<Vec<DepthProfile>> = vec![vec![]; N_SEEDS];
    let mut all_fail_profs: Vec<Vec<DepthProfile>> = vec![vec![]; N_SEEDS];

    for seed in 0..N_SEEDS {
        let gold_phase = seed * GOLD_PHASE_STEP;
        for (_, bytes) in &pass_files {
            let tree = CyclicGoldBitTree::build(bytes, &gold_bits, gold_phase);
            all_pass_profs[seed].push(DepthProfile::compute(&tree, 0));
        }
        for (_, bytes) in &fail_files {
            let tree = CyclicGoldBitTree::build(bytes, &gold_bits, gold_phase);
            all_fail_profs[seed].push(DepthProfile::compute(&tree, 1));
        }
    }
    println!("  完了");

    // Step 4: 分割基準評価 + グリーディ決定木 (seed 0 で評価)
    println!("[Step 4] グリーディ決定木 (seed 0)...");
    let (best_depth, pass_gini, fail_gini, thresh) =
        greedy_best_depth(&all_pass_profs[0], &all_fail_profs[0]);
    let pass_gini_larger = pass_gini >= fail_gini;
    println!("  最良分割深度: d={}", best_depth);
    println!("  pass mean_Gini={} fail mean_Gini={}", pass_gini, fail_gini);
    println!("  閾値(算術平均)={} pass_gini_larger={}", thresh, pass_gini_larger);

    // Step 5: ランダムフォレスト (7 seed)
    println!("[Step 5] ランダムフォレスト (7 seed)...");
    let labels: Vec<u8> = (0..n_pass).map(|_| 0u8)
        .chain((0..n_fail).map(|_| 1u8)).collect();

    let mut seed_accs = [0u32; N_SEEDS];
    // [file_idx][seed] = predicted label
    let mut vote_matrix: Vec<[u8; N_SEEDS]> = vec![[0u8; N_SEEDS]; n_total];

    for seed in 0..N_SEEDS {
        let (sd, sg_p, sg_f, st) =
            greedy_best_depth(&all_pass_profs[seed], &all_fail_profs[seed]);
        let pgl = sg_p >= sg_f;

        let preds_pass: Vec<u8> = all_pass_profs[seed].iter()
            .map(|p| classify_by_gini(p, sd, st, pgl)).collect();
        let preds_fail: Vec<u8> = all_fail_profs[seed].iter()
            .map(|p| classify_by_gini(p, sd, st, pgl)).collect();
        let preds: Vec<u8> = preds_pass.iter().chain(preds_fail.iter()).cloned().collect();

        seed_accs[seed] = accuracy(&preds, &labels);
        for (fi, &pred) in preds.iter().enumerate() {
            vote_matrix[fi][seed] = pred;
        }
        println!("  seed {} (phase={}): best_depth={} acc={}%", seed, seed * GOLD_PHASE_STEP, sd, seed_accs[seed]);
    }

    // 多数決
    let mv_preds: Vec<u8> = vote_matrix.iter().map(|votes| {
        let ones = votes.iter().filter(|&&v| v == 1).count();
        if ones * 2 >= N_SEEDS { 1 } else { 0 }
    }).collect();
    let majority_acc = accuracy(&mv_preds, &labels);
    println!("  多数決 acc={}%", majority_acc);

    // Step 6: シンドローム統計 (seed 0)
    println!("[Step 6] syndrome 統計...");
    let pass_syndromes: Vec<u32> = all_pass_profs[0].iter().map(|p| p.syndrome).collect();
    let fail_syndromes: Vec<u32> = all_fail_profs[0].iter().map(|p| p.syndrome).collect();
    let pass_syn_mean: u32 = pass_syndromes.iter().sum::<u32>() / n_pass.max(1) as u32;
    let fail_syn_mean: u32 = fail_syndromes.iter().sum::<u32>() / n_fail.max(1) as u32;
    println!("  pass syndrome 平均: {}", pass_syn_mean);
    println!("  fail syndrome 平均: {}", fail_syn_mean);

    // Step 7: Plotters 出力
    println!("[Step 7] Plotters 出力...");

    // ヒートマップ (seed 0 の平均グリッド)
    let pass_grid = mean_grid(&all_pass_profs[0]);
    let fail_grid = mean_grid(&all_fail_profs[0]);
    let heatmap_path = format!("{}/heatmap.png", OUT_DIR);
    plot_heatmap(&heatmap_path, &pass_grid, &fail_grid)?;
    println!("  → {}", heatmap_path);

    // 根サンプル syndrome 棒グラフ
    let root_sample_path = format!("{}/root_sample.png", OUT_DIR);
    plot_root_sample(&root_sample_path, &pass_syndromes, &fail_syndromes)?;
    println!("  → {}", root_sample_path);

    // ランダムフォレスト精度棒グラフ
    let rf_acc_path = format!("{}/rf_accuracy.png", OUT_DIR);
    plot_rf_accuracy(&rf_acc_path, &seed_accs, majority_acc)?;
    println!("  → {}", rf_acc_path);

    // Step 8: result.md
    println!("[Step 8] result.md 出力...");
    let result_md = build_result_md(
        best_depth, pass_gini, fail_gini, thresh, pass_gini_larger,
        &seed_accs, majority_acc,
        pass_syn_mean, fail_syn_mean,
        &pass_syndromes, &fail_syndromes,
    );
    let md_path = format!("{}/result.md", OUT_DIR);
    fs::write(&md_path, &result_md)?;
    println!("  → {}", md_path);

    println!("\n{}", "=".repeat(72));
    println!("E91-CGBT 完了");
    println!("  最良深度: d={}", best_depth);
    println!("  多数決精度: {}%", majority_acc);
    println!("  出力先: {}", OUT_DIR);

    Ok(())
}

// ── result.md 生成 ───────────────────────────────────────────────────────────

fn build_result_md(
    best_depth: usize,
    pass_gini: u64,
    fail_gini: u64,
    thresh: u64,
    pass_gini_larger: bool,
    seed_accs: &[u32; N_SEEDS],
    majority_acc: u32,
    pass_syn_mean: u32,
    fail_syn_mean: u32,
    pass_syndromes: &[u32],
    fail_syndromes: &[u32],
) -> String {
    let seed_acc_row: String = seed_accs.iter().enumerate()
        .map(|(i, &a)| format!("| G{} | {} |", i, a))
        .collect::<Vec<_>>().join("\n");

    let pass_syn_list: String = pass_syndromes.iter().map(|s| s.to_string()).collect::<Vec<_>>().join(", ");
    let fail_syn_list: String = fail_syndromes.iter().map(|s| s.to_string()).collect::<Vec<_>>().join(", ");

    format!(r#"# E91-CGBT: CyclicGoldBitTree 実験結果

## 実験概要

| 項目 | 値 |
|------|-----|
| 実験番号 | 91 |
| 手法 | CyclicGoldBitTree (XOR バタフライ集約 + 分割基準 + RF) |
| データ | dataset-rustc-ui pass×{nf} + fail×{nf} |
| 木深度 | {DEPTH} (葉数={N_LEAVES}) |
| GOLD 系列 | L=1023, preferred pair (0x09, d=65) |
| GOLD seeds | {N_SEEDS} (phase step={GOLD_PHASE_STEP}) |
| 制約 | float 禁止, ハイパーパラメータ禁止, 実プロセス起動なし |

## 数学的対応表

| CyclicGoldBitTree 操作 | 代数構造 |
|------------------------|---------|
| XOR バタフライ集約 (葉→根) | WHT (Walsh-Hadamard 変換) 同型 |
| MBS-Gg-LBS フレーム | CDMA 拡散 (GOLD コード搬送波) |
| 根サンプル (root XOR) | GF(2) シンドローム |
| n4 循環シフト | GF(2) 循環畳み込み |
| 葉 ID 体系 (root=1, 左=2n, 右=2n+1) | Kademlia DHT XNOR 距離空間 |
| XNOR 多様性 = popcount(!XOR) | Kademlia ルーティングテーブル充填度 |

## グリーディ決定木 (seed G0)

| 項目 | 値 |
|------|-----|
| 最良分割深度 | d={best_depth} |
| pass mean_Gini@d{best_depth} | {pass_gini} |
| fail mean_Gini@d{best_depth} | {fail_gini} |
| 閾値 (算術平均) | {thresh} |
| pass_Gini > fail_Gini | {pass_gini_larger} |

## ランダムフォレスト精度 (7-seed)

| seed | 精度 (%) |
|------|---------|
{seed_acc_row}
| **多数決** | **{majority_acc}** |

## 根サンプル syndrome 統計 (seed G0)

| ラベル | syndrome 平均 | syndrome 値列 |
|--------|--------------|--------------|
| pass | {pass_syn_mean} | {pass_syn_list} |
| fail | {fail_syn_mean} | {fail_syn_list} |

## 出力ファイル

| ファイル | 内容 |
|---------|------|
| `heatmap.png` | 深度×基準ヒートマップ (pass / fail 並列, 青=低/赤=高) |
| `root_sample.png` | 根サンプル syndrome 分布 (青=pass, 赤=fail) |
| `rf_accuracy.png` | ランダムフォレスト精度棒グラフ |

## GF(2) シンドローム解釈

根サンプル `root = XOR(all framed leaves)` の `count_ones()` は GF(2) 線形符号のシンドローム重みに相当する。
pass/fail 間の syndrome 平均差 = `{diff}` bit:
- 差が大きい ⇒ pass/fail はコード空間で異なるコセットに属する (構造的分離可能)
- 差が小さい ⇒ 符号空間での分離困難 (構文エラーが局所的で大域構造に影響しない)
"#,
        nf = N_FILES,
        diff = if pass_syn_mean > fail_syn_mean { pass_syn_mean - fail_syn_mean } else { fail_syn_mean - pass_syn_mean },
    )
}
