# E155-GitHubMixture: 対蹠除外 dyadic ensemble (K=7) — 法律6 + Rust5 混合コーパス

E154 (K=8) で観測されたノイズメンバー (sw/2) を除外した K=7 dyadic ensemble で再評価する。

## 実験設定

| 項目 | 値 |
|------|-----|
| コーパス | 法律 6 法 (憲法・民法・商法・刑法・民訴・刑訴) + GitHub Rust 5 リポ (bore / git-absorb / htmlq / starship / xh) |
| 総文字数 | 849,207 chars (法律=0..685,074、Rust=685,074..849,207) |
| NSEG | 8 |
| K_OFFSETS | 7 (dyadic: {0, sw/2^7, sw/2^6, sw/2^5, sw/2^4, sw/2^3, sw/2^2}) |
| 除外オフセット | sw/2 = 53,075 (Z_K 対蹠点) |
| 多数決閾値 | ⌈K/2⌉+1 = 4 (4/7 以上で勝ち) |
| クエリ抽出 | 16 クエリ (2件/セグメント, qlen=40) |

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

## per-offset 一致率 (OR-tree)

| k | オフセット | seg | dom |
|---|-----------|-----|-----|
| k=0 | 0 | 16/16 | 16/16 |
| k=1 | sw/2^7 = 829 | 16/16 | 16/16 |
| k=2 | sw/2^6 = 1,658 | 16/16 | 16/16 |
| k=3 | sw/2^5 = 3,317 | 16/16 | 16/16 |
| k=4 | sw/2^4 = 6,634 | 16/16 | 16/16 |
| k=5 | sw/2^3 = 13,268 | 16/16 | 16/16 |
| k=6 | sw/2^2 = 26,537 | 16/16 | 16/16 |
| 平均 | | 100.0% | 100.0% |

## セグメント分割の確認

混合コーパスでは seg_w = 106,150 chars/セグメント (NSEG=8)。  
法律/Rust 境界 (685,074) は t7/t8 (オフセット k=0) に相当し、  
跨ぎセグメントが発生する可能性があるが、全クエリで seg/dom が一致。

## 考察

- 混合コーパス (法律6 + Rust5, 849,207 chars) でも K=7 (対蹠除外) は完全一致を維持
- 法律単独 (87.5% OR) や GitHub Rust 単独 (100.0%) と比較して混合は全体的に強い
- E154 の per-offset で k=7 (sw/2) のみ seg=93.8% に落ちていた現象が、
  除外することで全オフセット 100.0% に改善される

## 実行方法

```bash
cd artifacts/bitrag/experiment-155-github-mixture
bash run.sh
```

または手動で:

```sh
cargo build --release
mkdir -p results
./target/release/experiment-155-github-mixture > results/result.txt 2>&1
```

結果は `results/result.txt` に出力される。

## 参照

- E154-GitHubMixture: 環状 dyadic K=8 (対蹠点 sw/2 含む)
- E155b-GitHubMixture: 非対蹠 dyadic (sw/3, 2sw/5 置換構成)
- results/result.txt: 完全な実験出力


  ---

  ## 2026-04-24 結果再確認 (既存 result.txt + run.sh 統一)

  `run.sh` の不統一を解消 (scheduler env source 追加)。result.txt は再生成不要 (前回値そのまま)。

  - per-offset 平均: seg=100.0%, dom=100.0% (OR, MIX leaf は dom で甘い扱い, 対蹠除外)
  - 法律 6 法 + GitHub Rust 5 リポ混合の MIX leaf 構造で完全 hit 維持
  