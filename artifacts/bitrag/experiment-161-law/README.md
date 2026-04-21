# E161-法律: 全論理演算子ルーティング比較

## 概要

E155 (K=7, 対蹠除外 dyadic ensemble) を基盤として、10 種のルーティング戦略
(8 演算子 flat scan + OR_tree / AND_tree greedy) でリーフ選択を行い、
多数決一致率を比較する実験。

**コーパス**: 日本法律 6 法 (憲法 / 民法 / 商法 / 刑法 / 民訴 / 刑訴)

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

| 演算子   | 多数決    | 多数決%   | 等価グループ |
|----------|----------|---------|--------------|
| AND      | 14/16    | **87.5%** | flat AND |
| OR       | 2/16     | 12.5%   | OR/NOR |
| XOR      | 2/16     | 12.5%   | XOR/XNOR |
| XNOR     | 2/16     | 12.5%   | XOR/XNOR |
| NOR      | 2/16     | 12.5%   | OR/NOR |
| NAND     | 0/16     | 0.0%    | anti-AND |
| NOT_AND  | 2/16     | 12.5%   | density only |
| NOT_Q    | 16/16    | **100.0%** | ≡ flat AND (定数 |Q| 補正) |
| OR_tree  | 14/16    | 87.5%   | tree greedy |
| AND_tree | 8/16     | 50.0%   | tree greedy |

### per-offset 一致率

```
op\k     k=0  k=1  k=2  k=3  k=4  k=5  k=6  | 平均%    ルーティング
──────────────────────────────────────────────────────────────────────
AND        14   14   14   13   13   13   14 |  84.8%  flat scan
OR          2    2    2    2    2    2    2 |  12.5%  flat scan
XOR         2    2    2    2    2    2    2 |  12.5%  flat scan
XNOR        2    2    2    2    2    2    2 |  12.5%  flat scan
NOR         2    2    2    2    2    2    2 |  12.5%  flat scan
NAND        0    0    0    0    0    0    0 |   0.0%  flat scan (anti-AND)
NOT_AND     2    2    2    2    2    2    2 |  12.5%  flat scan
NOT_Q      15   15   15   16   16   16   16 |  97.3%  flat scan
OR_tree    14   14   14   14   14   14   14 |  87.5%  tree greedy
AND_tree    8    7    7    8    8    8   11 |  50.9%  tree greedy
```

## 考察

### AND flat vs AND tree-greedy

法律コーパスでも AND tree-greedy (50.0%) は AND flat scan (87.5%) より劣る。
これは GitHub Rust と同一のパターンで、AND-tree greedy の suboptimality が
コーパス種類によらず普遍的であることを示す。

### NAND が 0% である理由

`src/main.rs` の NAND は `argmax(65536 - pop(Q&S)) = argmin(pop(Q&S))` を
選ぶ実装であり、AND の **逆方向** に相当する。したがって AND の正解と
完全に逆の選択を行い、多数決は 0/16 となる。
NOT_Q は `argmin(pop(Q\S))` で AND flat と数学的に等価のため 100% に達する。

### 法律コーパス固有の観察

leaf popcount が 17,000〜24,000 (65,536 の 26〜37%) と比較的高密度。
- NOR の共有空白ビット基準 → 高密度では共有空白が少なく、ランダムに近い
- XNOR ≒ XOR flat (65536-XOR を max = XOR を min) → 12.5%

## 実行方法

```bash
bash run.sh
```

## 参照

- E155-法律: 対蹠除外 dyadic ensemble (本実験の基盤)
- results/result.txt: 完全な実験出力
- experiment-161-github-rust/RESULTS_COMBINED.md: 3コーパス統合比較表
