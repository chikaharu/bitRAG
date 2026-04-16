# E60 実験結果: 中間状態遷移のための語彙探索

## 実験概要

E59の非単調遷移点（距離が増加するステップ）において、
脱出に必要な「語彙」を expansion/shared-only に分類した。
語彙拡張型（外部知識が必要）か、語彙組換型（既存トークンで構成可能）かを判別。

---

## 実験結果

### 語彙ギャップ (closure rate)

| ファイル | gold識別子 | buggy識別子 | 共有 | 新語彙(expansion) | 削除語彙 | closure率 |
|---------|-----------|-----------|------|-----------------|---------|----------|
| type-ascription | 28 | 31 | 28 | 0 | 3 | **100%** |
| type-check-defaults | 27 | 27 | 26 | 1 (`Vec`) | 1 (`String`) | **96%** |
| type-unsatisfiable | 19 | 23 | 19 | 0 | 4 | **100%** |
| typeid-consistency | 57 | 55 | 54 | 3 (`DefaultHasher`,`collections`,`hash_map`) | 1 (`SipHasher`) | **95%** |
| verbose | 10 | 10 | 10 | 0 | 0 | **100%** |

### 非単調遷移点の語彙分類

| ファイル | 変更数 | 非単調数 | expansion必要 | shared-onlyのみ |
|---------|--------|---------|-------------|----------------|
| type-ascription | 23 | 10 | **0** | 10 |
| type-check-defaults | 17 | 9 | **2** | 7 |
| type-unsatisfiable | 13 | 1 | **0** | 1 |
| typeid-consistency | 53 | 15 | **0** | 15 |
| verbose | 4 | 1 | **0** | 1 |

---

## 主要発見

### 1. 語彙拡張は非単調遷移の主原因ではない

最も驚くべき発見: **typeid-consistency は 3 つの expansion トークン（DefaultHasher/collections/hash_map）を必要とするが、15 箇所の非単調遷移はすべて shared-only**。

すなわち:
- gold fix 全体として外部知識（DefaultHasher）が必要
- しかし局所最適に「詰まる」原因は語彙の欠如ではなく、中間状態での評価関数の誤誘導

**5件中4件（type-ascription/type-unsatisfiable/typeid-consistency/verbose）は非単調遷移点で expansion が不要**。
LLM-less の失敗原因は「語彙を知らない」ではなく「評価関数が中間状態を正しく評価できない」。

### 2. 問題の再分類: 語彙問題 vs 評価関数問題

| 問題の種類 | 対象ファイル | 解決策 |
|-----------|-----------|-------|
| **評価関数問題** (shared-only非単調) | type-ascription, type-unsatisfiable, typeid-consistency, verbose | より良い評価関数 / 多段ルックアヘッド |
| **語彙+評価関数問題** (expansion含む非単調) | type-check-defaults (2/9回のみ) | 外部知識 + 評価関数改善 |

### 3. type-unsatisfiable は「もっとも近い」

- closure_rate = 100%（語彙は完全に手持ち）
- 非単調遷移 1 件、shared-only のみ
- かつ step 0 でコンパイル通過（E59より）
- 評価関数を改善すれば LLM-less で解ける可能性が最も高い

### 4. 非単調遷移の実体は「一時的な悪化」

type-ascription の非単調遷移例（step 11→12）:
- d: 35.4 → 46.1（距離が +10.7 増加）
- 原因: ある行を削除すると対応する挿入行がまだ適用されていないため、
  一時的に「コードの半分が gold、半分が buggy」の混在状態になり距離が増加
- 必要な語彙: なし（shared-only）

これは LCS diff の行単位適用に起因する順序依存性であり、
「削除と挿入をペアで適用する」（チャンキング）戦略で回避できる可能性がある。

---

## 結論

**LLM-less 天井突破のための優先課題:**

1. **評価関数の改善**（最優先）: 中間状態での shared-only 非単調遷移を避ける評価関数設計
   - 候補: コンパイラエラーメッセージのテキスト距離 / AST 差分ベース
2. **チャンキング戦略**: 関連する削除・挿入をペアで適用することで中間の悪化を回避
3. **外部語彙注入**（type-check-defaults のみ必要）: `Vec` の発見は比較的容易

---

## 生成物

- `results/summary.md`: 集計表
- `results/*_transitions.png`: 各ファイルの遷移点マップ（赤丸=expansion必要, 橙丸=shared-only, 青線=距離軌跡）
- `results/vocab_overview.png`: 全ファイルの語彙構成棒グラフ（青=shared, 赤=expansion）
