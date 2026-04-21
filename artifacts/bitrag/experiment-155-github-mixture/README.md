# E155 対蹠除外 dyadic — GitHub Mixture コーパス (法律6 + Rust5)

E154 (K=8) で観測されたノイズメンバー (sw/2) を除外した K=7 dyadic ensemble で再評価する。

## 実験設定

| 項目 | 値 |
|------|-----|
| コーパス | 法律 6 文書 + GitHub Rust 5 リポジトリ (混合) |
| 総文字数 | 849,207 chars (法律 685,074 / Rust 164,133) |
| NSEG | 8 |
| K_OFFSETS | 7 (dyadic 対蹠除外: {0, sw/2^7, sw/2^6, sw/2^5, sw/2^4, sw/2^3, sw/2^2}) |
| 除外オフセット | sw/2 = 53,075 (Z_K 対蹠点) |
| 多数決閾値 | ⌈K/2⌉+1 = 4 (4/7 以上で勝ち) |
| クエリ抽出 | extract\_queries(chars, NSEG=8, k\_per\_seg=2, qlen=40) |
| クエリ数 | 16 |

## 過去実験との比較 (GitHub Mixture コーパス・実測値)

| 実験 | 手法 | OR 一致率 | AND 一致率 |
|------|------|-----------|------------|
| E152 | 線形多数決 (オフセットアンサンブル, K=8) | 16/16 = **100.0%** | 16/16 = **100.0%** |
| E153 | dyadic 多数決 (K=8) | 16/16 = **100.0%** | 16/16 = **100.0%** |
| E154 | 環状 dyadic 多数決 (K=8) | 16/16 = **100.0%** | 16/16 = **100.0%** |
| E155 | 対蹠除外 dyadic (K=7, sw/2 を除外) | 16/16 = **100.0%** | 16/16 = **100.0%** |

> OR 一致率は多数決 (≧4/7) seg 一致率。AND 一致率は全クエリで全オフセット SD ヒット
> (seg_hit_dist[7]=16, dom_hit_dist[7]=16) のため OR と同値。
> 全値は各実験の `results/result.txt` から抽出した実測値。

## 実行方法

```bash
cd artifacts/bitrag/experiment-155-github-mixture
bash run.sh
```

または手動で:

```bash
cd artifacts/bitrag/experiment-155-github-mixture
cargo run --release > results/result.txt 2>&1
```

結果は `results/result.txt` に出力される。
