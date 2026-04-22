// E200 eval.rs — Recall@k, MRR, Self-leak rate
// 公理 A0: f32/f64 禁止。比率は分子 u64 / 分母 u64 で出力時に表記する。

use crate::retrieval::Hit;

#[derive(Clone, Debug, Default)]
pub struct ConditionStats {
    pub n_queries: u64,
    pub recall_at_1: u64,
    pub recall_at_5: u64,
    pub recall_at_10: u64,
    pub recall_at_50: u64,
    /// MRR を整数で扱うため scale=1_000_000 倍した和を保持。
    pub mrr_sum_x1m: u64,
    /// top-1 が query 自身 (sample_id 一致 & DocKind=Buggy) の件数
    pub self_leak_buggy: u64,
    /// top-1 が gold (sample_id 一致 & DocKind=Fixed) の件数
    pub top1_is_gold: u64,
    /// ハミング距離 top-1 の和 (平均は出力時に分母 n_queries で割る)
    pub hamming_top1_sum: u64,
}

impl ConditionStats {
    pub fn new() -> Self {
        Self::default()
    }

    /// 1 クエリ分を集計。gold = (sample_id, kind=Fixed) と一致するヒットを「正解」とみなす。
    pub fn update(&mut self, query_sample_id: &str, top: &[Hit]) {
        self.n_queries += 1;

        // top-1 関連
        if let Some(h) = top.first() {
            self.hamming_top1_sum = self.hamming_top1_sum.wrapping_add(h.distance as u64);
            if h.sample_id == query_sample_id {
                // 自己一致 (buggy or fixed)
                // DocKind 情報は Hit に持たせていないため、id 末尾で判定
                if h.doc_id.ends_with("#buggy") {
                    self.self_leak_buggy += 1;
                } else if h.doc_id.ends_with("#fixed") {
                    self.top1_is_gold += 1;
                }
            }
        }

        // Recall@k: gold = "<sid>#fixed" が top-k 内に存在
        let gold_id = format!("{}#fixed", query_sample_id);
        let mut rank: Option<usize> = None;
        for (i, h) in top.iter().enumerate() {
            if h.doc_id == gold_id {
                rank = Some(i + 1);
                break;
            }
        }
        if let Some(r) = rank {
            if r <= 1 {
                self.recall_at_1 += 1;
            }
            if r <= 5 {
                self.recall_at_5 += 1;
            }
            if r <= 10 {
                self.recall_at_10 += 1;
            }
            if r <= 50 {
                self.recall_at_50 += 1;
            }
            // MRR: 1/r を 1e6 倍して整数加算
            let inv_x1m: u64 = 1_000_000u64 / (r as u64);
            self.mrr_sum_x1m = self.mrr_sum_x1m.wrapping_add(inv_x1m);
        }
    }

    /// 集計結果を TSV 1 行に整形 (label \t metric=value ...)
    pub fn to_tsv(&self, label: &str) -> String {
        let n = self.n_queries.max(1);
        format!(
            "{label}\tN={n}\tR@1={r1}/{n}\tR@5={r5}/{n}\tR@10={r10}/{n}\tR@50={r50}/{n}\tMRR_x1m_sum={mrr}\tself_leak_buggy={slb}\ttop1_is_gold={t1g}\thamming_top1_avg≈{h1}",
            label = label,
            n = self.n_queries,
            r1 = self.recall_at_1,
            r5 = self.recall_at_5,
            r10 = self.recall_at_10,
            r50 = self.recall_at_50,
            mrr = self.mrr_sum_x1m,
            slb = self.self_leak_buggy,
            t1g = self.top1_is_gold,
            h1 = self.hamming_top1_sum / n,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn h(id: &str, sid: &str, dist: u32) -> Hit {
        Hit { doc_id: id.to_string(), sample_id: sid.to_string(), distance: dist }
    }

    #[test]
    fn recall_when_gold_top1() {
        let mut s = ConditionStats::new();
        let top = vec![h("a#fixed", "a", 0), h("b#fixed", "b", 5)];
        s.update("a", &top);
        assert_eq!(s.recall_at_1, 1);
        assert_eq!(s.recall_at_5, 1);
        assert_eq!(s.top1_is_gold, 1);
        assert_eq!(s.mrr_sum_x1m, 1_000_000);
    }

    #[test]
    fn no_recall_when_gold_absent() {
        let mut s = ConditionStats::new();
        let top = vec![h("b#fixed", "b", 1)];
        s.update("a", &top);
        assert_eq!(s.recall_at_1, 0);
        assert_eq!(s.recall_at_50, 0);
        assert_eq!(s.mrr_sum_x1m, 0);
    }

    #[test]
    fn self_leak_buggy_counted() {
        let mut s = ConditionStats::new();
        let top = vec![h("a#buggy", "a", 0)];
        s.update("a", &top);
        assert_eq!(s.self_leak_buggy, 1);
        assert_eq!(s.top1_is_gold, 0);
    }
}
