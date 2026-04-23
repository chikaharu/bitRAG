# E183 ℤ で勝つ g を整数重み線形モデルで予測

E182 の構造解析で得られた経験則「pop(doc[g]) rank 1 かつ unique_bits rank 1
の g が ℤ 領域で勝つ (gap>0)」を、整数重み付き線形スコア

    score(g) = w_pop * pop_doc[g] + w_uniq * unique[g] + w_ham * ham_max[g]

として形式化する。f32/f64 を一切用いず i64 のみで構築する点が肝。

## Done
- 4 ケース (法律 NDOC=8, Rust NDOC=16, Mix NDOC=20, Mix NDOC=32) で
  features を抽出
- 整数重み (w_pop, w_uniq, w_ham) を格子探索で決定 (4 ケース 学習)
- 4 ケース 全件 leave-one-out 検証 (prec/recall) — 課題要件 (1〜2 件) を超えて
  4 件全件で実施し、ケース別の汎化挙動を観察できるようにした
- gap>0 g の予測精度 (top-1 / top-2) を ASCII 表で出力
