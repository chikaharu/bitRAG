=== E118-LEAF-REPAIR-OUT-START ===
# E118: Leaf-bracket 整合修復 + rustc verify

コーパス: 200 files from artifacts/bitrag/dataset-rustc-ui/pass

総 leaf 数: 1778

## 修復対象 = Stmt leaf

各試行: ファイル → 同 kind の leaf 1 個を破壊 (" INVALID_TOKEN_XYZ " 挿入)
→ corpus から fingerprint top-1 (kind 固定、自ファイル除外) → 整合修復 → rustc check

| # | file | orig | broken | repaired | note |
|---|------|------|--------|----------|------|
| 1 | auto-instantiate.rs | ✓ | ✗ | ✗ | kept: artifacts/bitrag/experiment-118/work/repaired_1.rs |
| 2 | borrowck-assignment-to-static-mut.rs | ✓ | ✗ | ✗ | kept: artifacts/bitrag/experiment-118/work/repaired_2.rs |
| 6 | constrain-expectation-in-arg.rs | ✓ | ✗ | ✓ | repl_len=10 |
| 13 | issue-121070-let-range.rs | ✗ | ✗ | ✗ | repl_len=10 |
| 14 | issue-21140.rs | ✓ | ✗ | ✓ | repl_len=9 |
| 15 | issue-26339.rs | ✓ | ✗ | ✗ | repl_len=9 |
| 16 | issue-3563-3.rs | ✓ | ✗ | ✓ | repl_len=21 |
| 17 | issue-41888.rs | ✓ | ✗ | ✗ | repl_len=9 |
| 18 | issue-48070.rs | ✓ | ✗ | ✗ | repl_len=11 |
| 19 | issue-6334.rs | ✓ | ✗ | ✓ | repl_len=11 |
| 20 | issue-94923.rs | ✓ | ✗ | ✗ | repl_len=5 |
| 22 | mod_3.rs | ✗ | ✗ | ✗ | repl_len=10 |
| 25 | pub-restricted-path-usage-55376.rs | ✓ | ✗ | ✗ | repl_len=11 |
| 26 | regions-infer-borrow-scope.rs | ✓ | ✗ | ✗ | repl_len=12 |
| 27 | self-type-is-sup-no-eq.rs | ✓ | ✗ | ✓ | repl_len=9 |

**集計 (n=15)**
- orig pass:     13/15 = 0.867
- broken pass:   0/15 = 0.000 (期待 ≈ 0)
- **repaired**:  5/15 = **0.333**

## 修復対象 = Brace leaf

各試行: ファイル → 同 kind の leaf 1 個を破壊 (" INVALID_TOKEN_XYZ " 挿入)
→ corpus から fingerprint top-1 (kind 固定、自ファイル除外) → 整合修復 → rustc check

| # | file | orig | broken | repaired | note |
|---|------|------|--------|----------|------|
| 0 | alignment-gep-tup-like-1.rs | ✓ | ✗ | ✗ | kept: artifacts/bitrag/experiment-118/work/repaired_0.rs |
| 1 | auto-instantiate.rs | ✓ | ✗ | ✓ | repl_len=23 |
| 2 | borrowck-assignment-to-static-mut.rs | ✓ | ✗ | ✗ | kept: artifacts/bitrag/experiment-118/work/repaired_2.rs |
| 3 | cfg-macros-foo.rs | ✓ | ✗ | ✓ | repl_len=9 |
| 4 | clone-with-exterior.rs | ✓ | ✗ | ✓ | repl_len=31 |
| 6 | constrain-expectation-in-arg.rs | ✓ | ✗ | ✗ | repl_len=9 |
| 7 | deriving-via-extension-struct.rs | ✓ | ✗ | ✓ | repl_len=45 |
| 11 | generic_trait.rs | ✓ | ✗ | ✓ | repl_len=6 |
| 14 | issue-21140.rs | ✓ | ✗ | ✓ | repl_len=17 |
| 15 | issue-26339.rs | ✓ | ✗ | ✓ | repl_len=8 |
| 16 | issue-3563-3.rs | ✓ | ✗ | ✗ | repl_len=45 |
| 18 | issue-48070.rs | ✓ | ✗ | ✓ | repl_len=8 |
| 20 | issue-94923.rs | ✓ | ✗ | ✗ | repl_len=17 |
| 24 | out-of-scope.rs | ✓ | ✗ | ✓ | repl_len=6 |
| 26 | regions-infer-borrow-scope.rs | ✓ | ✗ | ✓ | repl_len=12 |
| 29 | thir-tree-field-expr-index.rs | ✓ | ✗ | ✗ | repl_len=23 |

**集計 (n=16)**
- orig pass:     16/16 = 1.000
- broken pass:   0/16 = 0.000 (期待 ≈ 0)
- **repaired**:  10/16 = **0.625**

## 修復対象 = Paren leaf

各試行: ファイル → 同 kind の leaf 1 個を破壊 (" INVALID_TOKEN_XYZ " 挿入)
→ corpus から fingerprint top-1 (kind 固定、自ファイル除外) → 整合修復 → rustc check

| # | file | orig | broken | repaired | note |
|---|------|------|--------|----------|------|
| 0 | alignment-gep-tup-like-1.rs | ✓ | ✗ | ✗ | kept: artifacts/bitrag/experiment-118/work/repaired_0.rs |
| 1 | auto-instantiate.rs | ✓ | ✓ | ✓ | repl_len=11 |
| 2 | borrowck-assignment-to-static-mut.rs | ✓ | ✓ | ✓ | repl_len=11 |
| 4 | clone-with-exterior.rs | ✓ | ✗ | ✗ | repl_len=9 |
| 6 | constrain-expectation-in-arg.rs | ✓ | ✗ | ✗ | repl_len=6 |
| 7 | deriving-via-extension-struct.rs | ✓ | ✗ | ✗ | repl_len=15 |
| 8 | edition-2024-unsafe_op_in_unsafe_fn.rs | ✓ | ✓ | ✓ | repl_len=12 |
| 9 | equal-lifetime-params-ok.rs | ✓ | ✗ | ✗ | repl_len=10 |
| 10 | fn-bare-coerce-to-block.rs | ✓ | ✗ | ✓ | repl_len=6 |
| 11 | generic_trait.rs | ✓ | ✗ | ✗ | repl_len=5 |
| 12 | inert-attr-macro.rs | ✓ | ✗ | ✗ | repl_len=21 |
| 13 | issue-121070-let-range.rs | ✗ | ✗ | ✗ | repl_len=4 |
| 15 | issue-26339.rs | ✓ | ✗ | ✗ | repl_len=20 |
| 16 | issue-3563-3.rs | ✓ | ✗ | ✗ | repl_len=3 |
| 17 | issue-41888.rs | ✓ | ✗ | ✗ | repl_len=3 |
| 18 | issue-48070.rs | ✓ | ✗ | ✓ | repl_len=11 |
| 19 | issue-6334.rs | ✓ | ✗ | ✓ | repl_len=7 |
| 20 | issue-94923.rs | ✓ | ✗ | ✗ | repl_len=6 |
| 21 | macro-pat.rs | ✓ | ✗ | ✗ | repl_len=5 |
| 23 | no_implicit_prelude-2021.rs | ✓ | ✗ | ✗ | repl_len=5 |
| 24 | out-of-scope.rs | ✓ | ✗ | ✓ | repl_len=7 |
| 25 | pub-restricted-path-usage-55376.rs | ✓ | ✗ | ✗ | repl_len=5 |
| 26 | regions-infer-borrow-scope.rs | ✓ | ✗ | ✗ | repl_len=5 |
| 27 | self-type-is-sup-no-eq.rs | ✓ | ✗ | ✓ | repl_len=7 |
| 28 | struct-field-empty.rs | ✓ | ✓ | ✓ | repl_len=18 |
| 29 | thir-tree-field-expr-index.rs | ✓ | ✗ | ✗ | repl_len=7 |

**集計 (n=26)**
- orig pass:     25/26 = 0.962
- broken pass:   4/26 = 0.154 (期待 ≈ 0)
- **repaired**:  9/26 = **0.346**

=== E118-LEAF-REPAIR-OUT-END ===
