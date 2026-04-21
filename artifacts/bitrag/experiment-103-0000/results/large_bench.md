# E103-0000 大規模ベンチマーク — dataset-rustc-ui/pass 全件評価

> 実行日: 2026-04-21

## 概要

| 指標 | 値 |
|------|----|
| 発見ファイル数 | 200 |
| 評価ファイル数 | **200** |
| rustc 通過数   | **200** |
| rustc 通過率   | **100.0%** |
| 合計 drop 回数 | 1804 |
| 合計ステップ数 | 2004 |
| 平均 drop/query | 9.02 |
| 平均 steps/query | 10.02 |

## E103 vs E103-0000 比較

| 指標 | E103 (smoke 6件) | E103-0000 (large bench 全件) |
|------|-----------------|-------------------------------|
| pass 率 | 100% (6/6) | 100.0% (200/200) |
| 平均 drop/query | 8.50 | 9.02 |
| 平均 steps/query | 7.00 | 10.02 |

※ E103 の数値は smoke test 6 件のみの実績。大規模比較は E103 large-bench 未実装のため参考値。

スコアリング: E103 = idf²内積 density、E103-0000 = whitened cos_D × density

## 詳細テーブル（先頭 50 件）

| # | file | rustc | iters | drops | init(u/t/f) | kept(u/t/f) |
|---|------|-------|-------|-------|-------------|-------------|
|   1 | `alignment-gep-tup-like-1` | ✓ | 13 | 12 | 6/3/3 | 0/0/0 |
|   2 | `allow-use-behind-cousin-variant` | ✓ | 10 |  9 | 6/3/3 | 0/0/3 |
|   3 | `allowed-warn-by-default-lint` | ✓ | 10 |  9 | 6/3/3 | 1/0/2 |
|   4 | `associated-types-duplicate-binding-in-env-hrtb` | ✓ |  7 |  6 | 6/3/3 | 3/0/3 |
|   5 | `associated-types-normalize-unifield-struct` | ✓ | 12 | 11 | 6/3/3 | 0/0/1 |
|   6 | `associated-types-struct-field-named` | ✓ | 11 | 10 | 6/3/3 | 0/0/2 |
|   7 | `auto-instantiate` | ✓ | 13 | 12 | 6/3/3 | 0/0/0 |
|   8 | `autoref-intermediate-types-issue-3585` | ✓ | 12 | 11 | 6/3/3 | 0/0/1 |
|   9 | `basic-closure-syntax` | ✓ | 11 | 10 | 6/3/3 | 0/0/2 |
|  10 | `bind-by-copy` | ✓ | 13 | 12 | 6/3/3 | 0/0/0 |
|  11 | `bind-by-move-no-guards` | ✓ |  9 |  8 | 6/3/3 | 2/0/2 |
|  12 | `block-generic` | ✓ | 13 | 12 | 6/3/3 | 0/0/0 |
|  13 | `borrowck-assignment-to-static-mut` | ✓ | 12 | 11 | 6/3/3 | 0/0/1 |
|  14 | `borrowck-multiple-borrows-interior-boxes` | ✓ |  9 |  8 | 6/3/3 | 1/0/3 |
|  15 | `borrowck-pat-ref-both-sides` | ✓ | 10 |  9 | 6/3/3 | 0/0/3 |
|  16 | `borrowck-slice-pattern-element-loan-rpass` | ✓ |  1 |  0 | 6/3/3 | 6/3/3 |
|  17 | `bound-normalization` | ✓ | 11 | 10 | 6/3/3 | 0/0/2 |
|  18 | `cargo-feature` | ✓ | 13 | 12 | 6/3/3 | 0/0/0 |
|  19 | `cfg-macros-foo` | ✓ | 13 | 12 | 6/3/3 | 0/0/0 |
|  20 | `cfg-target-vendor` | ✓ |  7 |  6 | 3/3/3 | 0/0/3 |
|  21 | `cfgs-on-items` | ✓ | 12 | 11 | 5/3/3 | 0/0/0 |
|  22 | `clashing-extern-fn-recursion` | ✓ | 13 | 12 | 6/3/3 | 0/0/0 |
|  23 | `class-typarams` | ✓ | 13 | 12 | 6/3/3 | 0/0/0 |
|  24 | `cleanup-arm-conditional` | ✓ | 10 |  9 | 6/3/3 | 1/0/2 |
|  25 | `clone-with-exterior` | ✓ |  1 |  0 | 6/3/3 | 6/3/3 |
|  26 | `closure-calling-parent-fn` | ✓ | 13 | 12 | 6/3/3 | 0/0/0 |
|  27 | `closure-reform` | ✓ | 13 | 12 | 6/3/3 | 0/0/0 |
|  28 | `coherence-projection-ok-orphan` | ✓ |  9 |  8 | 6/3/3 | 1/0/3 |
|  29 | `conditional-drop-10734` | ✓ | 11 | 10 | 6/3/3 | 0/0/2 |
|  30 | `consistent-bindings` | ✓ | 10 |  9 | 6/3/3 | 0/0/3 |
|  31 | `console` | ✓ |  3 |  2 | 3/3/3 | 3/1/3 |
|  32 | `const-enum-struct2` | ✓ | 13 | 12 | 6/3/3 | 0/0/0 |
|  33 | `const-expr-macro` | ✓ | 12 | 11 | 5/3/3 | 0/0/0 |
|  34 | `const-int-conversion-rpass` | ✓ | 13 | 12 | 6/3/3 | 0/0/0 |
|  35 | `const-param-after-const-literal-arg` | ✓ | 10 |  9 | 6/3/3 | 0/0/3 |
|  36 | `const_discriminant` | ✓ | 13 | 12 | 6/3/3 | 0/0/0 |
|  37 | `constrain-expectation-in-arg` | ✓ | 11 | 10 | 6/3/3 | 1/0/1 |
|  38 | `deref-mut-method-through-box` | ✓ | 10 |  9 | 6/3/3 | 1/0/2 |
|  39 | `deriving-clone-enum` | ✓ | 13 | 12 | 6/3/3 | 0/0/0 |
|  40 | `deriving-cmp-generic-struct-enum` | ✓ | 11 | 10 | 6/3/3 | 0/0/2 |
|  41 | `deriving-copyclone` | ✓ | 13 | 12 | 6/3/3 | 0/0/0 |
|  42 | `deriving-enum-single-variant` | ✓ | 10 |  9 | 6/3/3 | 0/0/3 |
|  43 | `deriving-via-extension-struct` | ✓ | 13 | 12 | 6/3/3 | 0/0/0 |
|  44 | `doc-test-attr-pass` | ✓ | 13 | 12 | 6/3/3 | 0/0/0 |
|  45 | `drop_order_let_chain` | ✓ | 13 | 12 | 6/3/3 | 0/0/0 |
|  46 | `dropck_traits` | ✓ | 13 | 12 | 6/3/3 | 0/0/0 |
|  47 | `dst-coercions` | ✓ | 10 |  9 | 6/3/3 | 0/0/3 |
|  48 | `dyn-dispatch-do-not-mix-normalized-and-unnormalized` | ✓ | 10 |  9 | 6/3/3 | 0/0/3 |
|  49 | `edition-2024-unsafe_op_in_unsafe_fn` | ✓ | 13 | 12 | 6/3/3 | 0/0/0 |
|  50 | `elided` | ✓ |  9 |  8 | 6/3/3 | 2/0/2 |

*... 残り 150 件は large_bench.tsv を参照 ...*
