# E161-GitHubMixture: 全論理演算子ルーティング比較

## 概要

E155 (K=7, 対蹠除外 dyadic ensemble) を基盤として、8種の論理演算子スコアで
leaf 選択を行い、多数決一致率を比較する実験。

**コーパス**: 法律6法 + GitHub Rust 5リポジトリ (混合, 合計 849,207文字)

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

| 演算子  | スコア式             | 方向 | ルーティング        |
|---------|---------------------|------|-------------------|
| AND     | pop(Q & S)          | max  | AND-tree greedy   |
| OR      | pop(Q \| S)         | min  | OR-tree greedy    |
| XOR     | pop(Q ^ S)          | min  | flat scan         |
| XNOR    | pop(\~(Q ^ S))      | max  | flat scan         |
| NOR     | pop(\~(Q \| S))     | max  | flat scan         |
| NAND    | pop(\~(Q & S))      | min  | flat scan         |
| NOT_AND | pop(\~Q & S)        | max  | flat scan         |
| NOT_Q   | pop(Q & \~S)        | min  | flat scan         |

## 結果

### 多数決一致率 (≧4/7)

| 演算子  | スコア式         | 方向 | 多数決    | 多数決%  | 方式 |
|---------|-----------------|------|----------|---------|------|
| AND     | pop(Q&S)        | max  | 10/16    | **62.5%** | AND-tree greedy |
| OR      | pop(Q\|S)       | min  | 2/16     | 12.5%  | OR-tree greedy |
| XOR     | pop(Q^S)        | min  | 2/16     | 12.5%  | flat scan |
| XNOR    | pop(\~(Q^S))    | max  | 2/16     | 12.5%  | flat scan |
| NOR     | pop(\~(Q\|S))   | max  | 2/16     | 12.5%  | flat scan |
| NAND    | pop(\~(Q&S))    | min  | 16/16    | **100.0%** | flat scan |
| NOT_AND | pop(\~Q&S)      | max  | 2/16     | 12.5%  | flat scan |
| NOT_Q   | pop(Q&\~S)      | min  | 16/16    | **100.0%** | flat scan |

### per-offset 一致率

```
op\k     k=0  k=1  k=2  k=3  k=4  k=5  k=6  | 平均%    ルーティング
──────────────────────────────────────────────────────────────────────
AND         9    9    9   10   11   13   12 |  65.2%  AND-tree greedy
OR          2    2    2    2    2    2    2 |  12.5%  OR-tree greedy
XOR         2    2    2    2    2    2    2 |  12.5%  flat scan
XNOR        2    2    2    2    2    2    2 |  12.5%  flat scan
NOR         2    2    2    2    2    2    2 |  12.5%  flat scan
NAND       16   16   16   16   16   16   16 | 100.0%  flat scan
NOT_AND     2    2    2    2    2    2    2 |  12.5%  flat scan
NOT_Q      16   16   16   16   16   16   16 | 100.0%  flat scan
```

## 考察

混合コーパスでは AND tree greedy が 62.5% と他コーパスより若干高い。
これは混合コーパスの大きな corpus size と多様な n-gram 分布が
AND-tree の内部ノード bias を緩和する可能性を示唆する。

ただし NAND/NOT_Q の flat scan (100%) との差は依然として大きく、
tree greedy の suboptimality はコーパス種類によらず観察される。

## 実行方法

```bash
cargo run --release
```

## 参照

- E155-GitHubMixture: 対蹠除外 dyadic ensemble (本実験の基盤)
- results/out.txt: 完全な実験出力
- experiment-161-github-rust/RESULTS_COMBINED.md: 3コーパス統合比較表
