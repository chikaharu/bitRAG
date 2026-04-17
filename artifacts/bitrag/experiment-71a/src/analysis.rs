//! E71a 固有: 小型 Vocab/IDF + GOLD 識別力分析パイプ
//!
//! bitrag-core::Vocab とは IDF 計算式が微妙に異なる (n = n_docs vs vocab.df.len())
//! ため、ビット同値再現の都合でローカル実装を保持する。

use bitrag_core::gold_cycle::{circ_xcorr_f64, gold_encode_indices};
use std::collections::{BTreeSet, HashMap};

pub fn ngram_set(text: &str) -> BTreeSet<String> {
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

pub struct Vocab {
    pub terms:  Vec<String>,
    pub idx:    HashMap<String, usize>,
    pub idf_sq: Vec<f32>,
    pub nw:     usize,
}

impl Vocab {
    pub fn build(gram_lists: &[BTreeSet<String>], n_docs: usize) -> Self {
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
        Self { terms, idx, idf_sq, nw }
    }

    pub fn to_docbits(&self, grams: &BTreeSet<String>) -> Vec<u64> {
        let mut db = vec![0u64; self.nw];
        for g in grams {
            if let Some(&i) = self.idx.get(g) { db[i / 64] |= 1u64 << (i % 64); }
        }
        db
    }

    pub fn idf(&self, g: &str) -> f32 {
        self.idf_sq.get(*self.idx.get(g).unwrap_or(&usize::MAX))
            .copied().unwrap_or(0.0).sqrt()
    }
}

pub fn jaccard_idf(vocab: &Vocab, a: &BTreeSet<String>, b: &BTreeSet<String>) -> f64 {
    let inter: f64 = a.intersection(b).map(|g| vocab.idf(g) as f64).sum::<f64>().powi(2);
    let sa: f64 = a.iter().map(|g| vocab.idf(g) as f64).sum::<f64>().powi(2);
    let sb: f64 = b.iter().map(|g| vocab.idf(g) as f64).sum::<f64>().powi(2);
    let denom = sa + sb - inter;
    if denom < 1e-12 { 0.0 } else { inter / denom }
}

pub fn grams_to_indices(grams: &BTreeSet<String>, vocab: &Vocab) -> Vec<usize> {
    grams.iter().filter_map(|g| vocab.idx.get(g).copied()).collect()
}

/// GOLD 識別力分析の結果 (Step 3)
pub struct DiscriminationReport {
    pub gold_xcorr_tcd: Vec<f64>,
    pub gold_k_star: usize,
    pub gold_peak: f64,
    pub gold_sidelobe_max: f64,
    pub gold_snr: f64,
    pub idf_sim: f64,
    pub docbits_jaccard: f64,
    pub gold_rank_of_target: usize,
    pub idf_rank_of_target: usize,
    pub xcorr_impr_pct: f64,
}

/// type-check-defaults を対象に GOLD/IDF/DocBits の識別力を比較する。
pub fn discriminate_tcd(
    vocab: &Vocab,
    gram_lists: &[BTreeSet<String>],
    phi: &[usize],
    gold_g: &[i32],
    tcd_buggy_grams: &BTreeSet<String>,
    tcd_gold_grams: &BTreeSet<String>,
) -> DiscriminationReport {
    let d_buggy = gold_encode_indices(&grams_to_indices(tcd_buggy_grams, vocab), phi, gold_g);
    let d_gold  = gold_encode_indices(&grams_to_indices(tcd_gold_grams,  vocab), phi, gold_g);

    let gold_xcorr_tcd = circ_xcorr_f64(&d_buggy, &d_gold);
    let gold_k_star = gold_xcorr_tcd.iter().cloned().enumerate()
        .max_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal))
        .map(|(i, _)| i).unwrap_or(0);
    let gold_peak = gold_xcorr_tcd[gold_k_star];
    let gold_sidelobe_max = gold_xcorr_tcd.iter().cloned().enumerate()
        .filter(|&(k, _)| k != gold_k_star)
        .map(|(_, v)| v.abs()).fold(0.0f64, f64::max);
    let gold_snr = if gold_sidelobe_max > 1e-12 { gold_peak / gold_sidelobe_max } else { 0.0 };

    let idf_sim = jaccard_idf(vocab, tcd_buggy_grams, tcd_gold_grams);

    let db_buggy = vocab.to_docbits(tcd_buggy_grams);
    let db_gold  = vocab.to_docbits(tcd_gold_grams);
    let inter_pc: u32 = db_buggy.iter().zip(&db_gold).map(|(a, b)| (a & b).count_ones()).sum();
    let union_pc: u32 = db_buggy.iter().zip(&db_gold).map(|(a, b)| (a | b).count_ones()).sum();
    let docbits_jaccard = if union_pc == 0 { 0.0 } else { inter_pc as f64 / union_pc as f64 };

    let mut gold_rank_scores: Vec<f64> = gram_lists.iter().map(|gl| {
        let d_other = gold_encode_indices(&grams_to_indices(gl, vocab), phi, gold_g);
        let xc = circ_xcorr_f64(&d_buggy, &d_other);
        xc.iter().cloned().fold(f64::NEG_INFINITY, f64::max)
    }).collect();
    gold_rank_scores.sort_by(|a, b| b.partial_cmp(a).unwrap_or(std::cmp::Ordering::Equal));
    let gold_rank_of_target = gold_rank_scores.iter()
        .position(|&s| (s - gold_peak).abs() < 1e-6).unwrap_or(usize::MAX);

    let mut idf_rank_scores: Vec<f64> = gram_lists.iter().map(|gl| {
        jaccard_idf(vocab, tcd_buggy_grams, gl)
    }).collect();
    idf_rank_scores.sort_by(|a, b| b.partial_cmp(a).unwrap_or(std::cmp::Ordering::Equal));
    let idf_rank_of_target = idf_rank_scores.iter()
        .position(|&s| (s - idf_sim).abs() < 1e-12).unwrap_or(usize::MAX);

    let xcorr_impr_pct = if idf_rank_of_target == 0 {
        0.0
    } else {
        let idf_r = (idf_rank_of_target + 1) as f64;
        let gold_r = (gold_rank_of_target + 1) as f64;
        (idf_r - gold_r) / idf_r * 100.0
    };

    DiscriminationReport {
        gold_xcorr_tcd, gold_k_star, gold_peak, gold_sidelobe_max, gold_snr,
        idf_sim, docbits_jaccard, gold_rank_of_target, idf_rank_of_target,
        xcorr_impr_pct,
    }
}
