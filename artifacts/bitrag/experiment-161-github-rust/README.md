# E161-GitHubRust: 全論理演算子ルーティング比較

## 概要

E155 (K=7, 対蹠除外 dyadic ensemble) を基盤として、8種の論理演算子スコアで
leaf 選択を行い、多数決一致率を比較する実験。

**コーパス**: GitHub Rust リポジトリ 5件 (bore / git-absorb / htmlq / starship / xh)

## 実験設定

| パラメータ | 値 |
|-----------|-----|
| NSEG | 8 |
| K_OFFSETS | 7 (対蹠除外 dyadic) |
| オフセット | {0, sw/2^7, sw/2^6, sw/2^5, sw/2^4, sw/2^3, sw/2^2} |
| クエリ数 | 16 (2件/セグメント, qlen=40) |
| 多数決閾値 | 4/7 |
| n-gram | 4-gram, bitmap=65536bit (1024×u64) |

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
AND         9    9    9    7    8    9   11 |  55.4%  AND-tree greedy
OR          2    2    2    2    2    2    2 |  12.5%  OR-tree greedy
XOR         2    2    2    2    2    2    2 |  12.5%  flat scan
XNOR        2    2    2    2    2    2    2 |  12.5%  flat scan
NOR         2    2    2    2    2    2    2 |  12.5%  flat scan
NAND       16   16   16   16   16   16   16 | 100.0%  flat scan
NOT_AND     2    2    2    2    0    0    2 |   8.9%  flat scan
NOT_Q      16   16   16   16   16   16   16 | 100.0%  flat scan
```

## 考察

### 最重要発見: AND tree-greedy ≠ AND flat scan

AND tree greedy descent (56.2%) は AND flat scan (NAND=100%) より大幅に劣る。

理由: 木のグリーディー降下では、根ノードの AND bitmap が葉の AND 交差を
過小評価するため、誤った部分木に入り込むと回復できない
(内部ノードの AND は葉より必ず疎なため、スコアが飽和しやすい)。

→ **AND-tree greedy descent はバイアスありの suboptimal 近似** であることが確認された。

### 演算子グループ分類

**グループA (100% 多数決)**: NAND (flat), NOT_Q (flat)
- 数学的に AND flat scan と等価: argmax(|Q ∩ S|)
- NAND min = argmin(65536 - |Q∩S|) = argmax(|Q∩S|)
- NOT_Q min = argmin(|Q \ S|) = argmax(|Q∩S|) (|Q| は定数)

**グループB (56.2% 多数決)**: AND (tree greedy)
- AND flat scan と同じスコア関数だが、木探索による近似誤差で精度が落ちる

**グループC (12.5% 多数決)**: OR, XOR, XNOR, NOR, NOT_AND
- n-gram overlap と相関しない基準でランダムに近い選択

### NOT_AND の k=4,5 でのゼロヒット

AND-tree greedy の劣化とは別に、NOT_AND が k=4, k=5 オフセットで
全クエリ (16件) を外す現象が観察される。特定オフセットでの
segment 密度変化が原因と推定される。

## 実行方法

```bash
cargo run --release
```

## 参照

- E155-GitHubRust: 対蹠除外 dyadic ensemble (本実験の基盤)
- results/out.txt: 完全な実験出力
- RESULTS_COMBINED.md: 3コーパス統合比較表
