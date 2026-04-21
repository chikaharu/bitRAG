# E161-GitHubRust: 全論理演算子ルーティング比較

## 概要

E155 (K=7, 対蹠除外 dyadic ensemble) を基盤として、10 種のルーティング戦略
(8 演算子 flat scan + OR_tree / AND_tree greedy) でリーフ選択を行い、
多数決一致率を比較する実験。

**コーパス**: GitHub Rust リポジトリ 5 件 (bore / git-absorb / htmlq / starship / xh)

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

`src/main.rs` の OPS テーブルおよび `route()` の実装に対応。
`max=true` は `argmax_score`、`max=false` は `argmin_score`。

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

> 備考: コード上の NAND は `argmax(65536 - pop(Q&S)) = argmin(pop(Q&S))`
> となり、AND の数学的逆 (anti-AND) として動作する。
> したがって NAND は AND と相補的な失敗パターンを示す。
> NOT_Q は `argmin(pop(Q) - pop(Q&S)) = argmax(pop(Q&S))` で AND flat と等価。

## 結果

### 多数決一致率 (≧4/7)

| 演算子   | 多数決    | 多数決%   | 等価グループ |
|----------|----------|---------|--------------|
| AND      | 16/16    | **100.0%** | flat AND |
| OR       | 2/16     | 12.5%   | OR/NOR |
| XOR      | 2/16     | 12.5%   | XOR/XNOR |
| XNOR     | 2/16     | 12.5%   | XOR/XNOR |
| NOR      | 2/16     | 12.5%   | OR/NOR |
| NAND     | 0/16     | 0.0%    | anti-AND |
| NOT_AND  | 2/16     | 12.5%   | density only |
| NOT_Q    | 16/16    | **100.0%** | ≡ flat AND |
| OR_tree  | 16/16    | **100.0%** | tree greedy |
| AND_tree | 9/16     | 56.2%   | tree greedy |

### per-offset 一致率

```
op\k     k=0  k=1  k=2  k=3  k=4  k=5  k=6  | 平均%    ルーティング
──────────────────────────────────────────────────────────────────────
AND        16   16   16   16   16   16   16 | 100.0%  flat scan
OR          2    2    2    2    2    2    2 |  12.5%  flat scan
XOR         2    2    2    2    2    2    2 |  12.5%  flat scan
XNOR        2    2    2    2    2    2    2 |  12.5%  flat scan
NOR         2    2    2    2    2    2    2 |  12.5%  flat scan
NAND        0    0    0    0    0    0    0 |   0.0%  flat scan (anti-AND)
NOT_AND     2    2    2    2    0    0    2 |   8.9%  flat scan
NOT_Q      16   16   16   16   16   16   16 | 100.0%  flat scan
OR_tree    16   16   16   16   16   16   16 | 100.0%  tree greedy
AND_tree    9    9    9    8    7    8    9 |  52.7%  tree greedy
```

## 考察

### 最重要発見: AND tree-greedy ≠ AND flat scan

AND tree-greedy descent (56.2%) は AND flat scan (100%) より大幅に劣る。

理由: 木のグリーディー降下では、根ノードの AND bitmap が葉の AND 交差を
過小評価するため、誤った部分木に入り込むと回復できない
(内部ノードの AND は葉より必ず疎なため、スコアが飽和しやすい)。

→ **AND-tree greedy descent はバイアスありの suboptimal 近似** であることが確認された。

### 演算子グループ分類

**グループA (100% 多数決)**: AND (flat), NOT_Q (flat), OR_tree (tree greedy)
- AND/NOT_Q は数学的に等価: `argmin pop(Q\S) = argmax pop(Q∩S)`
- OR_tree は本コーパスでは AND と一致 (混合・法律では低下)

**グループB (56.2% 多数決)**: AND_tree (tree greedy)
- flat AND と同じスコア関数だが、木探索による近似誤差で精度が落ちる

**グループC (0–12.5% 多数決)**: NAND, OR, XOR, XNOR, NOR, NOT_AND
- NAND は argmax 実装により AND の **逆方向** を選ぶ → 0/16
- OR/NOR/XOR/XNOR は n-gram overlap と相関しない → 12.5% (≒ ランダム)
- NOT_AND は密度バイアスに退化 (詳細: `results/not_and_analysis.md`)

### NOT_AND の k=4,5 でのゼロヒット — 詳細分析

#### 数学的恒等式

NOT_AND スコアは以下の恒等式で分解できる:

```
pop(~Q & S) = pop(S) - pop(Q & S) = pop(S) - AND_score
```

したがって `argmax(NOT_AND)` は `argmax(pop(S) − AND_score)` と等価である。

#### ゼロヒットの根本原因: 密度差 >> AND 差

クエリ長 40 文字から生成される bitmap の popcount は約 25–37 bit。
この短いクエリでは AND_score のセグメント間差分が小さい (典型的 7–37 bit)。

一方 `pop(S)` のセグメント間差分は以下のように推移する:

| k | offset | pop(S) range | σ² |
|---|--------|------------|-----|
| 0 | 0      | 1467       | 205087 |
| 1 | sw/128 | 1411       | 204404 |
| 2 | sw/64  | 1333       | 187015 |
| 3 | sw/32  | 1184       | 167651 |
| **4** | **sw/16** | **865** | **112515** |
| **5** | **sw/8**  | **687** | **77681** |
| 6 | sw/4   | 1150       | 124518 |

実測の比率 `pop(S)_range / max_AND_diff` は全オフセットで 20〜50 倍:

| k | pop(S) range | max_AND_diff | ratio |
|---|-------------|-------------|-------|
| 0 | 1467 | 29 | 50.6 |
| 1 | 1411 | 30 | 47.0 |
| 2 | 1333 | 27 | 49.4 |
| 3 | 1184 | 29 | 40.8 |
| **4** | **865** | **30** | **28.8** |
| **5** | **687** | **28** | **24.5** |
| 6 | 1150 | 29 | 39.7 |

**密度優位は全オフセットで成立している** (比率 24〜50 倍)。
AND_score の差分がどのオフセットでも密度差に圧倒されるため、
**maximizing NOT_AND は常に最密セグメントを選択する**。

> この比率の計算は `src/main.rs` の `DENSITY_DOMINANCE_THRESHOLD` 判定で自動化されている。

### XOR ルーティングの検証

XOR は Hamming 距離 `pop(Q ^ S)` を最小化するが、
これは「Q と S の非重複 n-gram 数」を最小化することと等価。

n-gram overlap (AND) との関係:
```
pop(Q ^ S) = pop(Q) + pop(S) - 2 * pop(Q & S)
```

→ `pop(Q ^ S)` を min にする = `pop(Q & S)` を max + `pop(Q) + pop(S)` を min。

問題: bitmap 上では `pop(Q)` と `pop(S)` は似た値 (高密度コーパスでは両方が高い)。
したがって XOR ≈ AND flat の代替になりうるが、コーパス密度の均一性に依存する。
実験結果では均一性が低く (Rust: popcount 3,000〜8,000) XOR は AND を追随できない。

## 実行方法

```bash
bash run.sh
```

## 参照

- E155-GitHubRust: 対蹠除外 dyadic ensemble (本実験の基盤)
- results/result.txt: 完全な実験出力
- results/not_and_analysis.md: NOT_AND ゼロヒットの詳細分析
- RESULTS_COMBINED.md: 3コーパス統合比較表
