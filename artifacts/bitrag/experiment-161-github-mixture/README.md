# E161-GitHubMixture: 全論理演算子ルーティング比較

## 概要

E155 (K=7, 対蹠除外 dyadic ensemble) を基盤として、10 種のルーティング戦略
(8 演算子 flat scan + OR_tree / AND_tree greedy) でリーフ選択を行い、
多数決一致率を比較する実験。

**コーパス**: 法律 6 法 + GitHub Rust 5 リポジトリ (混合, 合計 849,207 文字)

## 実験設定

| パラメータ | 値 |
|-----------|-----|
| NSEG | 8 |
| K_OFFSETS | 7 (対蹠除外 dyadic) |
| オフセット | {0, sw/2^7, sw/2^6, sw/2^5, sw/2^4, sw/2^3, sw/2^2} |
| クエリ数 | 16 (2件/セグメント, qlen=40) |
| 多数決閾値 | 4/7 |
| n-gram | 4-gram, bitmap=65536bit (1024×u64) |
| total chars | 849,207 (法律=0..685,074, Rust=685,074..849,207) |

## 演算子定義とルーティング方式

| 演算子   | スコア式             | argmax/argmin | ルーティング       |
|----------|---------------------|---------------|-------------------|
| AND      | pop(Q & S)          | argmax        | flat scan         |
| OR       | pop(Q \| S)         | argmin        | flat scan         |
| XOR      | pop(Q ^ S)          | argmin        | flat scan         |
| XNOR     | pop(\~(Q ^ S))      | argmax        | flat scan         |
| NOR      | pop(\~(Q \| S))     | argmax        | flat scan         |
| NAND     | pop(\~(Q & S))      | argmax        | flat scan (= anti-AND) |
| NOT_AND  | pop(\~Q & S)        | argmax        | flat scan         |
| NOT_Q    | pop(Q & \~S)        | argmin        | flat scan (≡ AND argmax) |
| OR_tree  | tree greedy         | argmax        | OR-tree greedy    |
| AND_tree | tree greedy         | argmax        | AND-tree greedy   |

## 結果

### 多数決一致率 (≧4/7)

| 演算子   | 多数決    | 多数決%    | 等価グループ |
|----------|----------|----------|--------------|
| AND      | 14/16    | **87.5%** | flat AND |
| OR       | 2/16     | 12.5%    | OR/NOR |
| XOR      | 2/16     | 12.5%    | XOR/XNOR |
| XNOR     | 2/16     | 12.5%    | XOR/XNOR |
| NOR      | 2/16     | 12.5%    | OR/NOR |
| NAND     | 0/16     | 0.0%     | anti-AND |
| NOT_AND  | 2/16     | 12.5%    | density only |
| NOT_Q    | 15/16    | **93.8%** | ≒ flat AND |
| OR_tree  | 14/16    | 87.5%    | tree greedy |
| AND_tree | 9/16     | 56.2%    | tree greedy |

### per-offset 一致率

```
op\k     k=0  k=1  k=2  k=3  k=4  k=5  k=6  | 平均%    ルーティング
──────────────────────────────────────────────────────────────────────
AND        14   14   14   14   14   14   14 |  87.5%  flat scan
OR          2    2    2    2    2    2    2 |  12.5%  flat scan
XOR         2    2    2    2    2    2    2 |  12.5%  flat scan
XNOR        2    2    2    2    2    2    2 |  12.5%  flat scan
NOR         2    2    2    2    2    2    2 |  12.5%  flat scan
NAND        0    0    0    0    0    0    0 |   0.0%  flat scan (anti-AND)
NOT_AND     2    2    2    2    2    2    2 |  12.5%  flat scan
NOT_Q      15   15   15   15   16   16   16 |  96.4%  flat scan
OR_tree    14   14   14   14   15   15   15 |  90.2%  tree greedy
AND_tree    8    8    8    9   10   13   11 |  59.8%  tree greedy
```

### ドメイン別 多数決一致率

| dom  | AND   | OR   | XOR  | XNOR | NOR  | NAND | NOT_AND | NOT_Q | OR_tree | AND_tree |
|------|-------|------|------|------|------|------|---------|-------|---------|----------|
| 法律 | 83.3% | 0.0% | 0.0% | 0.0% | 0.0% | 0.0% | 16.7%   | 91.7% | 83.3%   | 50.0%    |
| Rust | 100.0%| 50.0%| 50.0%| 50.0%| 50.0%| 0.0% | 0.0%    | 100.0%| 100.0%  | 75.0%    |

## 考察

混合コーパスでは AND tree-greedy が 56.2% と他コーパスと同水準。
flat scan AND (87.5%) との差は依然として大きく、tree greedy の suboptimality
はコーパス種類によらず観察される。

NAND が 0% なのは GitHub Rust / 法律と同様、`argmax(65536 - pop(Q&S))` による
anti-AND 動作が原因。NOT_Q は本コーパスでは 1 ミスが発生し 93.8% に留まる。

## 実行方法

```bash
bash run.sh
```

## 参照

- E155-GitHubMixture: 対蹠除外 dyadic ensemble (本実験の基盤)
- results/result.txt: 完全な実験出力
- experiment-161-github-rust/RESULTS_COMBINED.md: 3コーパス統合比較表
