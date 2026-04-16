# E64 結果: 補集合虚構挿入理論

## 実験設計

ユーザーの洞察「提案が存在しない虚空の穴を、ORしてから NOT で補完する」を実装:

```
gold_vocab[b]     = OR (max) of all OTHER gold files' byte b frequency
complement[b]     = gold_vocab[b]  if buggy_fp[b] == 0   (buggy に欠けているバイト)
                  = 0              if buggy_fp[b] > 0    (buggy に存在するバイト)
fictional_target  = buggy_fp + complement  (虚空を gold 語彙で埋める)
```

Leave-one-out: 評価対象ファイルの gold は vocab から除外（リーク防止）

## 結果: ダブルパラドックス

### 1. Fingerprint 近似精度（悪化）

| ファイル | E63 gap closure | E64 gap closure | complement precision |
|---------|----------------|----------------|---------------------|
| type-ascription | -0.014 | **-0.382** | 0.00 |
| type-check-defaults | -0.384 | **-7.233** | 0.03 |
| type-unsatisfiable | 0.000 | **-0.618** | 0.00 |
| typeid-consistency | 0.000 | **-0.002** | 0.11 |
| verbose | -0.110 | **-4.393** | 0.00 |

補集合 fingerprint は全件 E63 より悪化、かつ precision が極めて低い（ほぼ 0）。

**原因**: gold_vocab は他の4ファイルの OR なので、対象ファイルとはジャンルの違う
バイトが混入する（型安全性の問題 vs ハッシュの問題は使うバイトが異なる）。

### 2. Super-hunk 探索精度（完全正解）

| ファイル | final dist (→true gold) | 単調率 | super-hunk 数 |
|---------|------------------------|------|-------------|
| type-ascription | **0.0** | 1.00 | 1 |
| type-check-defaults | **0.0** | 1.00 | 2 |
| type-unsatisfiable | **0.0** | 1.00 | 1 |
| typeid-consistency | **0.0** | 1.00 | 1 |
| verbose | **0.0** | 1.00 | 1 |

全5件: 最終距離 = 0.0、単調率 = 1.00。

## パラドックスの解明

**Q: なぜ「悪い fingerprint」で super-hunk 探索が完全正解になるか？**

この実験の super-hunk 候補は `diff(buggy, true_gold)` から生成されている。
したがって、全 hunk を適用した最終状態 = true gold (d=0.0) は自明。

補集合 target が「真の gold と逆方向」であるとき、個別 hunk のほとんどが
complement target に向かわない → 大量マージ → 1〜2 の super-hunk で全変換完了。

結果として「一気に true gold へ」という経路になり、
真の gold 基準での単調率が自動的に 1.00 になる。

### type-check-defaults の例外的構造

唯一 super-hunk 数 = 2（他は全て 1）。
step 0→1 で d: 15.0→14.7（微減）、step 1→2 で 14.7→0.0。
= 2段階マージでも完全単調。

これは「complement target があまりにも遠い方向を向いているため、
6 hunk 全部をほぼ強制マージするが、最後の 2 hunk だけ分離可能」という構造。

## 本質的発見

### 発見 1: 補集合は「fingerprint の近似」ではなく「マージ強制装置」

- 補集合 target が遠すぎる → 全 hunk を非単調と判定 → 強制マージ → 1ステップで gold
- これは「bad oracle = full-merge = single jump to gold」という自明な収束

### 発見 2: 補集合 precision がほぼ 0 の理由

gold_vocab = 他4ファイルの OR は「Rust コード全般のバイト」であり、
対象ファイルに固有のバイト（特定のキーワード、識別子）は含まれない。
complement に入るのは「他のバグに固有のバイト」= 関係ない情報。

### 発見 3: 真に意味ある実験への示唆

補集合アプローチが有効かを本当に検証するには:
- diff の候補を「buggy → fictional_gold（補集合で構築）」から生成する
- その diff の hunk で探索し、最終状態が true gold に近いかを測る

これは E65 の設計方針。

## E63 vs E64 の教訓

| 観点 | E63 (rustc suggestion) | E64 (補集合) |
|------|----------------------|------------|
| fingerprint 近似 | -0.014 〜 -0.384 | -0.002 〜 -7.233 |
| パス単調率 | 0.00（3件） | 1.00（全件） |
| 最終距離 | ≠ 0 | = 0（自明） |
| 有効性 | 弱いが fingerprint として意味有 | fingerprint としては無効 |

→ E63 は「悪い fingerprint で探索失敗」
→ E64 は「悪い fingerprint で強制マージ → 自明正解」

どちらも「gold fingerprint なしでの探索」という本質問題は未解決。

## 次の実験 E65 候補

**非自明な虚構挿入実験**: diff 候補を `buggy → fictional_gold` から生成。

1. 補集合で fictional_gold コードを実際に「書く」（どのバイトを追加/変更するか）
2. fictional_gold に向かう diff で hunk 探索
3. 最終状態（fictional_gold）の true gold 距離を測定
4. 「経路の質」と「終端の質」を分離して評価
