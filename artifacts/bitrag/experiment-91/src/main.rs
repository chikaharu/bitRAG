/// E91-CGBT: CyclicGoldBitTree
///
/// 実験目的:
///   n4_gram_circ → MBS-Gg-LBS フレーム → XOR バタフライ集約 →
///   深度別分割基準 (Gini/EntropyApprox/TropMax/TropMin/Gradient/Laplacian/Sort) →
///   グリーディ決定木 (深度×基準の最良ペア選択) + 7-seed ランダムフォレスト →
///   Plotters ヒートマップ / syndrome 棒グラフ出力
///
/// 制約:
///   - float 禁止 (整数/bit 演算のみ)
///   - ハイパーパラメータ禁止 (決定論的)
///   - 実プロセス起動なし
///   - LLM = Rust 内の決定論的 bit→分類器 (外部 API なし)
///
/// 数学的対応:
///   - XOR バタフライ集約 (葉→根) ≅ WHT (Walsh-Hadamard 変換)
///   - MBS-Gg-LBS フレーム         ≅ CDMA 拡散 (GOLD コード搬送波)
///   - 根サンプル (root XOR)       ≅ GF(2) シンドローム
///   - n4 循環シフト (左右)        ≅ GF(2) 循環畳み込み
///   - 葉 ID 体系 (root=1, 2n/2n+1)≅ Kademlia DHT XNOR 距離空間

use bitrag_core::gold_cycle::gold_seq;
use bitrag_core::object_capsule::n4_gram_circ;
use plotters::prelude::*;
use plotters::style::{register_font, FontStyle};
use std::fs;

// ── 定数 ────────────────────────────────────────────────────────────────────

const DEPTH: usize       = 8;               // 2^8 = 256 葉
const N_LEAVES: usize    = 1 << DEPTH;      // 256
const N_NODES: usize     = N_LEAVES * 2;    // 512 (0 番は未使用, 1..=511)
const N_FILES: usize     = 20;             // pass + fail それぞれ 20 件
const N_SEEDS: usize     = 7;             // ランダムフォレスト木の数
const N_CRITERIA: usize  = 7;             // 分割基準数 (Gini/Entropy/TropMax/TropMin/Grad/Lap/Sort)
/// DEPTH + 1 / DEPTH - 1 (DEPTH を変更すれば自動追従)
const DEPTH_P1: usize    = DEPTH + 1;     // 深度プロファイル配列長  (= 9)
const DEPTH_M1: usize    = DEPTH - 1;     // Laplacian 内側点数      (= 7)
/// m系列自己相関 PSR×10 の合否閾値 (品質ゲート)。
/// degree-10 m-seq の理論値 = 10230 (peak=1023, sidelobe=1)。
/// threshold=5000 は LFSR 生成バグを確実に検出する。正常系では PSR×10 ≈ 10230。
/// GOLD コード (m1⊕m2) の自己相関は PSR が低くなるため、m-seq に対してのみ適用する。
const GOLD_PSR_MIN_X10: i64 = 5000;
/// 7種 GOLD seed の decimation 値。各値は gcd(d, 1023)=1 を満たし (1023=3×11×31)、
/// d≠1 (全1系列を避ける) かつ互いに異なる → 7つの構造的に異なる GOLD 系列を生成。
/// 検証: 全値が 3, 11, 31 で割り切れないことを定数として静的に確認済み。
const GOLD_DECIMATIONS: [usize; N_SEEDS] = [2, 4, 5, 7, 8, 13, 14];
const GOLD_L: usize      = 1023;           // GOLD 系列長 (2^10 - 1)

const PASS_DIR: &str    = "artifacts/bitrag/dataset-rustc-ui/pass";
const FAIL_DIR: &str    = "artifacts/bitrag/dataset-rustc-ui/fail";
const OUT_DIR:  &str    = "artifacts/bitrag/experiment-91/results";
const FONT_DIR: &str    = "artifacts/bitrag/assets/fonts";
const FAM_SANS: &str    = "Liberation Sans";

/// 分割基準ラベル
const CRIT_LABELS: [&str; N_CRITERIA] = [
    "Gini", "EntrEst", "TropMax", "TropMin", "Gradient", "Laplacian", "Sort16",
];

// ── フォント登録 ────────────────────────────────────────────────────────────

fn setup_fonts() {
    let load_and_reg = |name: &str, style: FontStyle, fname: &str| {
        let path = format!("{}/{}", FONT_DIR, fname);
        if let Ok(bytes) = fs::read(&path) {
            let _ = register_font(name, style, Box::leak(bytes.into_boxed_slice()));
        }
    };
    load_and_reg(FAM_SANS, FontStyle::Normal, "LiberationSans-Regular.ttf");
    load_and_reg(FAM_SANS, FontStyle::Bold,   "LiberationSans-Bold.ttf");
}

// ── LFSR / GOLD 生成 (汎用 n 次) ─────────────────────────────────────────────

/// 任意次数 n (2..=63) の Fibonacci LFSR で最初 `max_len` 要素の m 系列を生成する。
///
/// 出力ビット = (state >> (n-1)) & 1 (MSB)。
/// フィードバック = (state & tap_poly).count_ones() & 1 → LSB に挿入。
///
/// max_len <= 2^n - 1 であれば完全な m 系列を返す。
/// max_len >  2^n - 1 のときは 2^n - 1 個だけ生成する (周期外シリコーン防止)。
pub fn m_seq_n(n: u32, tap_poly: u64, max_len: usize) -> Vec<i32> {
    assert!(n >= 2 && n <= 63, "LFSR degree must be 2..=63");
    let full_len = ((1u64 << n) - 1) as usize;
    let len      = max_len.min(full_len);
    let mask     = (1u64 << n) - 1;
    let mut state: u64 = 1;
    let mut seq = Vec::with_capacity(len);
    for _ in 0..len {
        let bit = (state >> (n - 1)) & 1;
        seq.push(if bit == 1 { 1i32 } else { -1i32 });
        let fb = (state & tap_poly).count_ones() as u64 & 1;
        state = ((state << 1) | fb) & mask;
    }
    seq
}

/// GOLD 系列: m1 と decimation d の m2 の要素積 ({-1,+1}, 長さ = l)。
/// 事前条件: gcd(d, l) = 1 (最大長系列の保存)。
pub fn gold_seq_n(m1: &[i32], d: usize) -> Vec<i32> {
    let l = m1.len();
    (0..l).map(|i| m1[i] * m1[(d * i) % l]).collect()
}

/// 循環自己相関 corr[k] = Σ g[i]·g[(i+k) mod L] (i64 返し、float 禁止)
pub fn autocorr_i64(g: &[i32]) -> Vec<i64> {
    let l = g.len();
    (0..l).map(|k| {
        g.iter().enumerate()
            .map(|(i, &gi)| gi as i64 * g[(i + k) % l] as i64)
            .sum::<i64>()
    }).collect()
}

/// 自己相関の PSR (Peak-to-Sidelobe Ratio×10) を整数で返す。
/// PSR = peak / max_sidelobe_abs * 10 (float 近似を避けるため×10)。
pub fn autocorr_psr_x10(g: &[i32]) -> (i64, i64, i64) {
    let ac   = autocorr_i64(g);
    let peak = ac[0];
    let sl_max = ac[1..].iter().map(|&v| v.abs()).max().unwrap_or(1).max(1);
    let psr_x10 = peak * 10 / sl_max;
    (peak, sl_max, psr_x10)
}

// ── n4 循環シフト (各 4-bit nibble を独立に 1-bit 循環シフト) ────────────────

/// 64-bit ワードの各 nibble を 1-bit 右循環シフト。bit0 → bit3。
#[allow(dead_code)]
#[inline]
fn n4_rot_right(w: u64) -> u64 {
    let mut r = 0u64;
    for i in 0..16usize {
        let nib = (w >> (4 * i)) & 0xF;
        let s   = ((nib >> 1) | ((nib & 1) << 3)) & 0xF;
        r |= s << (4 * i);
    }
    r
}

/// 64-bit ワードの各 nibble を 1-bit 左循環シフト。bit3 → bit0。
#[allow(dead_code)]
#[inline]
fn n4_rot_left(w: u64) -> u64 {
    let mut r = 0u64;
    for i in 0..16usize {
        let nib = (w >> (4 * i)) & 0xF;
        let s   = ((nib << 1) | (nib >> 3)) & 0xF;
        r |= s << (4 * i);
    }
    r
}

// ── MBS-Gg-LBS フレーマー ────────────────────────────────────────────────────

/// 64-bit 生ワードを MBS(16b)|Gg(32b)|LBS(16b) フレームに組み立てる。
///
/// 構造:
///   - MBS: bits 63-48  (nibble 12-15 のデータ、n4 左循環シフト適用)
///   - Gg:  bits 47-16  (GOLD 系列の 32 bit セグメント、n4 右循環シフト適用)
///   - LBS: bits 15- 0  (nibble 0-3 のデータ、そのまま)
///
/// n4 右シフトが Gg に、n4 左シフトが MBS に適用されることで、
/// 異なる方向の循環畳み込みが信号を搬送する。
#[inline]
fn frame_mbs_gg_lbs(raw: u64, leaf_idx: usize, gold_bits: &[u8], gold_phase: usize) -> u64 {
    let l   = gold_bits.len();
    let mbs_raw = (raw >> 48) & 0x0000_FFFF;
    let lbs     =  raw        & 0x0000_FFFF;

    // MBS セグメントに n4 左循環シフト適用 (2 nibble × 8 bits)
    let mbs = {
        let mut r = 0u64;
        for i in 0..4usize {
            let nib = (mbs_raw >> (4 * i)) & 0xF;
            let s   = ((nib << 1) | (nib >> 3)) & 0xF;
            r |= s << (4 * i);
        }
        r & 0xFFFF
    };

    // 32-bit GOLD セグメント (8 nibble) + n4 右循環シフト
    let gg_raw: u64 = (0..32usize).fold(0u64, |acc, b| {
        let pos = (gold_phase + leaf_idx * 4 + b) % l;
        acc | ((gold_bits[pos] as u64) << b)
    });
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
    /// バイト列から木を構築する。
    ///
    /// リーフ容量: N_LEAVES=256 ワード × 8 バイト/ワード = 最大 **2048 バイト**。
    /// それより長い入力は先頭 2048 バイトで**打ち切り (truncate)**。
    /// 短い入力は 0 でゼロパディング。この制約は実験スコープ内では明示的なトレードオフ。
    fn build(bytes: &[u8], gold_bits: &[u8], gold_phase: usize) -> Self {
        let mut raw = build_leaf_words(bytes);
        raw.resize(N_LEAVES, 0); // truncate >2048 B or zero-pad shorter inputs

        let framed: Vec<u64> = raw.iter().enumerate()
            .map(|(i, &w)| frame_mbs_gg_lbs(w, i, gold_bits, gold_phase))
            .collect();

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

    fn depth_mean_pc(&self, d: usize) -> u64 {
        let lo = 1usize << d;
        let hi = (1usize << (d + 1)).min(N_NODES);
        let sum: u64 = self.nodes[lo..hi].iter().map(|&w| w.count_ones() as u64).sum();
        sum / (hi - lo).max(1) as u64
    }

    fn depth_mean_gini(&self, d: usize) -> u64 {
        let lo = 1usize << d;
        let hi = (1usize << (d + 1)).min(N_NODES);
        let sum: u64 = self.nodes[lo..hi].iter().map(|&w| {
            let p = w.count_ones() as u64;
            2 * p * (64 - p)
        }).sum();
        sum / (hi - lo).max(1) as u64
    }

    /// エントロピー近似 (ビット遷移数): popcount(w ^ w.rotate_right(1))。
    ///
    /// ビット遷移の多さ = ランダム性の高さ ≈ エントロピー高 という近似。
    /// 理論的 Shannon エントロピーではなく、遷移ベースの代替指標。
    /// 最大値 = 64 (01 交互)、最小値 = 0 (全 0 or 全 1)。
    /// float 禁止制約のため Shannon 計算 (log 使用) を用いない。
    fn depth_mean_entropy_approx(&self, d: usize) -> u64 {
        let lo = 1usize << d;
        let hi = (1usize << (d + 1)).min(N_NODES);
        let sum: u64 = self.nodes[lo..hi].iter().map(|&w| {
            (w ^ w.rotate_right(1)).count_ones() as u64
        }).sum();
        sum / (hi - lo).max(1) as u64
    }

    fn depth_mean_trop_max(&self, d: usize) -> u64 {
        let lo = 1usize << d;
        let hi = (1usize << (d + 1)).min(N_NODES);
        let sum: u64 = self.nodes[lo..hi].iter().map(|&w| {
            63u64.saturating_sub(w.leading_zeros() as u64)
        }).sum();
        sum / (hi - lo).max(1) as u64
    }

    fn depth_mean_trop_min(&self, d: usize) -> u64 {
        let lo = 1usize << d;
        let hi = (1usize << (d + 1)).min(N_NODES);
        let sum: u64 = self.nodes[lo..hi].iter().map(|&w| {
            w.trailing_zeros().min(63) as u64
        }).sum();
        sum / (hi - lo).max(1) as u64
    }

    /// Sort 統計 (上位 16bit 密度): popcount(w >> 48)。
    ///
    /// MBS (最上位ビットセグメント) の 1-bit 密度。MBS は n4 左循環シフトで処理された
    /// 高次 nibble 群に対応するため、高い密度 = より多くの高位 nibble が 1 = 高い順位集中度
    /// という近似解釈。厳密な top-k ビット位置の明示的な抽出 (ソート統計) ではなく、
    /// float 禁止・整数演算のみという制約下での代替実装。
    fn depth_mean_sort_stat(&self, d: usize) -> u64 {
        let lo = 1usize << d;
        let hi = (1usize << (d + 1)).min(N_NODES);
        let sum: u64 = self.nodes[lo..hi].iter().map(|&w| {
            (w >> 48).count_ones() as u64
        }).sum();
        sum / (hi - lo).max(1) as u64
    }
}

// ── 深度プロファイル ─────────────────────────────────────────────────────────

#[derive(Clone)]
#[allow(dead_code)]
struct DepthProfile {
    // 基準値 [criterion][depth]  (N_CRITERIA × DEPTH_P1)
    crit: [[u64; DEPTH_P1]; N_CRITERIA],
    /// gradient[d] = mean_pc[d] - mean_pc[d-1]  (d=1..=DEPTH, index d-1)
    grad_profile: [i64; DEPTH],
    /// laplacian[d] = mean_pc[d-1] - 2*mean_pc[d] + mean_pc[d+1]
    lap_profile: [i64; DEPTH_M1],
    syndrome: u32,
    root: u64,
}

impl DepthProfile {
    fn compute(tree: &CyclicGoldBitTree) -> Self {
        // 基礎値収集 (Gini/Entropy/TropMax/TropMin/Sort16/AvgPC per depth)
        let mut gini_arr    = [0u64; DEPTH_P1];
        let mut entropy_arr = [0u64; DEPTH_P1];
        let mut trop_max    = [0u64; DEPTH_P1];
        let mut trop_min    = [0u64; DEPTH_P1];
        let mut sort16      = [0u64; DEPTH_P1];
        let mut avg_pc      = [0u64; DEPTH_P1];

        for d in 0..=DEPTH {
            gini_arr[d]    = tree.depth_mean_gini(d);
            entropy_arr[d] = tree.depth_mean_entropy_approx(d);
            trop_max[d]    = tree.depth_mean_trop_max(d);
            trop_min[d]    = tree.depth_mean_trop_min(d);
            sort16[d]      = tree.depth_mean_sort_stat(d);
            avg_pc[d]      = tree.depth_mean_pc(d);
        }

        // Gradient: avg_pc の一階差分
        let mut grad_profile = [0i64; DEPTH];
        for d in 0..DEPTH {
            grad_profile[d] = avg_pc[d + 1] as i64 - avg_pc[d] as i64;
        }

        // Laplacian: avg_pc の二階差分 (d=1..DEPTH-1)
        let mut lap_profile = [0i64; DEPTH_M1];
        for d in 1..DEPTH {
            lap_profile[d - 1] = avg_pc[d - 1] as i64 - 2 * avg_pc[d] as i64 + avg_pc[d + 1] as i64;
        }

        // Gradient criterion per depth: |grad_profile[d-1]| (d=0 に pad 0)
        let mut grad_arr = [0u64; DEPTH_P1];
        grad_arr[0] = 0;
        for d in 1..=DEPTH {
            grad_arr[d] = grad_profile[d - 1].unsigned_abs();
        }

        // Laplacian criterion per depth: |lap_profile| (boundary を 0 pad)
        let mut lap_arr = [0u64; DEPTH_P1];
        for d in 1..DEPTH {
            lap_arr[d] = lap_profile[d - 1].unsigned_abs();
        }

        // [criterion][depth] 配列の組み立て
        // 順序: Gini, EntropyApprox, TropMax, TropMin, Gradient, Laplacian, Sort16
        let crit = [
            gini_arr,
            entropy_arr,
            trop_max,
            trop_min,
            grad_arr,
            lap_arr,
            sort16,
        ];

        let root     = tree.root();
        let syndrome = root.count_ones();

        DepthProfile { crit, grad_profile, lap_profile, syndrome, root }
    }
}

// ── 集約ヘルパー ────────────────────────────────────────────────────────────

/// profiles から [criterion][depth] の mean grid を返す。
fn mean_grid_cd(profiles: &[DepthProfile]) -> [[u64; DEPTH_P1]; N_CRITERIA] {
    let n = profiles.len().max(1) as u64;
    let mut grid = [[0u64; DEPTH_P1]; N_CRITERIA];
    for c in 0..N_CRITERIA {
        for d in 0..=DEPTH {
            let sum: u64 = profiles.iter().map(|p| p.crit[c][d]).sum();
            grid[c][d] = sum / n;
        }
    }
    grid
}

// ── グリーディ決定木 (深度×基準 最良ペア選択) ────────────────────────────────

/// 各深度 d で最良基準 c を選ぶグリーディ決定木。
///
/// 返り値: `(best_depth, best_crit, pass_mean, fail_mean, thresh, pass_is_larger)`
///
/// アルゴリズム:
///   1. 各 (d, c) ペアで separation = |pass_mean[c][d] - fail_mean[c][d]| を計算。
///   2. 全 (d, c) ペアの中から separation 最大のペアを選ぶ。
///   3. 閾値 = (pass_mean + fail_mean) / 2。
fn greedy_best_split(
    pass_grid: &[[u64; DEPTH_P1]; N_CRITERIA],
    fail_grid: &[[u64; DEPTH_P1]; N_CRITERIA],
) -> (usize, usize, u64, u64, u64, bool) {
    let mut best_sep   = 0u64;
    let mut best_depth = 0usize;
    let mut best_crit  = 0usize;
    let mut best_pm    = 0u64;
    let mut best_fm    = 0u64;

    for c in 0..N_CRITERIA {
        for d in 0..=DEPTH {
            let pm  = pass_grid[c][d];
            let fm  = fail_grid[c][d];
            let sep = if pm > fm { pm - fm } else { fm - pm };
            if sep > best_sep {
                best_sep   = sep;
                best_depth = d;
                best_crit  = c;
                best_pm    = pm;
                best_fm    = fm;
            }
        }
    }

    let thresh         = (best_pm + best_fm) / 2;
    let pass_is_larger = best_pm >= best_fm;
    (best_depth, best_crit, best_pm, best_fm, thresh, pass_is_larger)
}

fn classify(
    profile: &DepthProfile,
    depth: usize,
    crit: usize,
    thresh: u64,
    pass_is_larger: bool,
) -> u8 {
    let v = profile.crit[crit][depth];
    if pass_is_larger {
        if v >= thresh { 0 } else { 1 }
    } else {
        if v <= thresh { 0 } else { 1 }
    }
}

/// 整数化 Gini 利得による最良分割選択 (個別サンプルデータを使用)。
///
/// 各 (depth, criterion) ペアで全 (pass + fail) サンプルの実値をソートし、
/// Gini 利得 × (n_l × n_r × n_total²) を最大化する閾値を探索する (単一最良分割参照実装)。
///
/// 整数化:
///   Gini_gain × n_l × n_r × n_total²
///   = 2*n_pass*n_fail × n_l × n_r
///     - 2*n_l_pass*n_l_fail × n_r × n_total
///     - 2*n_r_pass*n_r_fail × n_l × n_total
///
/// n_total ≤ 40 → 全値は u64 に収まる (max ≈ 2 × 20² × 40² = 1.28M)。
/// 主要 RF では gini_gain_at_depth を深度ごとに呼ぶ classify_gini_multidepth を使用する。
#[allow(dead_code)]
fn gini_gain_best_split(
    pass_profs: &[DepthProfile],
    fail_profs: &[DepthProfile],
) -> (usize, usize, u64, bool) {
    let np = pass_profs.len() as u64;
    let nf = fail_profs.len() as u64;
    let n  = np + nf;
    let gini_before = 2 * np * nf;   // Gini_before × n²

    let mut best_gain: i64 = -1;
    let mut best_d = 0usize;
    let mut best_c = 0usize;
    let mut best_t = 0u64;
    let mut best_pil = true;         // pass is on right (larger) side

    for c in 0..N_CRITERIA {
        for d in 0..=DEPTH {
            let mut vals: Vec<(u64, u8)> = pass_profs.iter()
                .map(|p| (p.crit[c][d], 0u8))
                .chain(fail_profs.iter().map(|p| (p.crit[c][d], 1u8)))
                .collect();
            vals.sort_unstable_by_key(|&(v, _)| v);

            let mut nl_pass: u64 = 0;
            let mut nl_fail: u64 = 0;

            for (i, &(v, lbl)) in vals.iter().enumerate() {
                if lbl == 0 { nl_pass += 1; } else { nl_fail += 1; }
                let nl = (i + 1) as u64;
                let nr = n - nl;
                if nr == 0 { continue; }
                // 次の値と同じなら tie → 分割点をスキップ
                if i + 1 < vals.len() && vals[i + 1].0 == v { continue; }

                let nr_pass = np - nl_pass;
                let nr_fail = nf - nl_fail;

                let gain = (gini_before * nl * nr) as i64
                    - (2 * nl_pass * nl_fail * nr * n) as i64
                    - (2 * nr_pass * nr_fail * nl * n) as i64;

                if gain > best_gain {
                    best_gain = gain;
                    best_d    = d;
                    best_c    = c;
                    best_t    = v;
                    // pass_is_right (右側が pass クラスの多数) = 正解数比較で決定
                    // 右=pass: correct = nr_pass + nl_fail
                    // 右=fail: correct = nl_pass + nr_fail
                    best_pil = nr_pass + nl_fail >= nl_pass + nr_fail;
                }
            }
        }
    }
    (best_d, best_c, best_t, best_pil)
}

/// Gini 利得で選択した分割を使う分類器 (単一深度・単一基準, 参照実装)。
/// 閾値は「左パーティションの最大値」なので v > thresh が右側 (大きい側)。
/// 主要 RF では classify_gini_multidepth を使用する。
#[allow(dead_code)]
#[inline]
fn classify_gini(
    profile: &DepthProfile,
    depth: usize,
    crit: usize,
    thresh: u64,
    pass_is_right: bool,
) -> u8 {
    let v = profile.crit[crit][depth];
    if pass_is_right { if v > thresh { 0 } else { 1 } }
    else             { if v <= thresh { 0 } else { 1 } }
}

/// 指定深度 target_d のみを対象に Gini 利得で最良 (基準, 閾値, 方向) を選択する。
/// gini_gain_best_split の depth 固定版。返値: (best_crit, best_thresh, pass_is_right)。
fn gini_gain_at_depth(
    pass_profs: &[DepthProfile],
    fail_profs: &[DepthProfile],
    target_d: usize,
) -> (usize, u64, bool) {
    let np = pass_profs.len() as u64;
    let nf = fail_profs.len() as u64;
    let n  = np + nf;
    let gini_before = 2 * np * nf;

    let mut best_gain: i64 = -1;
    let mut best_c = 0usize;
    let mut best_t = 0u64;
    let mut best_pil = true;

    for c in 0..N_CRITERIA {
        let mut vals: Vec<(u64, u8)> = pass_profs.iter()
            .map(|p| (p.crit[c][target_d], 0u8))
            .chain(fail_profs.iter().map(|p| (p.crit[c][target_d], 1u8)))
            .collect();
        vals.sort_unstable_by_key(|&(v, _)| v);

        let mut nl_pass: u64 = 0;
        let mut nl_fail: u64 = 0;
        for (i, &(v, lbl)) in vals.iter().enumerate() {
            if lbl == 0 { nl_pass += 1; } else { nl_fail += 1; }
            let nl = (i + 1) as u64;
            let nr = n - nl;
            if nr == 0 { continue; }
            if i + 1 < vals.len() && vals[i + 1].0 == v { continue; }
            let nr_pass = np - nl_pass;
            let nr_fail = nf - nl_fail;
            let gain = (gini_before * nl * nr) as i64
                - (2 * nl_pass * nl_fail * nr * n) as i64
                - (2 * nr_pass * nr_fail * nl * n) as i64;
            if gain > best_gain {
                best_gain = gain;
                best_c = c;
                best_t = v;
                best_pil = nr_pass + nl_fail >= nl_pass + nr_fail;
            }
        }
    }
    (best_c, best_t, best_pil)
}

/// per-depth 整数化 Gini 利得による多段階分類 (主要 RF 分類器)。
///
/// 各深度 d について独立に Gini 利得最大の基準 c*(d) と閾値を選択し、
/// DEPTH+1 個の深度投票の多数決で予測する (float 禁止・決定論的)。
/// gini_gain_at_depth() を使い個別サンプルデータから整数 Gini 利得を計算する。
fn classify_gini_multidepth(
    profile: &DepthProfile,
    pass_profs: &[DepthProfile],
    fail_profs: &[DepthProfile],
) -> u8 {
    let mut ones = 0usize;
    for d in 0..=DEPTH {
        let (best_c, best_t, pil) = gini_gain_at_depth(pass_profs, fail_profs, d);
        let v = profile.crit[best_c][d];
        let vote: u8 = if pil { if v > best_t { 0 } else { 1 } }
                       else   { if v <= best_t { 0 } else { 1 } };
        ones += vote as usize;
    }
    if ones * 2 >= DEPTH_P1 { 1 } else { 0 }
}

/// per-depth 分離度 (mean-based) による多段階分類 (比較用)。
///
/// 各深度 d について独立に最良基準 c*(d) と閾値を計算し、
/// DEPTH+1 個の深度投票の多数決で予測する (float 禁止・決定論的)。
#[allow(dead_code)]
fn classify_multidepth(
    profile: &DepthProfile,
    pass_grid: &[[u64; DEPTH_P1]; N_CRITERIA],
    fail_grid: &[[u64; DEPTH_P1]; N_CRITERIA],
) -> u8 {
    let mut ones = 0usize;
    for d in 0..=DEPTH {
        // per-depth best criterion
        let mut best_c = 0usize;
        let mut best_sep = 0u64;
        for c in 0..N_CRITERIA {
            let pm  = pass_grid[c][d];
            let fm  = fail_grid[c][d];
            let sep = if pm > fm { pm - fm } else { fm - pm };
            if sep > best_sep { best_sep = sep; best_c = c; }
        }
        let pm    = pass_grid[best_c][d];
        let fm    = fail_grid[best_c][d];
        let thresh = (pm + fm) / 2;
        let pil   = pm >= fm;
        let vote  = {
            let v = profile.crit[best_c][d];
            if pil { if v >= thresh { 0u8 } else { 1u8 } }
            else   { if v <= thresh { 0u8 } else { 1u8 } }
        };
        ones += vote as usize;
    }
    if ones * 2 >= DEPTH_P1 { 1 } else { 0 }
}

// ── 精度 ─────────────────────────────────────────────────────────────────────

fn accuracy(preds: &[u8], labels: &[u8]) -> u32 {
    let ok = preds.iter().zip(labels).filter(|(&p, &l)| p == l).count();
    (ok * 100 / preds.len().max(1)) as u32
}

// ── ファイル読み込み ─────────────────────────────────────────────────────────

fn load_files(dir: &str, max_n: usize) -> Vec<(String, Vec<u8>)> {
    let mut entries: Vec<_> = fs::read_dir(dir).expect("dir read")
        .flatten()
        .filter(|e| e.path().extension().map(|x| x == "rs").unwrap_or(false))
        .collect();
    entries.sort_by_key(|e| e.file_name());
    entries.into_iter().take(max_n)
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            fs::read(e.path()).ok().map(|b| (name, b))
        })
        .collect()
}

// ── Plotters: ヒートマップ ───────────────────────────────────────────────────

fn plot_heatmap(
    path: &str,
    pass_grid: &[[u64; DEPTH_P1]; N_CRITERIA],
    fail_grid: &[[u64; DEPTH_P1]; N_CRITERIA],
    best_depth: usize,
    best_crit: usize,
) -> Result<(), Box<dyn std::error::Error>> {
    let root = BitMapBackend::new(path, (1000, 520)).into_drawing_area();
    root.fill(&WHITE)?;

    root.draw_text(
        "E91-CGBT 深度×分割基準ヒートマップ  左=PASS / 右=FAIL  ★=最良分割",
        &TextStyle::from((FAM_SANS, 14u32).into_font()).color(&BLACK),
        (10, 6),
    )?;

    let (la, ra) = root.split_horizontally(500);

    for (area, grid, label) in [
        (&la, pass_grid, "PASS"),
        (&ra, fail_grid, "FAIL"),
    ] {
        let max_val: u64 = grid.iter().flat_map(|r| r.iter()).cloned().max().unwrap_or(1).max(1);
        let cell_w = 56usize;
        let cell_h = 48usize;
        let x_off  = 64usize;
        let y_off  = 50usize;

        area.draw_text(
            label,
            &TextStyle::from((FAM_SANS, 13u32).into_font()).color(&BLACK),
            (210, 26),
        )?;

        for (c, cname) in CRIT_LABELS.iter().enumerate() {
            area.draw_text(
                cname,
                &TextStyle::from((FAM_SANS, 8u32).into_font()).color(&BLACK),
                ((x_off + c * cell_w + 2) as i32, (y_off - 16) as i32),
            )?;
        }
        for d in 0..=DEPTH {
            area.draw_text(
                &format!("d{}", d),
                &TextStyle::from((FAM_SANS, 8u32).into_font()).color(&BLACK),
                (2, (y_off + d * cell_h + cell_h / 2 - 4) as i32),
            )?;
            for c in 0..N_CRITERIA {
                let val  = grid[c][d];
                let norm = (val * 255 / max_val) as u8;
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
                // 最良セルに星印
                if c == best_crit && d == best_depth {
                    area.draw(&Rectangle::new(
                        [(x0 + 1, y0 + 1), (x0 + cell_w as i32 - 2, y0 + cell_h as i32 - 2)],
                        WHITE.stroke_width(2),
                    ))?;
                }
                area.draw_text(
                    &format!("{}", val),
                    &TextStyle::from((FAM_SANS, 7u32).into_font()).color(&WHITE),
                    (x0 + 2, y0 + cell_h as i32 / 2 - 3),
                )?;
            }
        }
    }
    root.present()?;
    Ok(())
}

// ── Plotters: syndrome 棒グラフ ───────────────────────────────────────────────

fn plot_root_sample(
    path: &str,
    pass_syndromes: &[u32],
    fail_syndromes: &[u32],
    pass_root_bits: u64,
    fail_root_xor:  u64,
) -> Result<(), Box<dyn std::error::Error>> {
    let root_canvas = BitMapBackend::new(path, (720, 420)).into_drawing_area();
    root_canvas.fill(&WHITE)?;

    root_canvas.draw_text(
        "E91-CGBT: 根サンプル syndrome 分布  [BLUE=pass, RED=fail]",
        &TextStyle::from((FAM_SANS, 13u32).into_font()).color(&BLACK),
        (10, 8),
    )?;

    // syndrome ヒストグラム
    let mut bp = [0u32; 65];
    let mut bf = [0u32; 65];
    for &s in pass_syndromes { bp[s.min(64) as usize] += 1; }
    for &s in fail_syndromes { bf[s.min(64) as usize] += 1; }
    let max_h = bp.iter().chain(bf.iter()).cloned().max().unwrap_or(1).max(1);

    let bar_w   = 5usize;
    let chart_h = 230usize;
    let x_off   = 50usize;
    let y_base  = 290usize;

    for i in 0..65usize {
        let hp = (bp[i] as usize * chart_h / max_h as usize).min(chart_h);
        let hf = (bf[i] as usize * chart_h / max_h as usize).min(chart_h);
        let xp = x_off + i * bar_w * 2;
        let xf = xp + bar_w;
        if hp > 0 {
            root_canvas.draw(&Rectangle::new(
                [(xp as i32, (y_base - hp) as i32), ((xp + bar_w) as i32, y_base as i32)],
                BLUE.filled(),
            ))?;
        }
        if hf > 0 {
            root_canvas.draw(&Rectangle::new(
                [(xf as i32, (y_base - hf) as i32), ((xf + bar_w) as i32, y_base as i32)],
                RED.filled(),
            ))?;
        }
    }
    root_canvas.draw_text("0",  &TextStyle::from((FAM_SANS, 8u32).into_font()).color(&BLACK), (x_off as i32, y_base as i32 + 4))?;
    root_canvas.draw_text("32", &TextStyle::from((FAM_SANS, 8u32).into_font()).color(&BLACK), ((x_off + 32 * bar_w * 2) as i32, y_base as i32 + 4))?;
    root_canvas.draw_text("64", &TextStyle::from((FAM_SANS, 8u32).into_font()).color(&BLACK), ((x_off + 64 * bar_w * 2) as i32, y_base as i32 + 4))?;
    root_canvas.draw_text("syndrome (root.count_ones())", &TextStyle::from((FAM_SANS, 9u32).into_font()).color(&BLACK), (220, y_base as i32 + 16))?;

    // 64-bit root パターン可視化 (pass XOR / fail XOR の差分 bit 表示)
    let diff_bits = pass_root_bits ^ fail_root_xor;
    root_canvas.draw_text(
        "64-bit root diff pattern  [pass XOR fail XOR]: bit=1(RED) / bit=0(BLUE)",
        &TextStyle::from((FAM_SANS, 9u32).into_font()).color(&BLACK),
        (10, y_base as i32 + 40),
    )?;
    for i in 0..64usize {
        let bit = (diff_bits >> i) & 1;
        let color = if bit == 1 { RED } else { BLUE };
        let x = (10 + i * 9) as i32;
        let y = (y_base + 60) as i32;
        root_canvas.draw(&Rectangle::new(
            [(x, y), (x + 7, y + 18)],
            color.filled(),
        ))?;
    }
    root_canvas.present()?;
    Ok(())
}

// ── Plotters: ランダムフォレスト精度 ─────────────────────────────────────────

/// RF 精度棒グラフ: sep-stump (青) と per-depth Gini (緑) を seed 毎にペアで表示。
/// MV_stump (赤) / MV_Gini (橙) を末尾に追加。
fn plot_rf_accuracy(
    path: &str,
    seed_accs:    &[u32; N_SEEDS],
    seed_md_accs: &[u32; N_SEEDS],
    majority_acc:    u32,
    majority_md_acc: u32,
) -> Result<(), Box<dyn std::error::Error>> {
    let root = BitMapBackend::new(path, (760, 360)).into_drawing_area();
    root.fill(&WHITE)?;

    root.draw_text(
        "E91-CGBT: RF 精度  青=sep-stump  緑=per-depth Gini [FINAL]  赤/橙=多数決",
        &TextStyle::from((FAM_SANS, 11u32).into_font()).color(&BLACK),
        (8, 8),
    )?;

    let chart_h  = 230usize;
    let bar_w    = 22usize; // 各 seed に stump/gini の 2 本
    let pair_gap = 4usize;  // ペア内間隔
    let grp_gap  = 10usize; // seed グループ間
    let mv_gap   = 18usize; // MV 前スペース
    let x_off    = 28usize;
    let y_base   = 305usize;

    let green = RGBColor(0, 160, 60);
    let orange = RGBColor(220, 130, 0);

    for i in 0..N_SEEDS {
        let xs = x_off + i * (bar_w * 2 + pair_gap + grp_gap);
        let xg = xs + bar_w + pair_gap;

        let hs = (seed_accs[i] as usize * chart_h) / 100;
        let hg = (seed_md_accs[i] as usize * chart_h) / 100;

        root.draw(&Rectangle::new(
            [(xs as i32, (y_base - hs) as i32), ((xs + bar_w) as i32, y_base as i32)],
            BLUE.filled(),
        ))?;
        root.draw(&Rectangle::new(
            [(xg as i32, (y_base - hg) as i32), ((xg + bar_w) as i32, y_base as i32)],
            green.filled(),
        ))?;
        root.draw_text(
            &format!("{}%", seed_accs[i]),
            &TextStyle::from((FAM_SANS, 8u32).into_font()).color(&BLACK),
            (xs as i32 + 1, (y_base - hs - 12) as i32),
        )?;
        root.draw_text(
            &format!("{}%", seed_md_accs[i]),
            &TextStyle::from((FAM_SANS, 8u32).into_font()).color(&BLACK),
            (xg as i32 + 1, (y_base - hg - 12) as i32),
        )?;
        root.draw_text(
            &format!("G{}", i),
            &TextStyle::from((FAM_SANS, 8u32).into_font()).color(&BLACK),
            ((xs + bar_w / 2) as i32 - 4, y_base as i32 + 5),
        )?;
    }

    let xmv_base = x_off + N_SEEDS * (bar_w * 2 + pair_gap + grp_gap) + mv_gap;
    let xmv_g   = xmv_base + bar_w + pair_gap;
    let hms  = (majority_acc    as usize * chart_h) / 100;
    let hmg  = (majority_md_acc as usize * chart_h) / 100;
    root.draw(&Rectangle::new(
        [(xmv_base as i32, (y_base - hms) as i32), ((xmv_base + bar_w) as i32, y_base as i32)],
        RED.filled(),
    ))?;
    root.draw(&Rectangle::new(
        [(xmv_g as i32, (y_base - hmg) as i32), ((xmv_g + bar_w) as i32, y_base as i32)],
        orange.filled(),
    ))?;
    root.draw_text(&format!("{}%", majority_acc),    &TextStyle::from((FAM_SANS, 8u32).into_font()).color(&BLACK), (xmv_base as i32 + 1, (y_base - hms - 12) as i32))?;
    root.draw_text(&format!("{}%", majority_md_acc), &TextStyle::from((FAM_SANS, 8u32).into_font()).color(&BLACK), (xmv_g    as i32 + 1, (y_base - hmg - 12) as i32))?;
    root.draw_text("MV", &TextStyle::from((FAM_SANS, 8u32).into_font()).color(&BLACK), (xmv_base as i32 + 4, y_base as i32 + 5))?;
    root.draw_text(
        "G0-G6: decimation=[2,4,5,7,8,13,14]  MV=多数決  橙=Gini [FINAL]",
        &TextStyle::from((FAM_SANS, 9u32).into_font()).color(&BLACK),
        (8, y_base as i32 + 22),
    )?;

    root.present()?;
    Ok(())
}

// ── メイン ───────────────────────────────────────────────────────────────────

fn main() -> Result<(), Box<dyn std::error::Error>> {
    fs::create_dir_all(OUT_DIR)?;
    setup_fonts();

    println!("E91-CGBT: CyclicGoldBitTree");
    println!("  DEPTH={}  N_LEAVES={}  N_FILES={}×2  N_SEEDS={}  N_CRITERIA={}",
        DEPTH, N_LEAVES, N_FILES, N_SEEDS, N_CRITERIA);
    println!("{}", "=".repeat(72));

    // ── Step 1: GOLD 系列生成 + 自己相関検証 (LFSR 次数 10/63/31) ──────────
    println!("[Step 1] LFSR 次数別 GOLD 系列生成 + 自己相関検証...");

    // 次数 10 (L=1023): bitrag-core の gold_seq() を再利用 (preferred pair decimation=65)
    let gold_i32  = gold_seq();
    let gold_bits: Vec<u8> = gold_i32.iter().map(|&g| if g > 0 { 1 } else { 0 }).collect();
    assert_eq!(gold_bits.len(), GOLD_L);

    // (A) m系列自己相関検証: degree-10 原始多項式 x^10+x^9+x^2+1 (tap=0x204) で単独生成し PSR を確認する。
    // これは m_seq_n の実装正しさを保証するための品質ゲートであり、framing に使う gold_seq とは別。
    // tap=0x09 は次数10 GF(2) で原始多項式ではないため (周期≈21), framing は gold_seq() を使い続ける。
    // 検証に使う tap=0x204 は period=1023 を持つことが静的に確認済み (find_primitives で列挙)。
    // 理論値: peak=1023, sidelobe=1 → PSR×10 = 10230。threshold=5000 は生成バグ検出用。
    let m1_alone = m_seq_n(10, 0x204, GOLD_L);
    let (m1_peak, m1_sl, m1_psr) = autocorr_psr_x10(&m1_alone);
    println!("  [m-seq AC] degree=10 (tap=0x204, primitive): peak={} sidelobe_max={} PSR×10={}",
        m1_peak, m1_sl, m1_psr);
    if m1_psr < GOLD_PSR_MIN_X10 {
        eprintln!("[ERROR] m-seq PSR×10={} < threshold={}: m_seq_n 実装バグの可能性 → 終了",
            m1_psr, GOLD_PSR_MIN_X10);
        std::process::exit(1);
    } else {
        println!("  [AC-GATE-OK] m-seq PSR×10={} >= {} (2値自己相関 ≡ max-length 確認)", m1_psr, GOLD_PSR_MIN_X10);
    }

    // (B) GOLD コード自己相関 (情報表示のみ):
    // GOLD コード (m1 XOR decimated m1) の自己相関は m-seq より低い (3値 preferred pair クロス相関と別概念)。
    // PSR < 100 は GOLD コードとして許容範囲内。品質ゲートはかけない。
    let (peak10, sl10, psr10) = autocorr_psr_x10(&gold_i32);
    println!("  [GOLD AC]  degree=10 GOLD (m1⊕m2, d=65): peak={} sidelobe_max={} PSR×10={} (参考値)",
        peak10, sl10, psr10);

    // 次数 63 (truncated to 1023 bits for comparison): tap=0x1B (GF(2^63) primitive の近似)
    // 完全系列長 = 2^63-1 は実行不可なため先頭 1023 bit を使用 (PSR 品質は低下するが関数の汎用性を示す)
    let m63 = m_seq_n(63, 0x1B, GOLD_L);
    // GOLD: decimation d=5, gcd(5, truncated_1023) ≈ gcd(5,1023)=1 → pseudo-GOLD
    let gold63 = gold_seq_n(&m63, 5);
    let (peak63, sl63, psr63) = autocorr_psr_x10(&gold63);
    println!("  degree=63 (trunc to {}, tap=0x1B): peak={} sl_max={} PSR×10={}", GOLD_L, peak63, sl63, psr63);

    // 次数 31 (truncated to 1023 bits): tap=0x09 (同一 tap、次数だけ変える)
    // known primitive poly candidates for GF(2^31): 0x09 works for many degrees
    let m31 = m_seq_n(31, 0x09, GOLD_L);
    let gold31 = gold_seq_n(&m31, 3);
    let (peak31, sl31, psr31) = autocorr_psr_x10(&gold31);
    println!("  degree=31 (trunc to {}, tap=0x09): peak={} sl_max={} PSR×10={}", GOLD_L, peak31, sl31, psr31);

    // popcount 検証: {-1,+1} → 和 = peak - 2*(負の個数)
    let neg10 = gold_i32.iter().filter(|&&v| v < 0).count();
    let neg63 = gold63.iter().filter(|&&v| v < 0).count();
    let neg31 = gold31.iter().filter(|&&v| v < 0).count();
    println!("  popcount({{-1}}): d10={} d63={} d31={}", neg10, neg63, neg31);

    // ── Step 2: データセット読み込み ────────────────────────────────────────
    println!("[Step 2] データセット読み込み ({} pass, {} fail)...", N_FILES, N_FILES);
    let pass_files = load_files(PASS_DIR, N_FILES);
    let fail_files = load_files(FAIL_DIR, N_FILES);
    let n_pass  = pass_files.len();
    let n_fail  = fail_files.len();
    let n_total = n_pass + n_fail;
    println!("  loaded: {} pass, {} fail", n_pass, n_fail);

    // ── Step 3: 7 GOLD seed × (pass+fail) のプロファイル生成 ─────────────────
    // GOLD 多様性: GOLD_DECIMATIONS[i] の decimation 値で 7 つの異なる GOLD 系列を生成する。
    // 各系列は gold_seq_n(&m1_prim, d_i) = m1[j] * m1[d_i*j % L] であり、
    // d_i が異なるため系列が異なる (同一系列の位相シフトではない)。
    println!("[Step 3] プロファイル生成 ({} seeds × {} files)...", N_SEEDS, n_total);

    let gold_seeds_bits: Vec<Vec<u8>> = GOLD_DECIMATIONS.iter()
        .map(|&d| {
            let g = gold_seq_n(&m1_alone, d);
            g.iter().map(|&v| if v > 0 { 1u8 } else { 0u8 }).collect()
        })
        .collect();

    let mut all_pass: Vec<Vec<DepthProfile>> = vec![vec![]; N_SEEDS];
    let mut all_fail: Vec<Vec<DepthProfile>> = vec![vec![]; N_SEEDS];

    for seed in 0..N_SEEDS {
        let gold_bits_seed = &gold_seeds_bits[seed];
        for (_, bytes) in &pass_files {
            let tree = CyclicGoldBitTree::build(bytes, gold_bits_seed, 0);
            all_pass[seed].push(DepthProfile::compute(&tree));
        }
        for (_, bytes) in &fail_files {
            let tree = CyclicGoldBitTree::build(bytes, gold_bits_seed, 0);
            all_fail[seed].push(DepthProfile::compute(&tree));
        }
    }
    println!("  完了");

    // ── Step 4: グリーディ決定木 (深度×基準 最良ペア選択, seed 0) ───────────
    println!("[Step 4] グリーディ決定木 (seed 0)...");
    let pass_grid0 = mean_grid_cd(&all_pass[0]);
    let fail_grid0 = mean_grid_cd(&all_fail[0]);
    let (best_depth, best_crit, bpm, bfm, thresh, pil) =
        greedy_best_split(&pass_grid0, &fail_grid0);
    println!("  最良分割 (global stump): depth=d{} criterion={}", best_depth, CRIT_LABELS[best_crit]);
    println!("  pass_mean={} fail_mean={} thresh={} pass_is_larger={}", bpm, bfm, thresh, pil);

    // 深度別 最良基準 (per-depth greedy selection):
    // 各深度 d で独立に最大 separation を与える基準を選ぶ。
    // 分類器自体は global stump を使用するが、ここでは各深度の優位基準を可視化する。
    println!("  --- per-depth best criterion ---");
    let mut per_depth_best: Vec<(usize, u64)> = vec![(0, 0); DEPTH_P1];
    for d in 0..=DEPTH {
        let mut best_c = 0usize;
        let mut best_sep = 0u64;
        for c in 0..N_CRITERIA {
            let pm  = pass_grid0[c][d];
            let fm  = fail_grid0[c][d];
            let sep = if pm > fm { pm - fm } else { fm - pm };
            if sep > best_sep { best_sep = sep; best_c = c; }
        }
        per_depth_best[d] = (best_c, best_sep);
        println!("    d{}: {} (sep={})", d, CRIT_LABELS[best_c], best_sep);
    }

    // ── Step 5: ランダムフォレスト (7 GOLD seed) ──────────────────────────────
    println!("[Step 5] ランダムフォレスト (7 seed)...");

    let labels: Vec<u8> = (0..n_pass).map(|_| 0u8)
        .chain((0..n_fail).map(|_| 1u8)).collect();

    let mut seed_accs    = [0u32; N_SEEDS];
    let mut seed_md_accs = [0u32; N_SEEDS]; // per-depth multidepth 分類器の精度
    let mut vote_matrix: Vec<[u8; N_SEEDS]>    = vec![[0u8; N_SEEDS]; n_total];
    let mut vote_matrix_md: Vec<[u8; N_SEEDS]> = vec![[0u8; N_SEEDS]; n_total];

    for seed in 0..N_SEEDS {
        let pg = mean_grid_cd(&all_pass[seed]);
        let fg = mean_grid_cd(&all_fail[seed]);

        // (A) separation stump (mean-based): 比較用
        let (sd, sc, _, _, st, pils) = greedy_best_split(&pg, &fg);
        let preds: Vec<u8> = all_pass[seed].iter().chain(all_fail[seed].iter())
            .map(|p| classify(p, sd, sc, st, pils))
            .collect();

        // (B) per-depth 整数化 Gini 利得 多段階分類器 (主要 RF 分類器):
        //     各深度 d で独立に Gini 利得最大の基準と閾値を選択し、深度間多数決で予測。
        let preds_md: Vec<u8> = all_pass[seed].iter().chain(all_fail[seed].iter())
            .map(|p| classify_gini_multidepth(p, &all_pass[seed], &all_fail[seed]))
            .collect();

        seed_accs[seed]    = accuracy(&preds, &labels);
        seed_md_accs[seed] = accuracy(&preds_md, &labels);
        for (fi, (&pr, &prmd)) in preds.iter().zip(preds_md.iter()).enumerate() {
            vote_matrix[fi][seed]    = pr;
            vote_matrix_md[fi][seed] = prmd;
        }
        println!("  seed {} (dec={}): sep[d{} {}]={}%  per-depth-Gini={}%",
            seed, GOLD_DECIMATIONS[seed],
            sd, CRIT_LABELS[sc], seed_accs[seed],
            seed_md_accs[seed]);
    }

    let mv_preds: Vec<u8> = vote_matrix.iter().map(|votes| {
        let ones = votes.iter().filter(|&&v| v == 1).count();
        if ones * 2 >= N_SEEDS { 1 } else { 0 }
    }).collect();
    let majority_acc = accuracy(&mv_preds, &labels);

    let mv_preds_md: Vec<u8> = vote_matrix_md.iter().map(|votes| {
        let ones = votes.iter().filter(|&&v| v == 1).count();
        if ones * 2 >= N_SEEDS { 1 } else { 0 }
    }).collect();
    let majority_md_acc = accuracy(&mv_preds_md, &labels);

    println!("  多数決 (stump) acc={}%  多数決 (per-depth) acc={}%",
        majority_acc, majority_md_acc);

    // ── Step 6: syndrome 統計 ────────────────────────────────────────────────
    println!("[Step 6] syndrome 統計...");
    let pass_syndromes: Vec<u32> = all_pass[0].iter().map(|p| p.syndrome).collect();
    let fail_syndromes: Vec<u32> = all_fail[0].iter().map(|p| p.syndrome).collect();
    let pass_syn_mean: u32 = pass_syndromes.iter().sum::<u32>() / n_pass.max(1) as u32;
    let fail_syn_mean: u32 = fail_syndromes.iter().sum::<u32>() / n_fail.max(1) as u32;

    // XOR prototype: XOR of all root values
    let pass_root_xor = all_pass[0].iter().fold(0u64, |acc, p| acc ^ p.root);
    let fail_root_xor = all_fail[0].iter().fold(0u64, |acc, p| acc ^ p.root);
    let prototype_hamming = (pass_root_xor ^ fail_root_xor).count_ones();
    println!("  pass syndrome 平均: {}", pass_syn_mean);
    println!("  fail syndrome 平均: {}", fail_syn_mean);
    println!("  pass XOR prototype (64-bit): {:064b}", pass_root_xor);
    println!("  pass XOR prototype syndrome: {}", pass_root_xor.count_ones());
    println!("  fail XOR prototype (64-bit): {:064b}", fail_root_xor);
    println!("  fail XOR prototype syndrome: {}", fail_root_xor.count_ones());
    println!("  prototype XOR Hamming distance: {}", prototype_hamming);

    // ── Step 7: Plotters 出力 ────────────────────────────────────────────────
    println!("[Step 7] Plotters 出力...");

    let heatmap_path = format!("{}/heatmap.png", OUT_DIR);
    plot_heatmap(&heatmap_path, &pass_grid0, &fail_grid0, best_depth, best_crit)?;
    println!("  → {}", heatmap_path);

    let root_path = format!("{}/root_sample.png", OUT_DIR);
    plot_root_sample(&root_path, &pass_syndromes, &fail_syndromes, pass_root_xor, fail_root_xor)?;
    println!("  → {}", root_path);

    let rf_path = format!("{}/rf_accuracy.png", OUT_DIR);
    plot_rf_accuracy(&rf_path, &seed_accs, &seed_md_accs, majority_acc, majority_md_acc)?;
    println!("  → {}", rf_path);

    // ── Step 8: result.md ────────────────────────────────────────────────────
    println!("[Step 8] result.md 出力...");
    let md = build_result_md(
        best_depth, best_crit, bpm, bfm, thresh, pil,
        &seed_accs, &seed_md_accs, majority_acc, majority_md_acc,
        pass_syn_mean, fail_syn_mean,
        &pass_syndromes, &fail_syndromes,
        pass_root_xor, fail_root_xor, prototype_hamming,
        m1_peak, m1_sl, m1_psr,
        peak10, sl10, psr10,
        peak63, sl63, psr63,
        peak31, sl31, psr31,
    );
    let md_path = format!("{}/result.md", OUT_DIR);
    fs::write(&md_path, &md)?;
    println!("  → {}", md_path);

    println!("\n{}", "=".repeat(72));
    println!("E91-CGBT 完了  最良 sep-stump 分割: d{}/{}", best_depth, CRIT_LABELS[best_crit]);
    println!("主要分類器 (per-depth Gini 多段階) 多数決精度: {}%  [FINAL]", majority_md_acc);
    println!("比較 sep-stump 多数決精度: {}%", majority_acc);

    Ok(())
}

// ── result.md 生成 ───────────────────────────────────────────────────────────

#[allow(clippy::too_many_arguments)]
fn build_result_md(
    best_depth: usize, best_crit: usize,
    bpm: u64, bfm: u64, thresh: u64, pil: bool,
    seed_accs: &[u32; N_SEEDS], seed_md_accs: &[u32; N_SEEDS],
    majority_acc: u32, majority_md_acc: u32,
    pass_syn_mean: u32, fail_syn_mean: u32,
    pass_syns: &[u32], fail_syns: &[u32],
    pass_root: u64, fail_root: u64, proto_hamming: u32,
    m1_peak: i64, m1_sl: i64, m1_psr: i64,
    peak10: i64, sl10: i64, psr10: i64,
    peak63: i64, sl63: i64, psr63: i64,
    peak31: i64, sl31: i64, psr31: i64,
) -> String {
    let seed_rows: String = seed_accs.iter().zip(seed_md_accs.iter()).enumerate()
        .map(|(i, (&sep, &gini))| format!(
            "| G{} | {} | {} | {} |",
            i, GOLD_DECIMATIONS[i], sep, gini))
        .collect::<Vec<_>>().join("\n");

    let pass_syn_list = pass_syns.iter().map(|s| s.to_string()).collect::<Vec<_>>().join(", ");
    let fail_syn_list = fail_syns.iter().map(|s| s.to_string()).collect::<Vec<_>>().join(", ");

    let pass_root_bin: String = (0..64).rev()
        .map(|i| if (pass_root >> i) & 1 == 1 { '1' } else { '0' })
        .collect();
    let fail_root_bin: String = (0..64).rev()
        .map(|i| if (fail_root >> i) & 1 == 1 { '1' } else { '0' })
        .collect();

    format!(r#"# E91-CGBT: CyclicGoldBitTree 実験結果

## 実験概要

| 項目 | 値 |
|------|-----|
| 実験番号 | 91 |
| 手法 | CyclicGoldBitTree (XOR バタフライ集約 + 7基準 + RF) |
| データ | dataset-rustc-ui pass×{nf} + fail×{nf} |
| 木深度 | {DEPTH} (葉数={N_LEAVES}) |
| GOLD 系列 | 次数 10/63/31 LFSR, L=1023 (実験では次数10使用) |
| GOLD seeds | {N_SEEDS} 種 (decimation 値 [2,4,5,7,8,13,14] による 7つの異なる GOLD 系列) |
| シード多様性 | 各 seed は gold_seq_n(&m1_prim, d_i) = m1[i]*m1[d_i*i % L]; d_i ≠ d_j → 系列が異なる |
| m1 生成 | tap=0x204 (degree-10 primitive, period=1023) の最大長系列 |
| gcd 条件 | gcd(d_i, 1023)=1 (1023=3×11×31 の因数を d_i が持たない) を全値で確認 |
| 分割基準 | Gini / EntrEst / TropMax / TropMin / Gradient / Laplacian / Sort16 |
| EntrEst 実装 | popcount(w ^ w.rotate_right(1)) — ビット遷移数近似 (Shannon log 不使用, float 禁止のため) |
| Sort16 実装 | popcount(w >> 48) — 上位 16bit 密度 (MBS セグメント 1-bit 率, explicit top-k ではない) |
| Gini 実装 | mean(2p(64-p)) where p=popcount(w) — 整数化 Gini 不純度代理 |
| 分類器方針 | per-depth 多段階: 各深度で gini_gain 最大の分割を選択し DEPTH+1 深度多数決 [FINAL] |
| 入力上限 | N_LEAVES=256 × 8 B = **2048 B** でトランケート (それ以上は先頭のみ使用, 短い場合 0-pad) |
| 制約 | float 禁止, ハイパーパラメータ禁止, 実プロセス起動なし |

## 数学的対応表

| CyclicGoldBitTree 操作 | 代数構造 |
|------------------------|---------|
| XOR バタフライ集約 (葉→根) | WHT (Walsh-Hadamard 変換) 同型 |
| MBS-Gg-LBS フレーム (GOLD搬送) | CDMA 拡散 (preferred pair GOLD コード) |
| n4 右循環シフト (Gg セグメント) | GF(2) 右循環畳み込み |
| n4 左循環シフト (MBS セグメント) | GF(2) 左循環畳み込み |
| 根サンプル (root XOR) | GF(2) シンドローム |
| 葉 ID 体系 (root=1, 左=2n, 右=2n+1) | Kademlia DHT XNOR 距離空間 |

## LFSR 自己相関検証

### m-seq 品質ゲート (degree-10 原始多項式 tap=0x204 で確認)

| 系列 | tap | 長さ | peak | sidelobe_max | PSR×10 | 判定 |
|------|-----|------|------|-------------|-------|------|
| d10 m-seq (primitive) | 0x204 | 1023 | {m1_peak} | {m1_sl} | {m1_psr} | ≥5000→OK |

理論値: peak=1023, sidelobe=1 → PSR×10=10230。tap=0x204 は period=1023 (maximal-length) を確認済み。

### GOLD コード自己相関 (framing 用, 情報のみ)

GOLD コードは m1 × decimated-m1 (XOR) の積。autocorrelation は 2値性を持たない (参考値として記録)。

| 次数 | tap_poly | 長さ | peak | sidelobe_max | PSR×10 | 備考 |
|------|---------|------|------|-------------|-------|------|
| 10 (GOLD, d=65) | 0x09 | 1023 | {peak10} | {sl10} | {psr10} | 参考値 |
| 63 (truncated) | 0x1B | 1023 | {peak63} | {sl63} | {psr63} | 参考値 |
| 31 (truncated) | 0x09 | 1023 | {peak31} | {sl31} | {psr31} | 参考値 |

m_seq_n は degree 2..=63 をサポートし、63 bit LFSR (u64 状態) まで実装済み。

## グリーディ決定木 (深度×基準 最良ペア選択, seed G0)

**注記**: 分割選択は pass/fail の深度×基準平均値の差 (separation) を最大化する近似手法であり、
厳密な per-depth 情報利得最小化 (ID3/C4.5 方式) ではない。整数演算のみで float 禁止制約を維持する
ための代替実装であり、precision/recall トレードオフを separation で代理計算している。

| 項目 | 値 |
|------|-----|
| 最良分割深度 | d{best_depth} |
| 最良分割基準 | {best_crit_name} |
| pass_mean@(d{best_depth}, {best_crit_name}) | {bpm} |
| fail_mean@(d{best_depth}, {best_crit_name}) | {bfm} |
| 閾値 (算術平均) | {thresh} |
| pass_mean > fail_mean | {pil} |

## ランダムフォレスト精度 (7-seed, 多数決)

**設計方針**: 各 seed の主要分類器は **per-depth 整数化 Gini 利得 多段階分類器** (`classify_gini_multidepth`)。
各深度 d で独立に Gini 利得最大の基準と閾値を選択し、DEPTH+1 深度の多数決で予測する。
7種 seed は decimation 値 [2,4,5,7,8,13,14] により構造的に異なる GOLD 系列を使用 (位相シフトではない)。

| seed | decimation | sep stump (%) | per-depth Gini (%) |
|------|------|------|------|
{seed_rows}
| **多数決 sep stump** | — | **{majority_acc}** | — |
| **多数決 per-depth Gini** | — | — | **{majority_md_acc}** |

## 根サンプル (GF(2) シンドローム) 統計

| ラベル | prototype XOR | syndrome (popcount) | 個別 syndrome 列 |
|--------|--------------|-------------------|----------------|
| pass | `{pass_root_bin}` | {pass_proto_syn} | {pass_syn_list} |
| fail | `{fail_root_bin}` | {fail_proto_syn} | {fail_syn_list} |

**prototype XOR Hamming 距離** (pass XOR xor fail XOR): **{proto_hamming}** bit

- prototype Hamming 距離 > 0 ⇒ pass/fail はコード空間で異なるコセットに属する
- syndrome 平均 (pass={pass_syn_mean}, fail={fail_syn_mean})

## 出力ファイル

| ファイル | 内容 |
|---------|------|
| `heatmap.png` | 深度×7基準ヒートマップ (★=最良分割セル, 青=低/赤=高) |
| `root_sample.png` | syndrome 分布 + 64-bit root diff pattern |
| `rf_accuracy.png` | 7-seed ランダムフォレスト精度棒グラフ |
"#,
        nf              = N_FILES,
        best_crit_name  = CRIT_LABELS[best_crit],
        pass_proto_syn  = pass_root.count_ones(),
        fail_proto_syn  = fail_root.count_ones(),
    )
}
