# 実験No.32-1 実験クラス

> タグ定義は `../tag.md` を参照。

---

## 目標 (Goal)

nibble-gram のハッシュ衝突率を SEEDS=4 多重ハッシュ（4096bit）で低減し、類似度スコアの分解能を向上させる。E55 の天井（51/56）の原因が衝突による情報損失かどうかを検証する。

---

## タグ

```
goal:    goal:hash-design  goal:struct-checker
status:  status:done
method:  method:nibble-gram  method:multi-hash  method:plotters  method:image-crate
result:  result:rejected
```

---

## 関連実験

| 実験番号 | 関係 |
|---------|------|
| E56 | 先行: nibble_hash_matrix 256bit（衝突率・CV確認済み） |
| E55 | 天井 51/56 の突破を目標とする後継 |

---

## メモ・着想

実験56で 256bit の nibble hash matrix が 1D DocBits より精度が低いことを確認。衝突による情報損失が原因と特定。4096bit + SEEDS=4 の多重ハッシュで偽陽性を指数的に減らす設計。

---

## チェックリスト（実験開始前）

- [x] 目標を1文で書いた
- [x] `goal:` タグを1つ以上つけた
- [x] `仮説.md` を書いた
- [x] `conditions.md` を書いた
- [x] 関連実験を確認した
