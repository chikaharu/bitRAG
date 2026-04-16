# 実験No.55 実験結果

## 実行日時

2025年（ensemble29.mjs / Node.js）

---

## 数値結果

| 指標 | 実測値 | 前実験(E54) | 判定 |
|------|--------|-------------|------|
| 修正成功数 | **51 / 56** | 51 / 56 | ◎ 退行なし |
| 新規変異(CNV/INSERT) | 動作確認 | なし | ◎ 追加有効 |
| headScore δ=0.2 | 動作確認 | なし | ◎ スコア統合済み |
| 残り失敗 | 5件 | 5件 | △ 天井変化なし |

---

## スコア式

```
score(mut) = penScore - α·nibbleSim - β·rcf2Score - γ·csScore - δ·headScore
α=1.0  β=0.5  γ=0.3  δ=0.2
```

---

## 残り5件 — 停止分析

| ファイル | H | 停止種別 | 詳細 |
|---------|---|---------|------|
| type-ascription.rs | 2 | best=null | 改善候補なし（探索空間が枯渇） |
| type-check-defaults.rs | 2 | best=null | pen飽和 @9.2% → 候補がpenMaskで全滅 |
| type-unsatisfiable.rs | 2 | best=null | INS/DEL_B いずれも H 変化なし |
| typeid-consistency.rs | 2→2 | MAX_STEPS=25 | 25ステップ完走、H=3→2 まで改善するが突破できず |
| verbose.rs | 2 | best=null | stop @10step |

### 停止種別の内訳（T10.2の3条件）

```
(1) H=0 成功          : 51件 ✓
(2) best=null 停止    :  4件 ← type-ascription / type-check-defaults / type-unsatisfiable / verbose
(3) MAX_STEPS=25 停止 :  1件 ← typeid-consistency
```

---

## 停止原因の構造分析

### penスコア飽和（type-check-defaults, type-unsatisfiable）

```
penMask = OR蓄積（単調増加）
penScore = popcount(candidate_bits AND penMask) / popcount(penMask)

penMask が 9% 充填された時点で、
有望な候補が全て penMask に覆われ → bestScore が改善できない状態
```

**原因**: penMask の OR 蓄積は不可逆。一度評価した候補の nibble-gram パターンは
永久にペナルティ対象になる。語彙が狭い（type関連キーワードが少ない）エラーでは
探索空間が枯渇する。

### nibble-gram 表現力の限界（type-ascription, verbose）

```
nibHex('type') と nibHex('typeof') は nibble-gram レベルで高い類似度を持つ
→ これらが同じ penMask ビット位置に落ちやすい
→ 「type系」の候補が一括して排除される
```

**原因**: nibble-gram の粒度（u4）では、意味的に異なるが字面が似たトークン
（type / typeof / type_of / typecheck）が衝突し、正しい候補を一緒に排除してしまう。

### MAX_STEPS到達（typeid-consistency）

```
H: 初期値→3→2 (25ステップ) → 停止
H=2 の壁は越えられるが H=1 への遷移が起きない
```

**原因**: H=2 の状態で nibble-gram 類似度スコアが正しい候補を上位に押し上げる
ほど十分でない。scoreの勾配が平坦になり、SNV/DEL_F/DEL_Bいずれの変異でも
H が 1 に下がらない。

---

## 考察

### 天井の根本原因

**nibble-gram（u4）の分解能不足が共通の根因**である。

3つの停止パターンはすべて「nibble-gram のハッシュが正しい候補を
誤った候補と区別できない」ことに帰着する：

```
penMask飽和  → 衝突により無関係なgramが同じペナルティビットを共有
best=null    → nibble-gram 類似度が正解を上位に押し上げられない
MAX_STEPS    → 勾配が平坦 → 局所最小から抜け出せない
```

### スコア関数拡張の限界

E54→E55 で追加した要素（CNV変異・INSERT変異・headScore δ=0.2）は
**正しい方向だが、分解能不足を補うには不十分**だった。

`headScore` の有効範囲は [-1.6, 1.6]（δ=0.2 × [-8,8]）であり、
nibble-gram 類似度 `nibbleSim` との差 1.0〜2.0 を埋めるには力不足。

### 次のステップ

```
アプローチA: ハッシュ精度向上
  SEEDS=4 × 4096bit → 衝突率を指数的に削減 (E32-1)
  → penMask飽和と衝突問題を直接解決

アプローチB: penMask 設計変更
  スライディングウィンドウ penMask（直近N回のみ蓄積）
  → 探索空間の回復を可能にする (E58)

アプローチC: スコア勾配強化
  headScore を 8×8 行列に拡張 (E59)
  → MAX_STEPS到達（typeid-consistency）への対処
```

---

## 判定

**棄却しない（天井51/56を確定・根本原因を特定）**

nibble-gram(u4)の衝突・分解能不足が天井の根本原因であることを実験的に確認。
スコア関数の拡張ではなく、ハッシュ設計の改善（E32-1）が優先すべき次手。
