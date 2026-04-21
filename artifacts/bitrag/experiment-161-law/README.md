# E161-法律: 全論理演算子ルーティング比較

## 概要

E155 (K=7, 対蹠除外 dyadic ensemble) を基盤として、8種の論理演算子スコアで
leaf 選択を行い、多数決一致率を比較する実験。

**コーパス**: 日本法律 6法 (憲法 / 民法 / 商法 / 刑法 / 民訴 / 刑訴)

## 実験設定

| パラメータ | 値 |
|-----------|-----|
| NSEG | 8 |
| K_OFFSETS | 7 (対蹠除外 dyadic) |
| オフセット | {0, sw/2^7, sw/2^6, sw/2^5, sw/2^4, sw/2^3, sw/2^2} |
| クエリ数 | 16 (2件/セグメント, qlen=40) |
| 多数決閾値 | 4/7 |
| n-gram | 4-gram, bitmap=65536bit (1024×u64) |
| total chars | 685,074 |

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
| AND     | pop(Q&S)        | max  | 9/16     | **56.2%** | AND-tree greedy |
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
AND         8    8    9    8    8    9   10 |  53.6%  AND-tree greedy
OR          2    2    2    2    2    2    2 |  12.5%  OR-tree greedy
XOR         2    2    2    2    2    2    2 |  12.5%  flat scan
XNOR        2    2    2    2    2    2    2 |  12.5%  flat scan
NOR         2    2    2    2    2    2    2 |  12.5%  flat scan
NAND       15   15   15   16   16   16   16 |  97.3%  flat scan
NOT_AND     2    2    2    2    2    2    2 |  12.5%  flat scan
NOT_Q      15   15   15   16   16   16   16 |  97.3%  flat scan
```

**注**: NAND/NOT_Q の per-offset 平均は 97.3% だが、多数決では 100.0% を達成。
小オフセット (k=0,1,2) での 1 ミスが多数決で吸収される。

## 考察

### AND tree-greedy vs flat scan

法律コーパスでも AND tree-greedy (56.2%) は AND flat scan (NAND=100%) より劣る。
これは GitHub Rust と同一のパターンで、AND-tree greedy の suboptimality が
コーパス種類によらず普遍的であることを示す。

### 法律コーパス固有の観察

leaf popcount が 17,000〜24,000 (65,536 の 26〜37%) と比較的高密度。
- NOR の共有空白ビット基準 → 高密度では共有空白が少なく、ランダムに近い
- XNOR ≒ XOR flat (65536-XOR を max = XOR を min) → 12.5%

## 実行方法

```bash
cargo run --release
```

## 参照

- E155-法律: 対蹠除外 dyadic ensemble (本実験の基盤)
- results/out.txt: 完全な実験出力
- experiment-161-github-rust/RESULTS_COMBINED.md: 3コーパス統合比較表
