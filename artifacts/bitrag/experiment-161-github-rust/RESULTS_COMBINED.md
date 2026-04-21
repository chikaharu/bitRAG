# E161: 全論理演算子ルーティング比較 — 3コーパス統合結果

## 10 ルーティング戦略 × 3 コーパス 多数決一致率 (≧4/7) 比較表

| 演算子   | スコア式         | argmax/argmin | ルーティング      | 法律  | GitHubRust | 混合  |
|----------|-----------------|---------------|------------------|-------|-----------|-------|
| AND      | pop(Q&S)        | argmax        | flat scan        | 87.5% | **100.0%** | 87.5% |
| OR       | pop(Q\|S)       | argmin        | flat scan        | 12.5% | 12.5%      | 12.5% |
| XOR      | pop(Q^S)        | argmin        | flat scan        | 12.5% | 12.5%      | 12.5% |
| XNOR     | pop(\~(Q^S))    | argmax        | flat scan        | 12.5% | 12.5%      | 12.5% |
| NOR      | pop(\~(Q\|S))   | argmax        | flat scan        | 12.5% | 12.5%      | 12.5% |
| NAND     | pop(\~(Q&S))    | argmax        | flat scan        | 0.0%  | 0.0%       | 0.0%  |
| NOT_AND  | pop(\~Q&S)      | argmax        | flat scan        | 12.5% | 12.5%      | 12.5% |
| NOT_Q    | pop(Q&\~S)      | argmin        | flat scan        | **100.0%** | **100.0%** | 93.8% |
| OR_tree  | tree greedy     | argmax        | OR-tree greedy   | 87.5% | **100.0%** | 87.5% |
| AND_tree | tree greedy     | argmax        | AND-tree greedy  | 50.0% | 56.2%      | 56.2% |

(全クエリ数 = 16/コーパス, 多数決閾値 4/7, NSEG=8, K=7)

## per-offset 平均一致率 比較

| 演算子   | ルーティング     | 法律 平均% | GitHubRust 平均% | 混合 平均% |
|----------|----------------|-----------|----------------|-----------|
| AND      | flat scan       | 84.8%     | **100.0%**     | 87.5%     |
| OR       | flat scan       | 12.5%     | 12.5%          | 12.5%     |
| XOR      | flat scan       | 12.5%     | 12.5%          | 12.5%     |
| XNOR     | flat scan       | 12.5%     | 12.5%          | 12.5%     |
| NOR      | flat scan       | 12.5%     | 12.5%          | 12.5%     |
| NAND     | flat scan       | 0.0%      | 0.0%           | 0.0%      |
| NOT_AND  | flat scan       | 12.5%     | 8.9%           | 12.5%     |
| NOT_Q    | flat scan       | 97.3%     | **100.0%**     | 96.4%     |
| OR_tree  | tree greedy     | 87.5%     | **100.0%**     | 90.2%     |
| AND_tree | tree greedy     | 50.9%     | 52.7%          | 59.8%     |

## ルーティング戦略の分類

### グループA (AND と数学的等価, 高一致率): AND, NOT_Q

```
NOT_Q  argmin = argmin(|Q \ S|) = argmin(|Q| - |Q ∩ S|) = argmax(|Q ∩ S|)  ← AND と同一
```

- AND flat scan は GitHub Rust で 100%、法律/混合で 87.5%
- NOT_Q は法律と Rust で 100%、混合で 93.8% (1 ミス)

### グループB (tree greedy 近似): OR_tree, AND_tree

- **OR_tree** は本実験データセットでは AND と一致する選択になることが多く、
  法律 87.5%、Rust 100%、混合 87.5% を達成
- **AND_tree** は flat AND と同じスコア関数だが、木の greedy 降下が
  suboptimal になり 50〜56% に留まる:
  - 内部ノードの AND bitmap は子の AND なので、葉より必ず疎
  - ルートに近い分岐でスコアが飽和し、誤った部分木に入ると回復できない

**この発見は E155 の設計判断 (`best_leaf_and` = flat scan) を事後的に正当化する**。

### グループC (NAND, anti-AND): NAND

- 実装は `argmax(65536 - pop(Q&S)) = argmin(pop(Q&S))` (`src/main.rs` 参照)
- AND と完全に逆の選択を行うため、全コーパスで **0/16 = 0.0%**
- NAND を AND と等価にするためには direction を `argmin(score_nand)` に変更する必要がある

### グループD (12.5% ≒ ランダム): OR, XOR, XNOR, NOR, NOT_AND

n-gram overlap と相関しない基準でランダムに近い選択:

- **OR (flat)**: 最小ユニオン → スパースなセグメントに偏る
- **XOR (flat)**: Hamming 距離最小 ≠ n-gram overlap 最大
- **XNOR (flat)**: XOR と等価 (65536-XOR を max = XOR を min)
- **NOR (flat)**: OR と等価。共有空白が少ない高密度 bitmap では無効
- **NOT_AND (flat)**: クエリ外 n-gram を多く持つセグメントを選ぶ = 密度バイアス
  - **特記**: GitHub Rust では k=4 (sw/16) と k=5 (sw/8) で 0% に落ちる
  - 原因: `pop(~Q & S) = pop(S) − AND_score` なので、AND 差分 (≤37 bit) が
    pop(S) 範囲 (865/687 bit) に圧倒され、argmax が単純な密度順位付けに退化する
  - 詳細分析: `experiment-161-github-rust/results/not_and_analysis.md`

## 仮説検証サマリー

| 仮説 | 結果 |
|------|------|
| AND flat scan は全コーパスで高い一致率を維持する | ✓ Rust 100%, 法律/混合 87.5% |
| NOT_Q は AND flat と数学的に等価 | ✓ 確認 (法律/Rust 100%, 混合 93.8%) |
| NAND を argmax 実装すると anti-AND として動作する | ✓ 確認 (全コーパス 0%) |
| AND tree-greedy = AND flat scan | ✗ 否定。tree greedy 50〜56%、flat scan 87〜100% |
| XOR は AND と相補的な失敗パターン | ✓ Hamming 近傍 ≠ overlap 近傍 (12.5%) |
| XNOR は AND とほぼ同等 | ✗ 否定。XNOR は XOR (flat) と等価 = 12.5% |
| NOR は法律コーパスで機能しない | ✓ 全コーパスで 12.5% (普遍的失敗) |
| NOT_AND は文体的補語として機能する | ✗ 否定。密度バイアスに退化 |

## 実験ディレクトリ

| ディレクトリ | コーパス | 結果ファイル |
|------------|---------|-----------|
| `experiment-161-law/` | 法律6法 (685,074 文字) | `results/result.txt` |
| `experiment-161-github-rust/` | GitHub Rust 5リポジトリ (164,133 文字) | `results/result.txt` |
| `experiment-161-github-mixture/` | 法律 + Rust 混合 (849,207 文字) | `results/result.txt` |

各実験は `bash run.sh` で再現可能 (cargo build --release → 実行 → result.txt 書き出し)。
