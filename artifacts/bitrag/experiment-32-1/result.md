# 実験No.32-1 実験結果

> **status: planned — 未実施**  
> 仮説・疑似コードは完成済み。Rust実装・実行後にこのファイルを更新する。

---

## 実行日時

（未定）

---

## 数値結果（予定）

| 指標 | 実測値 | 成功条件 | 判定 |
|------|--------|----------|------|
| 衝突率削減 (SEEDS=4 vs SEEDS=1) | — | ≥ 50% 低下 | 未実施 |
| Spearman 相関向上 | — | ≥ +0.01 | 未実施 |
| Precision@10 向上 | — | ≥ +1% | 未実施 |

---

## グラフ

（実装後に result.png を配置）

---

## 実装すべき内容

`pseudocode.txt` より:

```
const SEEDS: usize = 4;
const BITS: usize = 4096;
const BUCKET_BITS: usize = BITS / SEEDS / 16;  // = 64

fn nibble_hash_single(gram: &str, seed: u64) -> usize { ... }
fn encode_document(ngrams: &[&str]) -> [u64; 64] { ... }   // 4096bit = u64×64
fn jaccard_4096(a: &[u64; 64], b: &[u64; 64]) -> f64 { ... }
```

---

## 考察（実験後に記入）

---

## 判定（実験後に記入）

**棄却 / 棄却しない**  
→ 仮説.md の「判定」セクションを更新すること
