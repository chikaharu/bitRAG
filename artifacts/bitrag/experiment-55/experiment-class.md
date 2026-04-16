# 実験No.55 実験クラス

> タグ定義は `../tag.md` を参照。

---

## 目標 (Goal)

LLM-less nibble/bit演算のみによる Rust コンパイルエラー自動修正を、5種変異操作と先頭トークン行列スコアで強化し、51/56の天井を確認・記録する。

---

## タグ

```
goal:    goal:struct-checker  goal:scoring
status:  status:done
method:  method:nibble-gram  method:ensemble  method:gd
result:  result:partial
```

---

## 関連実験

| 実験番号 | 関係 |
|---------|------|
| E54 | 先行実験・ensemble28（4変異版） |
| E32-1 | 後継: 4096bit multi-hash で天井突破を狙う |
| E57 | 後継: ハッシュ関数の理論的基盤整備 |

---

## メモ・着想

ensemble28（4変異）から CNV変異と先頭トークン4×4行列スコア（δ=0.2）を追加。残り5件はいずれも H=2 で停止しており、nibble-gram類似度の表現力の限界が天井の原因と考えられる。

---

## チェックリスト（実験開始前）

- [x] 目標を1文で書いた
- [x] `goal:` タグを1つ以上つけた
- [x] `仮説.md` を書いた
- [x] `conditions.md` を書いた
- [x] 関連実験を確認した
