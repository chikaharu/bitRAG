# 実験No.57 実験クラス

> タグ定義は `../tag.md` を参照。

---

## 目標 (Goal)

nibble hash演算（XOR/ROL/ADD）が雪崩効果（Avalanche Effect）を持つことを実験的に確認し、E56の nibbleHashMatrix をユニバーサルハッシュ族として理論的に定式化する。

---

## タグ

```
goal:    goal:hash-design  goal:theory
status:  status:done
method:  method:nibble-gram  method:plotters
result:  result:success
```

---

## 関連実験

| 実験番号 | 関係 |
|---------|------|
| E56 | 先行: nibbleHashMatrix 実装・グリッドCV≈37.2%確認済み |
| E32-1 | 並列: 4096bit multi-hashの実験的評価 |

---

## メモ・着想

E56でハッシュ行列の均一性・独立性は実験的に確認済み（CV≈37.2%, Pearson|r|≤0.05）。E57ではこれを理論的に裏付ける。Avalanche Effectを Rust で測定し、衝突確率の理論的上界を導出する。

---

## チェックリスト（実験開始前）

- [x] 目標を1文で書いた
- [x] `goal:` タグを1つ以上つけた
- [x] `仮説.md` を書いた
- [x] `conditions.md` を書いた
- [x] 関連実験を確認した
