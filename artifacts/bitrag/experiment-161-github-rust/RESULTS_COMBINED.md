# E161: 全論理演算子ルーティング比較 — 3コーパス統合結果

## 8演算子 × 3コーパス 多数決一致率 (≧4/7) 比較表

| 演算子  | スコア式         | 方向 | ルーティング方式    | 法律  | GitHubRust | 混合  |
|---------|-----------------|------|------------------|-------|-----------|-------|
| AND     | pop(Q&S)        | max  | AND-tree greedy  | 56.2% | 56.2%      | 62.5% |
| OR      | pop(Q\|S)       | min  | OR-tree greedy   | 12.5% | 12.5%      | 12.5% |
| XOR     | pop(Q^S)        | min  | flat scan        | 12.5% | 12.5%      | 12.5% |
| XNOR    | pop(\~(Q^S))    | max  | flat scan        | 12.5% | 12.5%      | 12.5% |
| NOR     | pop(\~(Q\|S))   | max  | flat scan        | 12.5% | 12.5%      | 12.5% |
| NAND    | pop(\~(Q&S))    | min  | flat scan        | **100.0%** | **100.0%** | **100.0%** |
| NOT_AND | pop(\~Q&S)      | max  | flat scan        | 12.5% | 12.5%      | 12.5% |
| NOT_Q   | pop(Q&\~S)      | min  | flat scan        | **100.0%** | **100.0%** | **100.0%** |

(全クエリ数 = 16/コーパス, 多数決閾値 4/7, NSEG=8, K=7)

## per-offset 平均一致率 比較

| 演算子  | ルーティング     | 法律 平均% | GitHubRust 平均% | 混合 平均% |
|---------|----------------|-----------|----------------|-----------|
| AND     | AND-tree greedy | 53.6%     | 55.4%          | 65.2%     |
| OR      | OR-tree greedy  | 12.5%     | 12.5%          | 12.5%     |
| XOR     | flat scan       | 12.5%     | 12.5%          | 12.5%     |
| XNOR    | flat scan       | 12.5%     | 12.5%          | 12.5%     |
| NOR     | flat scan       | 12.5%     | 12.5%          | 12.5%     |
| NAND    | flat scan       | 97.3%     | **100.0%**     | **100.0%** |
| NOT_AND | flat scan       | 12.5%     | 8.9%           | 12.5%     |
| NOT_Q   | flat scan       | 97.3%     | **100.0%**     | **100.0%** |

## 演算子グループ分類

### グループA: flat scan で 100% (全コーパス共通)

**NAND (flat scan), NOT_Q (flat scan)** — AND flat scan と数学的等価:

```
NAND min = argmin(65536 - |Q ∩ S|) = argmax(|Q ∩ S|)  ← AND flat scan と同一
NOT_Q min = argmin(|Q \ S|) = argmin(|Q| - |Q ∩ S|) = argmax(|Q ∩ S|)  ← |Q| が定数
```

### グループB: AND-tree greedy で 56〜62%

**AND (AND-tree greedy)** — flat scan AND と同じスコア関数だが、
木の greedy 降下が suboptimal 近似になる:

- 内部ノードの AND bitmap は子の AND なので、葉より必ず疎
- ルートに近い分岐でスコアが飽和し、誤った部分木に入ると回復できない
- → flat scan (NAND) が 100% に達するのに対し tree-greedy AND は 56〜62%

**この発見は E155 の設計判断 (`best_leaf_and` = flat scan) を事後的に正当化する**。

### グループC: 12.5% (ほぼランダム)

**OR (tree greedy), XOR, XNOR, NOR, NOT_AND** — n-gram overlap と相関しない基準:

- **OR (tree greedy)**: 最小ユニオンの部分木へ降下 → スパースなセグメントに偏る
- **XOR (flat)**: Hamming 距離最小 ≠ n-gram overlap 最大
- **XNOR (flat)**: XOR flat と等価 (65536-XOR を max = XOR を min)
- **NOR (flat)**: OR flat と等価。共有空白が少ない高密度 bitmap では無効
- **NOT_AND (flat)**: クエリ外 n-gram を多く持つセグメントを選ぶ = 逆方向
  - **特記**: GitHubRust コーパスでは k=4 (sw/16) と k=5 (sw/8) で 0% に落ちる
  - 原因: `pop(~Q & S) = pop(S) − AND_score` なので、AND 差分 (≤37 bit) が
    pop(S) 範囲 (865/687 bit) に圧倒され、argmax が単純な密度順位付けに退化する
  - 詳細分析: `experiment-161-github-rust/results/not_and_analysis.md`

## 仮説検証サマリー

| 仮説 | 結果 |
|------|------|
| XOR は AND と相補的な失敗パターン | ✓ 確認。Hamming 近傍 ≠ overlap 近傍 |
| XNOR は AND とほぼ同等 | ✗ 否定。XNOR は XOR (flat) と等価 = 12.5% |
| NOR は法律コーパスで機能しない | ✓ 確認 (ただし全コーパスで同様 = 普遍的失敗) |
| NOT_AND は文体的補語として機能する | ✗ 否定。12.5% 以下 |
| AND-tree greedy = AND flat scan | ✗ 否定。Tree greedy は 56〜62%、flat scan は 100% |
| NAND/NOT_Q は AND flat と等価 | ✓ 確認。全コーパスで 100% |

## 実験ディレクトリ

| ディレクトリ | コーパス |
|------------|---------|
| `experiment-161-law/` | 法律6法 |
| `experiment-161-github-rust/` | GitHub Rust 5リポジトリ |
| `experiment-161-github-mixture/` | 法律 + Rust 混合 |
