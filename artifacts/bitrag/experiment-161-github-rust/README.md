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

#### 具体的なミスパターン (k=4)

k=4 (offset = sw/16) では seg4 と seg7 の pop(S) が最大 (~5670–5673)。
全 16 クエリがこの 2 セグメントのいずれかにルーティングされる:

- seg4 または seg7 が正解でないクエリ: 必ずミス
- 代表例 (q0):
  ```
  correct seg0: pop(S)=4947  AND=27  NOT_AND=4920
  pred    seg7: pop(S)=5673  AND=15  NOT_AND=5658
  Δpop(S)=+726, Δ(AND)=-12  → pop(S) 優位 726 > AND ペナルティ 12
  ```

k=5 (offset = sw/8) では seg1 (pop=5597) が最密で、全 16 クエリが seg1 に集中する。
seg1 が正解のクエリは存在しないため **16/16 ミス**。

#### なぜ k=0–3, k=6 では 2/16 ヒットし、k=4/5 では 0/16 なのか

密度優位は **全オフセットで成立** している。差は "どのセグメントが最密か" のみ。

k=0–3, k=6 では各オフセットの最密セグメントが偶然クエリ q8/q9 の
正解セグメントと一致する → 2/16 ヒット (ランダム一致、有意な選択ではない)。

k=4 と k=5 では最密セグメント (seg4/seg7, seg1) が全 16 クエリの
正解セグメントと一致しない → 0/16 ヒット。

結論: NOT_AND は全オフセットで "常に失敗しているが、k=4/5 では
一致する偶然すら発生しない" という状況である。

#### dyadic offset schedule との関係

pop(S) の分散は k=0 から k=5 にかけて単調減少する。
これはオフセットが sw/128 → sw/8 と増加するにつれて、
セグメント境界が異種ファイル (bore / git-absorb / starship など) の
境界から離れ、各セグメントのコード密度が均質化されるためである。
k=6 (sw/4) では大きなシフトにより再び異種境界を跨ぐため分散が回復する。

#### 一般則

> **NOT_AND (argmax) は短いクエリに対して単純な密度順位付けに退化する。**
> 条件: `pop(S)_range / max_AND_score_diff >> 1`
> → このコーパスでは全オフセットで比率 24〜50 倍 (一律に密度優位)。
>
> `src/main.rs` では `DENSITY_DOMINANCE_THRESHOLD = 10.0` を閾値として
> 各オフセットの密度優位性を自動判定する。
>
> この条件が満たされる限り NOT_AND は "どのセグメントが最も n-gram を多く
> 含むか" を測定するだけであり、クエリとの関連性を反映しない。
> k=4/5 でのゼロヒットは "常に失敗しているオペレータが偶然すら得られない" 状況。

### XOR ルーティングの検証 — 長クエリ・n-gram サイズの影響

現実験設定 (qlen=40, n-gram=4) での XOR flat scan は全コーパスで 12.5%。

**XOR が機能しない理由**:

XOR は Hamming 距離 `pop(Q ^ S)` を最小化するが、
これは「Q と S の非重複 n-gram 数」を最小化することと等価。

n-gram overlap (AND) との関係:
```
pop(Q ^ S) = pop(Q) + pop(S) - 2 * pop(Q & S)
```

→ `pop(Q ^ S)` を min にする = `pop(Q & S)` を max にする + `pop(Q) + pop(S)` を min にする

問題: bitmap 上では `pop(Q)` と `pop(S)` は似た値 (高密度コーパスでは両方が高い)。
したがって XOR ≈ AND flat の代替になりうるが、コーパス密度の均一性に依存する。
実験結果では均一性が低く (Rust: popcount 3,000〜8,000, 法律: 17,000〜24,000) XOR は AND を追随できない。

**長クエリ・n-gram サイズの影響** (推定):
- qlen を 40→80 に倍増: Q の popcount 増加 → `pop(Q & S)` の分散が広がり XOR の信号対雑音比が改善する可能性
- n=4→3: 衝突率増加で S が飽和し、XOR の識別力が低下する可能性
- n=4→5: 希少 n-gram 比率増加で XOR がより疎な差異を拾い、AND 代替性が向上する可能性

いずれも現行実験の範囲外であり、別途検証が必要。
現時点では「XOR flat は qlen=40, n=4 設定において AND flat の代替にならない」が確認された。

## 実行方法

```bash
cargo run --release
```

## 参照

- E155-GitHubRust: 対蹠除外 dyadic ensemble (本実験の基盤)
- results/out.txt: 完全な実験出力
- RESULTS_COMBINED.md: 3コーパス統合比較表
