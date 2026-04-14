use std::collections::{BTreeSet, HashMap};
use crate::bitset::DocBits;

/// 語彙・df・IDF 重み・bins を保持する構造体
pub struct Vocab {
    /// ソート済み gram 一覧
    pub terms: Vec<String>,
    /// gram → インデックス
    pub idx: HashMap<String, usize>,
    /// gram → 文書頻度
    pub df: HashMap<String, usize>,
    /// gram インデックス → idf(g)²  (nw*64 長、未割り当ては 0)
    pub idf_sq: Vec<f32>,
    /// bitset 幅 (u64 ワード数)
    pub nw: usize,
    /// 量子化 IDF bin 数
    pub n_bins: usize,
    /// bin b の代表重み (bin midpoint²)
    pub bin_weights: Vec<f32>,
}

impl Vocab {
    /// gram_lists から語彙・df・idf_sq・bins を一括構築
    ///
    /// n_docs: コーパス文書数 (IDF の分母)
    /// n_bins: 量子化 bin 数 (0 なら bins を構築しない)
    pub fn build(
        gram_lists: &[BTreeSet<String>],
        n_docs: usize,
        n_bins: usize,
    ) -> Self {
        let mut df: HashMap<String, usize> = HashMap::new();
        for gl in gram_lists {
            for g in gl { *df.entry(g.clone()).or_default() += 1; }
        }
        let mut terms: Vec<String> = df.keys().cloned().collect();
        terms.sort();
        let idx: HashMap<String, usize> =
            terms.iter().enumerate().map(|(i, g)| (g.clone(), i)).collect();

        let nw = (terms.len() + 63) / 64;
        let vocab_sz = nw * 64;

        let mut idf_sq = vec![0.0f32; vocab_sz];
        for (g, &d) in &df {
            let idf = ((n_docs as f32 + 1.0) / (d as f32 + 1.0)).ln() + 1.0;
            if let Some(&i) = idx.get(g) { idf_sq[i] = idf * idf; }
        }

        let idf_max = idf_sq.iter().cloned().fold(0.0f32, f32::max).sqrt();
        let bin_width = if n_bins > 0 { idf_max / n_bins as f32 } else { 1.0 };
        let bin_weights: Vec<f32> = (0..n_bins)
            .map(|b| { let mid = (b as f32 + 0.5) * bin_width; mid * mid })
            .collect();

        Self { terms, idx, df, idf_sq, nw, n_bins, bin_weights }
    }

    /// 文書 gram_set から DocBits を作成する
    pub fn to_docbits(&self, grams: &BTreeSet<String>) -> DocBits {
        let mut db = DocBits::new(self.nw);
        for g in grams {
            if let Some(&i) = self.idx.get(g) { db.set(i); }
        }
        db
    }

    /// 文書 gram_set から bins 分解を作成する
    ///
    /// 戻り値: bin_bits[b] = Vec<u64> (長さ nw)
    pub fn to_bins(&self, grams: &BTreeSet<String>) -> Vec<Vec<u64>> {
        let mut bins: Vec<Vec<u64>> = vec![vec![0u64; self.nw]; self.n_bins.max(1)];
        let bin_width = if self.n_bins > 0 {
            self.idf_sq.iter().cloned().fold(0.0f32, f32::max).sqrt() / self.n_bins as f32
        } else { 1.0 };
        for g in grams {
            if let Some(&i) = self.idx.get(g) {
                let idf_v = self.idf_sq[i].sqrt();
                let b = ((idf_v / bin_width) as usize).min(self.n_bins.saturating_sub(1));
                bins[b][i / 64] |= 1u64 << (i % 64);
            }
        }
        bins
    }

    /// idf(g) を返す (未登録語は 0)
    pub fn idf(&self, g: &str) -> f32 {
        self.df.get(g).map(|&d| {
            let n = self.df.len(); // 近似; 呼び出し側で n_docs を渡す方が正確
            ((n as f32 + 1.0) / (d as f32 + 1.0)).ln() + 1.0
        }).unwrap_or(0.0)
    }
}
