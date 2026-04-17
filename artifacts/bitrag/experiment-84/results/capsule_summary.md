# E84 — Object Bit Capsule 検証結果

## §1 プリミティブ検証

- clz4/ctz4/inv4 spot-check (E83 sub1 spec.md §2): OK
- E83 sub1 bit-for-bit 照合 (cls0..cls4): 61/61 ファイル一致
- n4_gram_circ 全グラム ∈ 0..15: 61 ファイル OK

## §2 buggy / gold カプセル比較

| target | buggy_pc | gold_pc | xnor_l1 | xnor_match | buggy_stub_ok | gold_stub_ok |
|---|---|---|---|---|---|---|
| type-ascription | 482 | 512 | 528 | 496 | true | true |
| type-check-defaults | 516 | 466 | 516 | 508 | true | true |
| type-unsatisfiable | 502 | 504 | 554 | 470 | true | true |
| typeid-consistency | 518 | 472 | 520 | 504 | true | true |
| verbose | 518 | 390 | 520 | 504 | true | true |

## §3 全データセット — capsule popcount 分布

| file | bytes | capsule_pc |
|---|---|---|
| binding-assigned-block-without-tail-expression.rs | 465 | 476 |
| cannot-find-wrapper-with-impl-trait.rs | 355 | 472 |
| clarify-error-for-generics-with-default-issue-120785.rs | 379 | 478 |
| closure-with-wrong-borrows.rs | 181 | 402 |
| inherent-impl-primitive-types-error.rs | 658 | 522 |
| issue-100584.rs | 226 | 444 |
| issue-101866.rs | 342 | 436 |
| issue-102598.rs | 263 | 458 |
| issue-103271.rs | 780 | 490 |
| issue-58355.rs | 261 | 446 |
| issue-67690-type-alias-bound-diagnostic-crash.rs | 256 | 456 |
| issue-7607-1.rs | 117 | 366 |
| issue-7607-2.rs | 187 | 412 |
| issue-91268.rs | 195 | 382 |
| issue-94187-verbose-type-name.rs | 535 | 528 |
| missing-let-in-binding-2.rs | 106 | 380 |
| missing-let-in-binding-3.rs | 79 | 354 |
| missing-let-in-binding-4.rs | 80 | 362 |
| missing-let-in-binding.rs | 117 | 392 |
| mutually-recursive-types.rs | 989 | 522 |
| never-type-inference-fail.rs | 122 | 418 |
| option-ref-advice.rs | 303 | 482 |
| recover-from-semicolon-trailing-undefined.rs | 315 | 462 |
| struct-constructor-as-value.rs | 158 | 410 |
| type-alias-bounds.rs | 2374 | 510 |
| type-annotation-needed.rs | 216 | 448 |
| type-arg-out-of-scope.rs | 204 | 452 |
| type-ascription-instead-of-initializer.rs | 131 | 382 |
| type-ascription-instead-of-statement-end.rs | 161 | 362 |
| type-ascription-precedence.rs | 972 | 502 |
| type-ascription-soundness.rs | 459 | 468 |
| type-ascription-with-fn-call.rs | 114 | 360 |
| type-ascription.rs | 958 | 482 |
| type-check-defaults.rs | 979 | 516 |
| type-dependent-def-issue-49241.rs | 174 | 398 |
| type-error-break-tail.rs | 133 | 364 |
| type-mismatch-multiple.rs | 290 | 444 |
| type-mismatch-same-crate-name.rs | 1507 | 502 |
| type-mismatch.rs | 2846 | 510 |
| type-name-basic.rs | 3080 | 516 |
| type-parameter-defaults-referencing-Self-ppaux.rs | 453 | 452 |
| type-parameter-defaults-referencing-Self.rs | 244 | 456 |
| type-parameter-names.rs | 697 | 490 |
| type-params-in-different-spaces-1.rs | 593 | 510 |
| type-params-in-different-spaces-2.rs | 368 | 438 |
| type-params-in-different-spaces-3.rs | 111 | 362 |
| type-path-err-node-types.rs | 660 | 508 |
| type-recursive-box-shadowed.rs | 215 | 424 |
| type-recursive.rs | 439 | 492 |
| type-shadow.rs | 156 | 392 |
| type-unsatisfiable.rs | 1216 | 502 |
| typeid-consistency.rs | 3534 | 518 |
| unit-type-basic-usages.rs | 167 | 378 |
| usize-no-generic-arguments.rs | 177 | 416 |
| verbose.rs | 407 | 518 |
| wrong-call-return-type-due-to-generic-arg.rs | 710 | 524 |
| type-ascription.rs | 634 | 512 |
| type-check-defaults.rs | 455 | 466 |
| type-unsatisfiable.rs | 842 | 504 |
| typeid-consistency.rs | 3982 | 472 |
| verbose.rs | 121 | 390 |

集計: n=61 min=354 max=528 mean=450.7

## §4 生成 stub 例 (buggy capsule)

### type-ascription

```rust
#[derive(Debug, Clone)]
pub struct s_derofiho {
    pub f0: i8,
    pub f1: usize,
    pub f2: f64,
    pub f3: f64,
}
```

### type-check-defaults

```rust
pub fn s_pumibopu(a0: i32, a1: f32) -> isize { 0 }
```

### type-unsatisfiable

```rust
pub fn s_gukapiro(a0: (), a1: usize, a2: i64, a3: bool) -> usize { 0 }
```

### typeid-consistency

```rust
pub fn s_pudijiku(a0: u32) -> f64 { 0.0 }
```

### verbose

```rust
pub fn s_horegika(a0: &[u8], a1: f32, a2: i16, a3: &[u8]) -> f64 { 0.0 }
```

