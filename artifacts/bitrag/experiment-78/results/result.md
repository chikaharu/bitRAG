# E78: bitRAG gram-IDF誘導 × コンパイラoracle Rust修正

corpus: 35 ファイル

## 方式

```
(A) IDF²降順: corpus希少gramを多く含むチャンクを先に適用
(B) 行数降順: 変更行数が多いチャンクを先に
(C) diff出現順: 上から順に適用
```

## ファイル別結果

### type-ascription

チャンク数=9  初期エラー=1

**チャンク一覧 (IDF²スコア順):**

| rank | IDF²スコア | 削除行数 | 挿入行数 | 挿入プレビュー |
|------|-----------|---------|---------|---------------|
| 1 | 674.4 | 2 | 2 | `const C1: u8 = 10;` |
| 2 | 643.5 | 3 | 3 | `let a = 1;` |
| 3 | 607.1 | 1 | 1 | `let mut v = arr.iter().cloned().collect:...` |
| 4 | 284.8 | 1 | 1 | `v = vec![1, 2, 3];` |
| 5 | 246.7 | 1 | 1 | `assert_eq!(10 as i32, 10);` |
| 6 | 209.4 | 1 | 1 | `let s = S { a: 10 };` |
| 7 | 192.1 | 1 | 1 | `assert_eq!(b, 1);` |
| 8 | -0.0 | 2 | 0 | `(削除のみ)` |
| 9 | -0.0 | 3 | 0 | `(削除のみ)` |

**エラー数軌跡:**

| チャンク適用数 | IDF²順 | 行数順 | diff順 |
|--------------|--------|--------|--------|
| 0 | 1 | 1 | 1 |
| 1 | 1 | 1 | 1 |
| 2 | 1 | 1 | 10 |
| 3 | 1 | 1 | 8 |
| 4 | 1 | 1 | 7 |
| 5 | 1 | 1 | 6 |
| 6 | 1 | 1 | 5 |
| 7 | 1 | 1 | 2 |
| 8 | 1 | 1 | 1 |
| 9 | 0 | 0 | 0 |

最終: IDF²順=✓ PASS  diff順=✓ PASS

修正済みファイル: `artifacts/bitrag/experiment-78/results/fixed_type-ascription.rs`

グラフ: `artifacts/bitrag/experiment-78/results/errors_type-ascription.png`

### type-check-defaults

チャンク数=6  初期エラー=7

**チャンク一覧 (IDF²スコア順):**

| rank | IDF²スコア | 削除行数 | 挿入行数 | 挿入プレビュー |
|------|-----------|---------|---------|---------------|
| 1 | 722.7 | 2 | 1 | `trait ProjectionPred<T:Iterator<Item=u8>...` |
| 2 | 709.5 | 4 | 3 | `struct WellFormed<Z = Foo<i32, Vec<i32>>...` |
| 3 | 457.8 | 2 | 1 | `struct WhereClause<T=i32>(T) where T: Co...` |
| 4 | 393.8 | 2 | 1 | `trait TraitBound<T:Copy=i32> {}` |
| 5 | 377.2 | 3 | 2 | `trait Super<T> { }` |
| 6 | 279.8 | 2 | 1 | `struct Bounds<T:Copy=i32>(T);` |

**エラー数軌跡:**

| チャンク適用数 | IDF²順 | 行数順 | diff順 |
|--------------|--------|--------|--------|
| 0 | 7 | 7 | 7 |
| 1 | 6 | 5 | 5 |
| 2 | 4 | 4 | 4 |
| 3 | 3 | 3 | 3 |
| 4 | 2 | 2 | 2 |
| 5 | 1 | 1 | 1 |
| 6 | 0 | 0 | 0 |

最終: IDF²順=✓ PASS  diff順=✓ PASS

修正済みファイル: `artifacts/bitrag/experiment-78/results/fixed_type-check-defaults.rs`

グラフ: `artifacts/bitrag/experiment-78/results/errors_type-check-defaults.png`

### type-unsatisfiable

チャンク数=3  初期エラー=1

**チャンク一覧 (IDF²スコア順):**

| rank | IDF²スコア | 削除行数 | 挿入行数 | 挿入プレビュー |
|------|-----------|---------|---------|---------------|
| 1 | 205.1 | 3 | 1 | `use std::ops::Sub;` |
| 2 | -0.0 | 1 | 0 | `(削除のみ)` |
| 3 | -0.0 | 12 | 0 | `(削除のみ)` |

**エラー数軌跡:**

| チャンク適用数 | IDF²順 | 行数順 | diff順 |
|--------------|--------|--------|--------|
| 0 | 1 | 1 | 1 |
| 1 | 2 | 2 | 2 |
| 2 | 1 | 1 | 1 |
| 3 | 1 | 1 | 1 |

最終: IDF²順=1 エラー  diff順=1 エラー

グラフ: `artifacts/bitrag/experiment-78/results/errors_type-unsatisfiable.png`

### typeid-consistency

チャンク数=13  初期エラー=2

**チャンク一覧 (IDF²スコア順):**

| rank | IDF²スコア | 削除行数 | 挿入行数 | 挿入プレビュー |
|------|-----------|---------|---------|---------------|
| 1 | 1570.7 | 3 | 11 | `// Sanity checks: different types have d...` |
| 2 | 1219.4 | 4 | 9 | `// Check projections (iterator types).` |
| 3 | 1197.9 | 2 | 5 | `// Ensure distinct function pointer type...` |
| 4 | 898.9 | 0 | 1 | `// Verify that each type's TypeId matche...` |
| 5 | 755.6 | 0 | 1 | `// Generic helper should give the same T...` |
| 6 | 735.1 | 1 | 2 | `use std::hash::{Hash, Hasher};` |
| 7 | 709.0 | 0 | 1 | `// The re‑exported types must have ide...` |
| 8 | 668.0 | 1 | 1 | `// Verify that TypeId implements Hash co...` |
| 9 | 565.7 | 1 | 4 | `assert_ne!(` |
| 10 | 291.7 | 1 | 1 | `let mut s1 = DefaultHasher::new();` |
| 11 | 277.6 | 1 | 1 | `let mut s2 = DefaultHasher::new();` |
| 12 | -0.0 | 2 | 0 | `(削除のみ)` |
| 13 | -0.0 | 3 | 0 | `(削除のみ)` |

**エラー数軌跡:**

| チャンク適用数 | IDF²順 | 行数順 | diff順 |
|--------------|--------|--------|--------|
| 0 | 2 | 2 | 2 |
| 1 | 2 | 2 | 2 |
| 2 | 2 | 2 | 2 |
| 3 | 2 | 2 | 4 |
| 4 | 2 | 2 | 4 |
| 5 | 2 | 4 | 4 |
| 6 | 4 | 4 | 4 |
| 7 | 4 | 4 | 4 |
| 8 | 4 | 4 | 4 |
| 9 | 4 | 4 | 3 |
| 10 | 3 | 3 | 2 |
| 11 | 2 | 2 | 2 |
| 12 | 2 | 2 | 2 |
| 13 | 2 | 2 | 2 |

最終: IDF²順=2 エラー  diff順=2 エラー

グラフ: `artifacts/bitrag/experiment-78/results/errors_typeid-consistency.png`

### verbose

チャンク数=2  初期エラー=1

**チャンク一覧 (IDF²スコア順):**

| rank | IDF²スコア | 削除行数 | 挿入行数 | 挿入プレビュー |
|------|-----------|---------|---------|---------------|
| 1 | 357.4 | 6 | 1 | `let _: Foo<u32, i32> = Foo { x: 0u32, y:...` |
| 2 | -0.0 | 2 | 0 | `(削除のみ)` |

**エラー数軌跡:**

| チャンク適用数 | IDF²順 | 行数順 | diff順 |
|--------------|--------|--------|--------|
| 0 | 1 | 1 | 1 |
| 1 | 0 | 0 | 1 |
| 2 | 0 | 0 | 0 |

最終: IDF²順=✓ PASS  diff順=✓ PASS

修正済みファイル: `artifacts/bitrag/experiment-78/results/fixed_verbose.rs`

グラフ: `artifacts/bitrag/experiment-78/results/errors_verbose.png`

## 総括

| ファイル | 初期エラー | IDF²最終 | diff順最終 | チャンク数 |
|---------|---------|---------|---------|----------|
| type-ascription | 1 | ✓PASS | ✓PASS | 9 |
| type-check-defaults | 7 | ✓PASS | ✓PASS | 6 |
| type-unsatisfiable | 1 | 1 err | 1 err | 3 |
| typeid-consistency | 2 | 2 err | 2 err | 13 |
| verbose | 1 | ✓PASS | ✓PASS | 2 |

コンパイル通過: 3/5

## 考察

```
buggy→gold の行チャンクを IDF²重み順で適用した場合と
diff出現順 (上から) で適用した場合のエラー数軌跡を比較。

IDF²高チャンク = corpus で稀なgramを多く含む変更
  → 意味的に特殊な構造 (型注釈、trait定義) を先に修正

IDF²低チャンク = 共通gramが多い変更 (コメント行など)
  → 文法エラーに直結しにくい
```
