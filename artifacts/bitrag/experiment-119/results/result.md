=== E119-ITEM-OUT-START ===
# E119: item を階層 leaf に抽象化、子 leaf fp の Merkle (rotate-XOR) 集約 1024 bit

コーパス: 200 files

## item 件数・kind 別

| Kind | count | avg children | avg len(byte) |
|------|-------|--------------|---------------|
| Use | 55 | 0.16 | 22 |
| Type | 321 | 1.73 | 96 |
| Fn | 350 | 2.55 | 155 |

## Part A: item top-1 検索 (file-out)

総 item: 726

| 帯 | kind-hits | kind-rate |
|----|-----------|-----------|
| all 4 帯 | 712 | 0.981 |
| 0:content(子集約) | 307 | 0.423 |
| 1:child(子band1集約) | 321 | 0.442 |
| 2:path(item-self) | 726 | 1.000 |
| 3:struct(child histo) | 713 | 0.982 |

## Part B: item 単位修復 + rustc verify

各試行: ファイル → 同 kind の item 1 個を破壊
(破壊方法: item 内部全体を ' INVALID_ITEM_BODY ' で置換、ただし最外 { } は残す)
→ corpus から item-fp top-1 (kind 固定、自ファイル除外)
→ 元 item を検索 item の bytes で完全置換 → rustc check

### 修復対象 kind = Type

| # | file | orig | broken | repaired | repl_kind |
|---|------|------|--------|----------|-----------|
| 0 | alignment-gep-tup-like-1.rs | ✓ | ✗ | ✗ | len=27 |
| 4 | deriving-copyclone.rs | ✓ | ✗ | ✗ | len=124 |
| 5 | enum-discr.rs | ✓ | ✗ | ✗ | len=1 |
| 7 | import-after-macro-expand-3.rs | ✓ | ✗ | ✗ | len=1 |
| 8 | issue-18809.rs | ✓ | ✗ | ✗ | len=41 |
| 9 | issue-26339.rs | ✓ | ✗ | ✗ | len=30 |
| 14 | normalize-param-env-3.rs | ✗ | ✗ | ✗ | len=1 |
| 15 | pub-restricted-path-usage-55376.rs | ✓ | ✗ | ✗ | len=64 |
| 17 | struct-variant-field-visibility.rs | ✓ | ✗ | ✗ | len=41 |
| 18 | ufcs-type-params.rs | ✓ | ✗ | ✗ | len=41 |

**集計 (n=10)** orig=0.900, broken=0.000, **repaired=0.000**

### 修復対象 kind = Fn

| # | file | orig | broken | repaired | repl_kind |
|---|------|------|--------|----------|-----------|
| 0 | alignment-gep-tup-like-1.rs | ✓ | ✗ | ✗ | len=154 |
| 1 | bind-by-move-no-guards.rs | ✓ | ✗ | ✗ | len=437 |
| 2 | cfgs-on-items.rs | ✗ | ✗ | ✗ | len=3 |
| 3 | console.rs | ✓ | ✗ | ✓ | len=0 |
| 4 | deriving-copyclone.rs | ✓ | ✗ | ✗ | len=154 |
| 5 | enum-discr.rs | ✓ | ✗ | ✗ | len=13 |
| 6 | fn-bare-coerce-to-block.rs | ✓ | ✗ | ✗ | len=13 |
| 7 | import-after-macro-expand-3.rs | ✓ | ✗ | ✓ | len=0 |
| 8 | issue-18809.rs | ✓ | ✗ | ✓ | len=0 |
| 9 | issue-26339.rs | ✓ | ✗ | ✗ | len=42 |
| 10 | issue-40510-2.rs | ✓ | ✗ | ✗ | len=42 |
| 11 | issue-51351.rs | ✓ | ✗ | ✗ | len=21 |
| 12 | issue-94923.rs | ✓ | ✗ | ✗ | len=82 |
| 14 | normalize-param-env-3.rs | ✗ | ✗ | ✗ | len=0 |
| 15 | pub-restricted-path-usage-55376.rs | ✓ | ✗ | ✓ | len=0 |
| 16 | return-from-closure.rs | ✓ | ✗ | ✗ | len=42 |
| 17 | struct-variant-field-visibility.rs | ✓ | ✗ | ✗ | len=80 |
| 18 | ufcs-type-params.rs | ✓ | ✗ | ✗ | len=13 |
| 19 | vec-matching-fixed.rs | ✓ | ✗ | ✓ | len=0 |

**集計 (n=19)** orig=0.895, broken=0.000, **repaired=0.263**

=== E119-ITEM-OUT-END ===
