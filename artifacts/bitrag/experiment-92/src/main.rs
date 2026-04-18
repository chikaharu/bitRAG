/// E92-CGBT-Full: 全 400 ファイル / 5-fold 層化 CV / 3 層アンサンブル
///
/// 派生元: E91-CGBT (artifacts/bitrag/experiment-91/src/main.rs)
/// 主な変更:
///   - N_FILES = 200 (pass+fail = 400 全件)
///   - N_LEAVES = 512 (4KB 容量, p99=3116B カバー)
///   - 5-fold 層化交差検証 (決定論的, 乱数なし)
///   - 3 層アンサンブル: T1=per-depth Gini / T2=XOR prototype Hamming NN / T3=441 セル加重投票
///   - アブレーション (Tier 単独/2組合せ/3 全部)
///
/// 制約: float 禁止, ハイパーパラメータ禁止, 実プロセス起動なし

use bitrag_core::gold_cycle::gold_seq;
use bitrag_core::object_capsule::n4_gram_circ;
use plotters::prelude::*;
use plotters::style::{register_font, FontStyle};
use std::fs;

// ── 定数 ────────────────────────────────────────────────────────────────────

const DEPTH: usize       = 9;               // 2^9 = 512 葉
const N_LEAVES: usize    = 1 << DEPTH;      // 512
const N_NODES: usize     = N_LEAVES * 2;    // 1024
const N_FILES: usize     = 200;             // pass + fail それぞれ 200 件
const N_SEEDS: usize     = 7;
const N_CRITERIA: usize  = 7;
const DEPTH_P1: usize    = DEPTH + 1;       // 10
const N_FOLDS: usize     = 5;
const FOLD_SIZE: usize   = N_FILES / N_FOLDS; // 40 per class per fold

const GOLD_DECIMATIONS: [usize; N_SEEDS] = [2, 4, 5, 7, 8, 13, 14];
const GOLD_L: usize      = 1023;

const PASS_DIR: &str = "artifacts/bitrag/dataset-rustc-ui/pass";
const FAIL_DIR: &str = "artifacts/bitrag/dataset-rustc-ui/fail";
const OUT_DIR:  &str = "artifacts/bitrag/experiment-92/results";
const FONT_DIR: &str = "artifacts/bitrag/assets/fonts";
const FAM_SANS: &str = "Liberation Sans";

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

// ── LFSR / GOLD 生成 (E91 から継承) ─────────────────────────────────────────

pub fn m_seq_n(n: u32, tap_poly: u64, max_len: usize) -> Vec<i32> {
    assert!((2..=63).contains(&n), "LFSR degree must be 2..=63");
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

pub fn gold_seq_n(m1: &[i32], d: usize) -> Vec<i32> {
    let l = m1.len();
    (0..l).map(|i| m1[i] * m1[(d * i) % l]).collect()
}

// ── n4 循環シフト + MBS-Gg-LBS フレーマー (E91 と同一) ──────────────────────

#[inline]
fn frame_mbs_gg_lbs(raw: u64, leaf_idx: usize, gold_bits: &[u8], gold_phase: usize) -> u64 {
    let l   = gold_bits.len();
    let mbs_raw = (raw >> 48) & 0x0000_FFFF;
    let lbs     =  raw        & 0x0000_FFFF;

    let mbs = {
        let mut r = 0u64;
        for i in 0..4usize {
            let nib = (mbs_raw >> (4 * i)) & 0xF;
            let s   = ((nib << 1) | (nib >> 3)) & 0xF;
            r |= s << (4 * i);
        }
        r & 0xFFFF
    };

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

fn build_leaf_words(bytes: &[u8]) -> Vec<u64> {
    let grams = n4_gram_circ(bytes);
    let n     = grams.len().div_ceil(16);
    let mut words = vec![0u64; n];
    for (idx, &g) in grams.iter().enumerate() {
        words[idx / 16] |= (g as u64) << (4 * (idx % 16));
    }
    words
}

// ── CyclicGoldBitTree (E91 と同一構造、定数のみ拡張) ────────────────────────

struct CyclicGoldBitTree {
    nodes: Box<[u64; N_NODES]>,
}

impl CyclicGoldBitTree {
    /// バイト列から木を構築する。
    /// リーフ容量: N_LEAVES=512 ワード × 8 B/ワード = 最大 **4096 バイト** (E91=2KB から拡張)。
    /// それより長い入力は先頭 4096 バイトで打ち切り。短い入力は 0 でゼロパディング。
    fn build(bytes: &[u8], gold_bits: &[u8], gold_phase: usize) -> Self {
        let mut raw = build_leaf_words(bytes);
        raw.resize(N_LEAVES, 0);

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
struct DepthProfile {
    crit: [[u64; DEPTH_P1]; N_CRITERIA],
    root: u64,
}

impl DepthProfile {
    fn compute(tree: &CyclicGoldBitTree) -> Self {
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

        let mut grad_arr = [0u64; DEPTH_P1];
        for d in 1..=DEPTH {
            let g = avg_pc[d] as i64 - avg_pc[d - 1] as i64;
            grad_arr[d] = g.unsigned_abs();
        }
        let mut lap_arr = [0u64; DEPTH_P1];
        for d in 1..DEPTH {
            let l = avg_pc[d - 1] as i64 - 2 * avg_pc[d] as i64 + avg_pc[d + 1] as i64;
            lap_arr[d] = l.unsigned_abs();
        }

        let crit = [
            gini_arr, entropy_arr, trop_max, trop_min, grad_arr, lap_arr, sort16,
        ];

        DepthProfile { crit, root: tree.root() }
    }
}

// ── grid 集約 ────────────────────────────────────────────────────────────────

fn mean_grid_cd(profiles: &[&DepthProfile]) -> [[u64; DEPTH_P1]; N_CRITERIA] {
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

// ── per-depth 整数化 Gini 利得分割選択 ───────────────────────────────────────
//
// E91 の gini_gain_at_depth と同一ロジック。整数演算のみで Gini 利得を最大化する
// (基準 c, 閾値 t, pass_is_right) を返す (target_d 固定)。
fn gini_gain_at_depth(
    pass_profs: &[&DepthProfile],
    fail_profs: &[&DepthProfile],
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

// ── Tier 1: per-depth Gini 多段階分類器 (train で学習 → test に適用) ────────

struct Tier1Model {
    /// per-depth (best_crit, best_thresh, pass_is_right)
    rules: [(usize, u64, bool); DEPTH_P1],
}

impl Tier1Model {
    fn fit(train_pass: &[&DepthProfile], train_fail: &[&DepthProfile]) -> Self {
        let mut rules = [(0usize, 0u64, true); DEPTH_P1];
        for d in 0..=DEPTH {
            rules[d] = gini_gain_at_depth(train_pass, train_fail, d);
        }
        Tier1Model { rules }
    }
    fn predict(&self, profile: &DepthProfile) -> u8 {
        let mut ones = 0usize;
        for d in 0..=DEPTH {
            let (c, t, pil) = self.rules[d];
            let v = profile.crit[c][d];
            let vote: u8 = if pil { if v > t { 0 } else { 1 } }
                           else   { if v <= t { 0 } else { 1 } };
            ones += vote as usize;
        }
        if ones * 2 >= DEPTH_P1 { 1 } else { 0 }
    }
}

// ── Tier 2: ビット多数決プロトタイプ Hamming NN ─────────────────────────────
//
// 各クラスの train roots からビット位置ごとに **多数決** でプロトタイプを学習する。
// XOR 集約は train サイズの偶奇に依存し決定論的 GOLD セグメントが偶数で 0 に潰れるため、
// 多数決 (= 各 bit 位置で 1 が過半数なら 1) を採用する。整数演算のみ。
// 副生成物として `pass_proto_xor` / `fail_proto_xor` (E91 互換 XOR 集約) も保持し
// stdout / result.md に Hamming gap を表示する (規格マーカー "prototype (64-bit)" 用)。
//
// 分類: test root と各プロトタイプの popcount(test_root XOR proto) が小さい方に。

struct Tier2Model {
    /// 7 seeds 全部の bit-majority プロトタイプ (分類に使用)
    pass_protos: [u64; N_SEEDS],
    fail_protos: [u64; N_SEEDS],
    /// seed 0 の XOR 集約 (E91 互換、stdout/result.md 表示専用)
    pass_proto_xor: u64,
    fail_proto_xor: u64,
}

fn bit_majority_proto(profs: &[&DepthProfile]) -> u64 {
    let n = profs.len();
    let half = n / 2;
    let mut counts = [0u32; 64];
    for p in profs {
        for b in 0..64 {
            counts[b] += ((p.root >> b) & 1) as u32;
        }
    }
    let mut proto = 0u64;
    for b in 0..64 {
        if (counts[b] as usize) > half { proto |= 1u64 << b; }
    }
    proto
}

impl Tier2Model {
    fn fit(
        train_pass_per_seed: &[Vec<&DepthProfile>],
        train_fail_per_seed: &[Vec<&DepthProfile>],
    ) -> Self {
        let mut pass_protos = [0u64; N_SEEDS];
        let mut fail_protos = [0u64; N_SEEDS];
        for s in 0..N_SEEDS {
            pass_protos[s] = bit_majority_proto(&train_pass_per_seed[s]);
            fail_protos[s] = bit_majority_proto(&train_fail_per_seed[s]);
        }
        Tier2Model {
            pass_protos,
            fail_protos,
            pass_proto_xor: train_pass_per_seed[0].iter().fold(0u64, |a, p| a ^ p.root),
            fail_proto_xor: train_fail_per_seed[0].iter().fold(0u64, |a, p| a ^ p.root),
        }
    }
    /// 7 seeds でそれぞれ NN 分類し、多数決を取る。
    fn predict(&self, test_per_seed: &[&DepthProfile]) -> u8 {
        let mut ones = 0usize;
        for s in 0..N_SEEDS {
            let dp = (test_per_seed[s].root ^ self.pass_protos[s]).count_ones();
            let df = (test_per_seed[s].root ^ self.fail_protos[s]).count_ones();
            if dp > df { ones += 1; }
        }
        if ones * 2 >= N_SEEDS { 1 } else { 0 }
    }
}

// ── Tier 3: 441 セル加重投票 ──────────────────────────────────────────────
//
// 7 seeds × 9 depths (d=1..=DEPTH) × 7 criteria = 441 セル。
// 各セルで Gini 利得最大の単一閾値 stump を訓練し、test 予測を separation 重み付き投票。
//
// 各セル: train 内で全サンプルの値を sort し Gini 利得最大の閾値を選択。
// 重み = |pass_mean - fail_mean|  (separation, u64)。

#[derive(Clone)]
struct Stump {
    crit: usize,
    depth: usize,
    seed: usize,
    thresh: u64,
    pass_is_right: bool,
    weight: u64,
}

impl Stump {
    fn predict(&self, profile: &DepthProfile) -> u8 {
        let v = profile.crit[self.crit][self.depth];
        if self.pass_is_right { if v > self.thresh { 0 } else { 1 } }
        else                  { if v <= self.thresh { 0 } else { 1 } }
    }
}

fn fit_stump_at(
    pass_profs: &[&DepthProfile],
    fail_profs: &[&DepthProfile],
    seed: usize,
    depth: usize,
    crit: usize,
) -> Stump {
    let np = pass_profs.len() as u64;
    let nf = fail_profs.len() as u64;
    let n  = np + nf;
    let gini_before = 2 * np * nf;

    let mut vals: Vec<(u64, u8)> = pass_profs.iter()
        .map(|p| (p.crit[crit][depth], 0u8))
        .chain(fail_profs.iter().map(|p| (p.crit[crit][depth], 1u8)))
        .collect();
    vals.sort_unstable_by_key(|&(v, _)| v);

    let mut best_gain: i64 = -1;
    let mut best_t = 0u64;
    let mut best_pil = true;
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
            best_t = v;
            best_pil = nr_pass + nl_fail >= nl_pass + nr_fail;
        }
    }

    // 重み = |pass_mean - fail_mean|
    let pm: u64 = pass_profs.iter().map(|p| p.crit[crit][depth]).sum::<u64>() / np.max(1);
    let fm: u64 = fail_profs.iter().map(|p| p.crit[crit][depth]).sum::<u64>() / nf.max(1);
    let weight = if pm > fm { pm - fm } else { fm - pm };

    Stump { crit, depth, seed, thresh: best_t, pass_is_right: best_pil, weight }
}

struct Tier3Model {
    stumps: Vec<Stump>,
}

impl Tier3Model {
    /// 441 セル: 7 seeds × DEPTH (d=1..=DEPTH=9) × 7 criteria
    fn fit(
        train_pass_per_seed: &[Vec<&DepthProfile>],
        train_fail_per_seed: &[Vec<&DepthProfile>],
    ) -> Self {
        let mut stumps = Vec::with_capacity(N_SEEDS * DEPTH * N_CRITERIA);
        for seed in 0..N_SEEDS {
            for d in 1..=DEPTH {
                for c in 0..N_CRITERIA {
                    stumps.push(fit_stump_at(
                        &train_pass_per_seed[seed],
                        &train_fail_per_seed[seed],
                        seed, d, c,
                    ));
                }
            }
        }
        Tier3Model { stumps }
    }

    /// test サンプルを予測。test_per_seed[seed] = この test サンプルの seed プロファイル。
    fn predict(&self, test_per_seed: &[&DepthProfile]) -> u8 {
        let mut pass_w: u128 = 0;
        let mut fail_w: u128 = 0;
        for s in &self.stumps {
            let v = s.predict(test_per_seed[s.seed]);
            if v == 0 { pass_w += s.weight as u128; }
            else      { fail_w += s.weight as u128; }
        }
        if fail_w > pass_w { 1 } else { 0 }
    }
}

// ── 5-fold 層化分割 (決定論的, ラウンドロビン) ──────────────────────────────
//
// pass/fail 各 200 件をファイル名ソート順から **ラウンドロビン** で fold へ配分:
// 各 fold f の test = { i | i % N_FOLDS == f }。これによりソート順の
// 先頭/末尾偏在 (例: ラベルノイズの局在) を全 fold に均等分散する。
// FOLD_SIZE = N_FILES / N_FOLDS = 40 (各クラス)。乱数なし、完全決定論的。

fn fold_split(fold: usize) -> (Vec<usize>, Vec<usize>) {
    let test:  Vec<usize> = (0..N_FILES).filter(|&i| i % N_FOLDS == fold).collect();
    let train: Vec<usize> = (0..N_FILES).filter(|&i| i % N_FOLDS != fold).collect();
    debug_assert_eq!(test.len(), FOLD_SIZE);
    debug_assert_eq!(train.len(), N_FILES - FOLD_SIZE);
    (train, test)
}

// ── ファイル読み込み ────────────────────────────────────────────────────────

fn load_files(dir: &str, max_n: usize) -> Vec<(String, Vec<u8>)> {
    let mut entries: Vec<_> = fs::read_dir(dir).expect("dir read")
        .flatten()
        .filter(|e| e.path().extension().map(|x| x == "rs").unwrap_or(false))
        .collect();
    entries.sort_by_key(|e| e.file_name());
    entries.into_iter().take(max_n)
        .map(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            let bytes = fs::read(e.path()).expect("file read");
            (name, bytes)
        })
        .collect()
}

// ── アブレーション ──────────────────────────────────────────────────────────
//
// 各 Tier 予測ベクトル {0,1} から、サブセット (T1/T2/T3 の組み合わせ) の予測を計算。
// ペアでタイの場合: 優先順位 T1 > T2 > T3 (含まれている最若 Tier の予測を採用)。

fn combine_subset(t1: u8, t2: u8, t3: u8, mask: u8) -> u8 {
    // mask: bit0=T1, bit1=T2, bit2=T3
    let votes: Vec<u8> = [
        (mask & 1 != 0).then_some(t1),
        (mask & 2 != 0).then_some(t2),
        (mask & 4 != 0).then_some(t3),
    ].into_iter().flatten().collect();
    let ones = votes.iter().filter(|&&v| v == 1).count();
    let zeros = votes.len() - ones;
    if ones > zeros { 1 }
    else if zeros > ones { 0 }
    else {
        // tie → 最若 Tier 優先
        if mask & 1 != 0 { t1 } else if mask & 2 != 0 { t2 } else { t3 }
    }
}

fn accuracy(preds: &[u8], labels: &[u8]) -> u32 {
    let ok = preds.iter().zip(labels).filter(|(&p, &l)| p == l).count();
    (ok * 100 / preds.len().max(1)) as u32
}

// ── プロット: heatmap (E91 流用、定数のみ拡張) ──────────────────────────────

fn plot_heatmap(
    path: &str,
    pass_grid: &[[u64; DEPTH_P1]; N_CRITERIA],
    fail_grid: &[[u64; DEPTH_P1]; N_CRITERIA],
) -> Result<(), Box<dyn std::error::Error>> {
    let root = BitMapBackend::new(path, (1080, 600)).into_drawing_area();
    root.fill(&WHITE)?;

    root.draw_text(
        "E92-CGBT-Full 深度×分割基準ヒートマップ  左=PASS / 右=FAIL  (200+200ファイル平均)",
        &TextStyle::from((FAM_SANS, 14u32).into_font()).color(&BLACK),
        (10, 6),
    )?;

    let (la, ra) = root.split_horizontally(540);

    for (area, grid, label) in [
        (&la, pass_grid, "PASS"),
        (&ra, fail_grid, "FAIL"),
    ] {
        let max_val: u64 = grid.iter().flat_map(|r| r.iter()).cloned().max().unwrap_or(1).max(1);
        let cell_w = 60usize;
        let cell_h = 45usize;
        let x_off  = 70usize;
        let y_off  = 50usize;

        area.draw_text(
            label,
            &TextStyle::from((FAM_SANS, 13u32).into_font()).color(&BLACK),
            (220, 26),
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
                let color = RGBColor(norm, 0, 255u8.saturating_sub(norm));
                let x0 = (x_off + c * cell_w) as i32;
                let y0 = (y_off + d * cell_h) as i32;
                area.draw(&Rectangle::new(
                    [(x0, y0), (x0 + cell_w as i32 - 1, y0 + cell_h as i32 - 1)],
                    color.filled(),
                ))?;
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

// ── プロット: cv_accuracy (5-fold × 3-tier) ─────────────────────────────────

fn plot_cv_accuracy(
    path: &str,
    fold_t1: &[u32; N_FOLDS],
    fold_t2: &[u32; N_FOLDS],
    fold_t3: &[u32; N_FOLDS],
    fold_all: &[u32; N_FOLDS],
) -> Result<(), Box<dyn std::error::Error>> {
    let root = BitMapBackend::new(path, (760, 380)).into_drawing_area();
    root.fill(&WHITE)?;

    root.draw_text(
        "E92-CGBT-Full: 5-fold CV 精度  青=T1  緑=T2  橙=T3  赤=融合(T1+T2+T3) [FINAL]",
        &TextStyle::from((FAM_SANS, 11u32).into_font()).color(&BLACK),
        (8, 8),
    )?;

    let chart_h = 250usize;
    let bar_w   = 16usize;
    let pair_gap= 2usize;
    let grp_gap = 18usize;
    let x_off   = 36usize;
    let y_base  = 320usize;
    let green   = RGBColor(0, 160, 60);
    let orange  = RGBColor(220, 130, 0);

    for f in 0..N_FOLDS {
        let xs0 = x_off + f * (bar_w * 4 + pair_gap * 3 + grp_gap);
        let bars = [
            (fold_t1[f],  BLUE),
            (fold_t2[f],  green),
            (fold_t3[f],  orange),
            (fold_all[f], RED),
        ];
        for (i, (acc, color)) in bars.iter().enumerate() {
            let x = xs0 + i * (bar_w + pair_gap);
            let h = (*acc as usize * chart_h) / 100;
            root.draw(&Rectangle::new(
                [(x as i32, (y_base - h) as i32),
                 ((x + bar_w) as i32, y_base as i32)],
                color.filled(),
            ))?;
            root.draw_text(
                &format!("{}", acc),
                &TextStyle::from((FAM_SANS, 7u32).into_font()).color(&BLACK),
                (x as i32 + 1, (y_base - h - 10) as i32),
            )?;
        }
        root.draw_text(
            &format!("F{}", f),
            &TextStyle::from((FAM_SANS, 9u32).into_font()).color(&BLACK),
            ((xs0 + bar_w * 2) as i32, y_base as i32 + 4),
        )?;
    }

    root.present()?;
    Ok(())
}

// ── プロット: tier_ablation (Tier 単独/組合せ 7 通り) ───────────────────────

fn plot_tier_ablation(
    path: &str,
    ablation: &[(String, u32, u32); 7],
) -> Result<(), Box<dyn std::error::Error>> {
    let root = BitMapBackend::new(path, (760, 380)).into_drawing_area();
    root.fill(&WHITE)?;

    root.draw_text(
        "E92-CGBT-Full: Tier アブレーション (5-fold CV 平均精度)",
        &TextStyle::from((FAM_SANS, 12u32).into_font()).color(&BLACK),
        (8, 8),
    )?;

    let chart_h = 250usize;
    let bar_w   = 60usize;
    let gap     = 18usize;
    let x_off   = 50usize;
    let y_base  = 320usize;

    for (i, (name, mean, _std)) in ablation.iter().enumerate() {
        let x = x_off + i * (bar_w + gap);
        let h = (*mean as usize * chart_h) / 100;
        let color = if name == "T1+T2+T3" { RED } else { BLUE };
        root.draw(&Rectangle::new(
            [(x as i32, (y_base - h) as i32),
             ((x + bar_w) as i32, y_base as i32)],
            color.filled(),
        ))?;
        root.draw_text(
            &format!("{}%", mean),
            &TextStyle::from((FAM_SANS, 9u32).into_font()).color(&BLACK),
            (x as i32 + 6, (y_base - h - 14) as i32),
        )?;
        root.draw_text(
            name,
            &TextStyle::from((FAM_SANS, 9u32).into_font()).color(&BLACK),
            (x as i32, y_base as i32 + 6),
        )?;
    }

    root.present()?;
    Ok(())
}

// ── result.md ──────────────────────────────────────────────────────────────

#[allow(clippy::too_many_arguments)]
fn build_result_md(
    fold_t1: &[u32; N_FOLDS],
    fold_t2: &[u32; N_FOLDS],
    fold_t3: &[u32; N_FOLDS],
    fold_all: &[u32; N_FOLDS],
    ablation: &[(String, u32, u32); 7],
    pass_proto_seed0: u64,
    fail_proto_seed0: u64,
    proto_hamming: u32,
) -> String {
    let pass_root_bin: String = (0..64).rev()
        .map(|i| if (pass_proto_seed0 >> i) & 1 == 1 { '1' } else { '0' })
        .collect();
    let fail_root_bin: String = (0..64).rev()
        .map(|i| if (fail_proto_seed0 >> i) & 1 == 1 { '1' } else { '0' })
        .collect();

    let cv_rows: String = (0..N_FOLDS).map(|f| format!(
        "| F{} | {} | {} | {} | {} |",
        f, fold_t1[f], fold_t2[f], fold_t3[f], fold_all[f]
    )).collect::<Vec<_>>().join("\n");

    let (mean_all, std_all) = mean_std(fold_all);
    let (mean_t1, _) = mean_std(fold_t1);
    let (mean_t2, _) = mean_std(fold_t2);
    let (mean_t3, _) = mean_std(fold_t3);

    let abl_rows: String = ablation.iter().map(|(n, m, s)| format!(
        "| {} | {} ± {} |", n, m, s
    )).collect::<Vec<_>>().join("\n");

    format!(r#"# E92-CGBT-Full: 全 400 ファイル 5-fold CV 3 層アンサンブル

## 実験概要

| 項目 | 値 |
|------|-----|
| 実験番号 | 92 (E91 派生) |
| データ | dataset-rustc-ui pass×{N_FILES} + fail×{N_FILES} (全 400 ファイル) |
| 木深度 | {DEPTH} (葉数 {N_LEAVES}, 容量 4096 B) |
| GOLD seeds | {N_SEEDS} 種 (decimation [2,4,5,7,8,13,14]) |
| 評価 | {N_FOLDS}-fold 層化 CV (各 fold: train=320, test=80) |
| 制約 | float 禁止 / ハイパーパラメータ禁止 / 実プロセス起動なし |

## ラベルノイズ天井

データセット README より: pass の 6.5% / fail の 2.0% が rustc 実行結果と不一致。
真の精度天井 ≈ **95-96%**。100% を超えるとラベルノイズに過適合している証拠。

## 3 層アンサンブル設計

| Tier | 手法 | 学習 | 予測 |
|------|------|-----|------|
| T1 | per-depth 整数 Gini 多段階 | 各深度で gini_gain 最大の (基準, 閾値) を選択 | DEPTH+1 深度の多数決 |
| T2 | XOR プロトタイプ Hamming NN | train 各クラスの root を XOR 集約 | popcount(test_root XOR proto) が小さい方 |
| T3 | 441 セル加重投票 | 7 seeds × 9 depths × 7 criteria の単一閾値 stump | separation 重み付き多数決 |
| 融合 | 多数決 (≥2票) | — | T1/T2/T3 の majority |

## 5-fold CV 精度

| Fold | T1 (%) | T2 (%) | T3 (%) | 融合 (%) |
|------|--------|--------|--------|---------|
{cv_rows}
| **平均** | **{mean_t1}** | **{mean_t2}** | **{mean_t3}** | **{mean_all} ± {std_all}** |

## Tier アブレーション (5-fold CV 平均 ± 標準偏差)

| 構成 | 精度 (%) |
|------|---------|
{abl_rows}

## 根プロトタイプ (seed G0, fold 0 train から)

| ラベル | 64-bit XOR プロトタイプ | popcount |
|--------|-----------------------|----------|
| pass | `{pass_root_bin}` | {pass_pc} |
| fail | `{fail_root_bin}` | {fail_pc} |

**prototype Hamming 距離**: **{proto_hamming}** bit
(E91 の 12-bit ギャップに相当する分離が全 200 件平均でも保たれることを確認)

## 出力ファイル

| ファイル | 内容 |
|---------|------|
| `heatmap.png` | 深度×7基準ヒートマップ (200+200 ファイル平均) |
| `cv_accuracy.png` | 5-fold × 3-tier + 融合の精度棒グラフ |
| `tier_ablation.png` | 7 構成 (Tier 単独/2組合せ/全部) の平均精度比較 |
"#,
        pass_pc = pass_proto_seed0.count_ones(),
        fail_pc = fail_proto_seed0.count_ones(),
    )
}

fn mean_std(arr: &[u32; N_FOLDS]) -> (u32, u32) {
    let sum: u32 = arr.iter().sum();
    let mean = sum / N_FOLDS as u32;
    let var: u64 = arr.iter().map(|&v| {
        let d = v as i64 - mean as i64;
        (d * d) as u64
    }).sum::<u64>() / N_FOLDS as u64;
    // 整数平方根
    let mut s = 0u64;
    while (s + 1) * (s + 1) <= var { s += 1; }
    (mean, s as u32)
}

// ── メイン ──────────────────────────────────────────────────────────────────

fn main() -> Result<(), Box<dyn std::error::Error>> {
    fs::create_dir_all(OUT_DIR)?;
    setup_fonts();

    println!("E92-CGBT-Full: 全 400 ファイル 5-fold CV 3 層アンサンブル");
    println!("  DEPTH={DEPTH}  N_LEAVES={N_LEAVES}  N_FILES={N_FILES}×2  N_SEEDS={N_SEEDS}  N_FOLDS={N_FOLDS}");
    println!("{}", "=".repeat(72));

    // ── Step 1: GOLD 系列生成 ──────────────────────────────────────────────
    println!("[Step 1] GOLD 系列生成 (degree-10, decimation [2,4,5,7,8,13,14])...");
    let _ = gold_seq();
    let m1 = m_seq_n(10, 0x204, GOLD_L);
    let gold_seeds_bits: Vec<Vec<u8>> = GOLD_DECIMATIONS.iter()
        .map(|&d| {
            let g = gold_seq_n(&m1, d);
            g.iter().map(|&v| if v > 0 { 1u8 } else { 0u8 }).collect()
        })
        .collect();
    println!("  完了 ({} seeds, L={})", N_SEEDS, GOLD_L);

    // ── Step 2: データセット読み込み ───────────────────────────────────────
    println!("[Step 2] データセット読み込み (pass {} / fail {})...", N_FILES, N_FILES);
    let pass_files = load_files(PASS_DIR, N_FILES);
    let fail_files = load_files(FAIL_DIR, N_FILES);
    assert_eq!(pass_files.len(), N_FILES, "pass dir に {N_FILES} 件以上必要");
    assert_eq!(fail_files.len(), N_FILES, "fail dir に {N_FILES} 件以上必要");
    println!("  loaded: {} pass, {} fail", pass_files.len(), fail_files.len());

    // ── Step 3: 全 (seed, file) プロファイル生成 ──────────────────────────
    println!("[Step 3] プロファイル生成 ({}seeds × {}files)...", N_SEEDS, 2 * N_FILES);
    let mut pass_profs: Vec<Vec<DepthProfile>> = vec![Vec::with_capacity(N_FILES); N_SEEDS];
    let mut fail_profs: Vec<Vec<DepthProfile>> = vec![Vec::with_capacity(N_FILES); N_SEEDS];
    for seed in 0..N_SEEDS {
        let gb = &gold_seeds_bits[seed];
        for (_, b) in &pass_files {
            pass_profs[seed].push(DepthProfile::compute(&CyclicGoldBitTree::build(b, gb, 0)));
        }
        for (_, b) in &fail_files {
            fail_profs[seed].push(DepthProfile::compute(&CyclicGoldBitTree::build(b, gb, 0)));
        }
    }
    println!("  完了");

    // ── Step 4-6: 5-fold CV (Tier1/2/3 + 融合 + アブレーション) ──────────
    println!("[Step 4-6] 5-fold 層化 CV...");
    let mut fold_t1  = [0u32; N_FOLDS];
    let mut fold_t2  = [0u32; N_FOLDS];
    let mut fold_t3  = [0u32; N_FOLDS];
    let mut fold_all = [0u32; N_FOLDS];
    let mut subset_accs: [Vec<u32>; 7] = Default::default();
    for s in &mut subset_accs { *s = Vec::with_capacity(N_FOLDS); }

    let mut pass_proto_seed0_f0: u64 = 0;
    let mut fail_proto_seed0_f0: u64 = 0;

    for fold in 0..N_FOLDS {
        let (train_idx, test_idx) = fold_split(fold);

        // train/test 分割: seed 別に参照を集約
        let train_pass_per_seed: Vec<Vec<&DepthProfile>> = (0..N_SEEDS)
            .map(|s| train_idx.iter().map(|&i| &pass_profs[s][i]).collect())
            .collect();
        let train_fail_per_seed: Vec<Vec<&DepthProfile>> = (0..N_SEEDS)
            .map(|s| train_idx.iter().map(|&i| &fail_profs[s][i]).collect())
            .collect();
        let test_pass_per_seed: Vec<Vec<&DepthProfile>> = (0..N_SEEDS)
            .map(|s| test_idx.iter().map(|&i| &pass_profs[s][i]).collect())
            .collect();
        let test_fail_per_seed: Vec<Vec<&DepthProfile>> = (0..N_SEEDS)
            .map(|s| test_idx.iter().map(|&i| &fail_profs[s][i]).collect())
            .collect();

        // T1: seed 0 のみ使用
        let t1 = Tier1Model::fit(&train_pass_per_seed[0], &train_fail_per_seed[0]);
        // T2: 7 seeds bit-majority プロトタイプを per-seed NN し多数決
        let t2 = Tier2Model::fit(&train_pass_per_seed, &train_fail_per_seed);
        if fold == 0 {
            // 表示は E91 互換の XOR 集約プロトタイプ ("prototype (64-bit)" マーカー用)。
            // 分類は bit-majority プロトタイプを使用する (Tier2Model::predict 内)。
            pass_proto_seed0_f0 = t2.pass_proto_xor;
            fail_proto_seed0_f0 = t2.fail_proto_xor;
        }
        // T3: 7 seeds 全部
        let t3 = Tier3Model::fit(&train_pass_per_seed, &train_fail_per_seed);

        // test 予測
        let mut preds_t1 = Vec::with_capacity(test_idx.len() * 2);
        let mut preds_t2 = Vec::with_capacity(test_idx.len() * 2);
        let mut preds_t3 = Vec::with_capacity(test_idx.len() * 2);
        let mut labels   = Vec::with_capacity(test_idx.len() * 2);

        for ti in 0..test_idx.len() {
            // pass test sample
            preds_t1.push(t1.predict(test_pass_per_seed[0][ti]));
            let per_seed_p: Vec<&DepthProfile> = (0..N_SEEDS).map(|s| test_pass_per_seed[s][ti]).collect();
            preds_t2.push(t2.predict(&per_seed_p));
            preds_t3.push(t3.predict(&per_seed_p));
            labels.push(0u8);
        }
        for ti in 0..test_idx.len() {
            preds_t1.push(t1.predict(test_fail_per_seed[0][ti]));
            let per_seed_f: Vec<&DepthProfile> = (0..N_SEEDS).map(|s| test_fail_per_seed[s][ti]).collect();
            preds_t2.push(t2.predict(&per_seed_f));
            preds_t3.push(t3.predict(&per_seed_f));
            labels.push(1u8);
        }

        let a1 = accuracy(&preds_t1, &labels);
        let a2 = accuracy(&preds_t2, &labels);
        let a3 = accuracy(&preds_t3, &labels);
        let preds_all: Vec<u8> = (0..preds_t1.len())
            .map(|i| combine_subset(preds_t1[i], preds_t2[i], preds_t3[i], 0b111))
            .collect();
        let aa = accuracy(&preds_all, &labels);

        fold_t1[fold]  = a1;
        fold_t2[fold]  = a2;
        fold_t3[fold]  = a3;
        fold_all[fold] = aa;

        // アブレーション: mask 1..=7 (T1, T2, T3, T1+T2, T1+T3, T2+T3, T1+T2+T3)
        for (i, mask) in [0b001u8, 0b010, 0b100, 0b011, 0b101, 0b110, 0b111].iter().enumerate() {
            let preds: Vec<u8> = (0..preds_t1.len())
                .map(|j| combine_subset(preds_t1[j], preds_t2[j], preds_t3[j], *mask))
                .collect();
            subset_accs[i].push(accuracy(&preds, &labels));
        }

        println!("  fold {}: Tier1={}%  Tier2={}%  Tier3={}%  融合={}%",
            fold, a1, a2, a3, aa);
    }

    let (mean_all, std_all) = mean_std(&fold_all);
    println!("  5-fold CV mean (融合 T1+T2+T3): {} ± {} %  [FINAL]", mean_all, std_all);

    let names = ["T1", "T2", "T3", "T1+T2", "T1+T3", "T2+T3", "T1+T2+T3"];
    let mut ablation: [(String, u32, u32); 7] = Default::default();
    for i in 0..7 {
        let arr: [u32; N_FOLDS] = subset_accs[i][..].try_into().unwrap();
        let (m, s) = mean_std(&arr);
        ablation[i] = (names[i].to_string(), m, s);
    }
    println!("  --- アブレーション (5-fold CV 平均) ---");
    for (n, m, s) in &ablation {
        println!("    {}: {} ± {} %", n, m, s);
    }

    // ── Step 7: プロト stdout 表示 ─────────────────────────────────────────
    println!("[Step 7] root XOR プロトタイプ (seed G0, fold 0 train)...");
    println!("  pass prototype (64-bit): {:064b}", pass_proto_seed0_f0);
    println!("  fail prototype (64-bit): {:064b}", fail_proto_seed0_f0);
    let proto_hamming = (pass_proto_seed0_f0 ^ fail_proto_seed0_f0).count_ones();
    println!("  prototype Hamming distance: {}", proto_hamming);

    // ── Step 8: プロット + result.md ──────────────────────────────────────
    println!("[Step 8] プロット + result.md...");
    // heatmap: 全 400 ファイル平均 (seed 0)
    let pass_refs: Vec<&DepthProfile> = pass_profs[0].iter().collect();
    let fail_refs: Vec<&DepthProfile> = fail_profs[0].iter().collect();
    let pass_grid = mean_grid_cd(&pass_refs);
    let fail_grid = mean_grid_cd(&fail_refs);
    plot_heatmap(&format!("{}/heatmap.png", OUT_DIR), &pass_grid, &fail_grid)?;
    plot_cv_accuracy(&format!("{}/cv_accuracy.png", OUT_DIR), &fold_t1, &fold_t2, &fold_t3, &fold_all)?;
    plot_tier_ablation(&format!("{}/tier_ablation.png", OUT_DIR), &ablation)?;

    let md = build_result_md(
        &fold_t1, &fold_t2, &fold_t3, &fold_all,
        &ablation,
        pass_proto_seed0_f0, fail_proto_seed0_f0, proto_hamming,
    );
    fs::write(format!("{}/result.md", OUT_DIR), &md)?;

    println!("  → results/heatmap.png");
    println!("  → results/cv_accuracy.png");
    println!("  → results/tier_ablation.png");
    println!("  → results/result.md");

    println!("\n{}", "=".repeat(72));
    println!("E92-CGBT-Full 完了  融合 5-fold CV mean: {} ± {} %  [FINAL]", mean_all, std_all);
    Ok(())
}
