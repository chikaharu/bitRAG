/// 3レベル統合スコアリング
///
/// ```text
/// 局所 (local):   s_local[i] = popcount(A & D_i)       完全 gram 一致
/// 中距離 (shift): s_shift[i] = Σ_{k≥1} decay^k         語彙隣接近似一致
///                               · popcount(A & (D_i<<k))
/// 長距離 (global): s_global   = M_doc @ v               文書間伝播
///
/// score = w_l·s_local + w_s·s_shift + w_g·s_global
/// ```
///
/// 3つの解像度で同時に類似を捕捉する:
///   local  → 高精度・低再現  (完全一致のみ)
///   shift  → 中精度・中再現  (文字類似 gram)
///   global → 低精度・高再現  (意味的近傍伝播)
use crate::bitset::DocBits;
use crate::matrix::ppr;

/// 3レベルスコアの内訳
#[derive(Debug, Clone)]
pub struct LevelScores {
    /// 局所: IDF² 完全一致スコア (k=0 のみ)
    pub local: Vec<f32>,
    /// 中距離: k=1..max_shift の xcorr 合計
    pub shift: Vec<f32>,
    /// 長距離: PPR 伝播後スコア
    pub global: Vec<f32>,
}

impl LevelScores {
    /// 3レベルを線形結合して最終スコアを返す
    ///
    /// score[i] = w_l·local[i] + w_s·shift[i] + w_g·global[i]
    pub fn combine(&self, w_l: f32, w_s: f32, w_g: f32) -> Vec<f32> {
        (0..self.local.len()).map(|i| {
            w_l * self.local[i] + w_s * self.shift[i] + w_g * self.global[i]
        }).collect()
    }

    /// 各レベルを [0,1] に正規化してから結合
    pub fn combine_normalized(&self, w_l: f32, w_s: f32, w_g: f32) -> Vec<f32> {
        let norm = |v: &[f32]| -> Vec<f32> {
            let mx = v.iter().cloned().fold(0.0f32, f32::max);
            if mx < 1e-12 { vec![0.0; v.len()] }
            else { v.iter().map(|x| x / mx).collect() }
        };
        let l = norm(&self.local);
        let s = norm(&self.shift);
        let g = norm(&self.global);
        (0..l.len()).map(|i| w_l * l[i] + w_s * s[i] + w_g * g[i]).collect()
    }

    /// 各レベルの到達文書数 (スコア > threshold)
    pub fn reach(&self, threshold: f32) -> (usize, usize, usize) {
        let r = |v: &[f32]| v.iter().filter(|&&x| x > threshold).count();
        (r(&self.local), r(&self.shift), r(&self.global))
    }
}

/// クエリ bitset から3レベルスコアを計算する
///
/// # Arguments
/// * `query` - クエリ文書の DocBits
/// * `docs`  - コーパス文書の DocBits slice
/// * `idf_sq` - gram インデックス → idf(g)²
/// * `m_doc`  - 行正規化済み M_doc (PPR 用)
/// * `max_shift` - 中距離の最大シフト量 (1〜3 推奨)
/// * `decay`  - シフト減衰係数 (0.3〜0.5 推奨)
/// * `ppr_lambda` - PPR のテレポート確率
/// * `ppr_steps`  - PPR の反復回数
pub fn score_three_level(
    query: &DocBits,
    docs: &[DocBits],
    idf_sq: &[f32],
    m_doc: &[f32],
    max_shift: usize,
    decay: f32,
    ppr_lambda: f32,
    ppr_steps: usize,
) -> LevelScores {
    let n = docs.len();
    let nw = query.nw;

    // union (k=0) の IDF 総和 — 正規化分母
    let union_idf: Vec<f32> = docs.iter().map(|db| {
        let mut u = 0.0f32;
        for w in 0..nw {
            let base = w * 64;
            let mut bits = query.words[w] | db.words[w];
            while bits != 0 {
                let pos = bits.trailing_zeros() as usize;
                u += idf_sq[base + pos];
                bits &= bits - 1;
            }
        }
        u
    }).collect();

    // 局所スコア: s_local[i] = Σ_{g ∈ Q ∩ D_i} idf(g)²  /  union_idf[i]
    let local: Vec<f32> = docs.iter().enumerate().map(|(i, db)| {
        let mut inter = 0.0f32;
        for w in 0..nw {
            let base = w * 64;
            let mut bits = query.words[w] & db.words[w];
            while bits != 0 {
                let pos = bits.trailing_zeros() as usize;
                inter += idf_sq[base + pos];
                bits &= bits - 1;
            }
        }
        if union_idf[i] < 1e-9 { 0.0 } else { inter / union_idf[i] }
    }).collect();

    // 中距離スコア: k=1..max_shift の xcorr_idf 合計 (k=0 は局所に含む)
    let shift: Vec<f32> = if max_shift == 0 {
        vec![0.0; n]
    } else {
        docs.iter().enumerate().map(|(i, db)| {
            let mut score = 0.0f32;
            let mut wt = decay;  // k=1 から開始
            for k in 1..=max_shift {
                // B << k (左シフト) と B >> k (右シフト)
                let sl = db.shift_left(k);
                let sr = db.shift_right(k);
                let mut s = 0.0f32;
                for w in 0..nw {
                    let base = w * 64;
                    let mut bits_l = query.words[w] & sl[w];
                    while bits_l != 0 {
                        let pos = bits_l.trailing_zeros() as usize;
                        s += idf_sq[base + pos];
                        bits_l &= bits_l - 1;
                    }
                    let mut bits_r = query.words[w] & sr[w];
                    while bits_r != 0 {
                        let pos = bits_r.trailing_zeros() as usize;
                        s += idf_sq[base + pos];
                        bits_r &= bits_r - 1;
                    }
                }
                score += wt * s;
                wt *= decay;
            }
            if union_idf[i] < 1e-9 { 0.0 } else { score / union_idf[i] }
        }).collect()
    };

    // 長距離スコア: PPR(v₀=local, M_doc)
    let global = ppr(&local, m_doc, n, ppr_lambda, ppr_steps);

    LevelScores { local, shift, global }
}
