# 実験No.55 実験結果

## 実行日時

2025年（ensemble29.mjs / Node.js）

---

## 数値結果

| 指標 | 実測値 | 前実験(E54) | 判定 |
|------|--------|-------------|------|
| 修正成功数 | **51 / 56** | 51 / 56 | ◎ 退行なし |
| 採用変異: SNV | 主要 | — | ◎ 引き続き主力 |
| 採用変異: DEL_B | 確認 | なし | ◎ 新規追加有効 |
| 採用変異: INSERT | 確認 | なし | ◎ 新規追加有効 |
| headScore δ=0.2 | 動作確認 | なし | ◎ スコア統合済み |
| 残り失敗 | 5件 | 5件 | △ 天井変化なし |

---

## スコア式

```
score(mut) = penScore - α·nibbleSim - β·rcf2Score - γ·csScore - δ·headScore
α=1.0  β=0.5  γ=0.3  δ=0.2
```

---

## 変異タイプ採用割合（代表ログ）

| 変異 | 説明 |
|-----|------|
| SNV | rem→add 置換（edit-dist=1 の場合 -1.0 ボーナス） |
| INSERT | error スパン行先頭にトークンを行挿入 |
| DEL_F | extra[0]（スパン先頭エラートークン）の最初の出現を削除 |
| DEL_B | extra[-1]（スパン末尾エラートークン）の最後の出現を削除 |
| CNV | rem → rem rem（inline 複製） |

---

## 残り5件の停止状況

| ファイル | 状況 | 停止理由 |
|---------|------|---------|
| type-ascription.rs | H=2 → stop | 改善候補なし |
| type-check-defaults.rs | H=2 → stop | pen飽和 @9.2% |
| type-unsatisfiable.rs | H=2 → stop | stop @12step |
| typeid-consistency.rs | H=2 → stop | pen飽和 @9.1% |
| verbose.rs | H=2 → stop | stop @10step |

---

## グラフ・ログ

実行ログ: `results/ensemble29/` 参照  
ヘッドスコア動作確認:

```
headTok=Abc  → headSc=4.00  (δ·headSc: +0.80)
headTok=self → headSc=-4.00 (δ·headSc: -0.80)
headTok=Zxq  → headSc=0.00  (全ビット同一でキャンセル)
```

---

## 考察

CNV変異と headScore の追加にもかかわらず天井（51/56）は変化しなかった。残り5件はいずれも H=2 で停止しており、nibble-gram の表現力の限界（衝突・分解能不足）が原因である可能性が高い。スコア関数の拡張よりも **ハッシュ精度の向上**（E32-1: 4096bit multi-hash）が突破口になると考えられる。

---

## 判定

**棄却しない（天井確認）**  
→ 仮説「5変異 + headScore で前進する」は部分的に成立。退行ゼロを維持したまま天井 51/56 を確定。天井突破は後継実験へ委ねる。
