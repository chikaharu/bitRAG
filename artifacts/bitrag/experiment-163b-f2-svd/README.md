# E163b: F2 Smith Normal Form (GF(2) 上 SVD)

## 目的

bitmap 行列 `A ∈ GF(2)^{NSEG×V}` (NSEG=8, V=65536) について GF(2) 上の Smith
標準形 `A = U · D · V^T` を、word-parallel u64 XOR / u8 mask / usize index
のみで計算する。浮動小数演算は一切なし (`run.sh` で `f32`/`f64`/`as f64` を
非コメント行から grep し、ヒットがあれば exit 2)。

これは E163 SVD 4 本立ての (b)。最終目標である「謎のアセンブラ」の
Layer 1→2 で必要となる **atomic 命令の独立基底 (rank 個の B_k)** と、
**それを作る原 leaf XOR mask (U_k)** を直接出力する。

## 入出力

- 入力: 法律 6 法 / GitHub Rust / 混合 の 3 コーパス
  各コーパスを NSEG=8 等分し、4-gram FNV ハッシュで V=65536-bit bitmap に投影
- 出力: `results/result.txt`
  - 手作り 4 行行列での Smith form self-test (rank=3, dep=leaves{0,1,2} 期待)
  - 各コーパスの `rank(A)`、Smith D の対角 (= rank 個の 1)
  - rank 個の atomic basis B_k (V-bit) と U_k (原 leaf 集合の XOR mask)
  - **U 側検証**: `U_basis · leaves == basis` および 零行 dep の `XOR == 0`
  - **V 側検証 (per-corpus)**: `col_xor_ops` を basis に適用すると
    各行 k は **元の列座標における** `pivot_cols[k]` にのみ 1 を持つ
    (= pivot 集合上の対角構造) — `verify_diagonal_form` が直接確認
  - **V 側検証 (self-test, 完全な D = [I_rank | 0])**: 上記に加えて
    列順 swap (`pivot_cols[k] ↔ k`, k=0..rank-1) を順次適用し、結果が
    厳密に `[I_rank | 0]` (rank×V 対角) に一致することを assert
  - 256 種の n-gram 列 signature (u8) の頻度上位 10
  - F2-dependency 例 ≥ 4 件 (同一 sig ペア + sig 三つ組)

## 実行
```bash
./run.sh
# results/result.txt が生成される
```

## アルゴリズム (フル両側演算: 行 + 列)

### 1. 行操作 (U) — word-parallel F2 RREF

```
a[0..NSEG] ← leaves; u[i] ← (1 << i)
basis ← []
for i in 0..NSEG:
    for k in 0..len(basis):
        if test_bit(a[i], pivot_cols[k]):
            a[i] ^= basis[k]            // u64 word-parallel XOR
            u[i] ^= u_basis[k]
    match first_set(a[i]):
        Some(c) → basis.push(a[i]); u_basis.push(u[i]); pivot_cols.push(c)
        None    → dep_masks.push(u[i])    // 零行 = leaf F2-dependency

// back-substitution: 完全 RREF
for k in (0..rank).rev():
    for prev in 0..k:
        if test_bit(basis[prev], pivot_cols[k]):
            basis[prev] ^= basis[k]
            u_basis[prev] ^= u_basis[k]
```

`U_basis` は `rank × NSEG` GF(2) 行列を u8 配列で保持。零行を生んだ `u[i]` が
原 leaf の F2-dependency (XOR=0 となる leaf 集合)。

### 2. 列操作 (V) — 明示的に追跡

V は 2 部構成:
1. **列順 swap (P)**: `pivot_cols[k] ↔ k` (k = 0..rank-1) で pivot を先頭に揃える
2. **列 XOR ops**: 各 pivot 列 `pivot_cols[k]` を、`basis[k]` 中で 1 が立つ
   非 pivot 列 `j` に対して `col_j ← col_j XOR col_pivot_cols[k]` を発行

これらを順に適用すると、行 k は `pivot_cols[k]` 以外の列で全て 0 となる。
`verify_diagonal_form` は **col_xor_ops のみ** を replay して
「各行 k が pivot_cols[k] にのみ 1 を持つ」(= 元座標での pivot 集合上の対角)
を per-corpus で確認する。
**完全な canonical form D = [I_rank | 0]** (列を 0..rank-1 に並び替えた後の
rank×V 対角) は、self-test (`smith_self_test` 内 検証 3) で
`col_xor_ops` → 列順 swap (`pivot_cols[k] ↔ k`) を順次 replay し
assert! で保証する。

V を `V × V` 密行列として materialize するとサイズ V² = 4 GiB のため、
**列 XOR ops の列挙** (法律 194,846 個 / Rust 57,442 個 / 混合 217,121 個) と
**列順 swap (rank=8 個)** だけを保持する。これで V の作用は完全に再現可能で
あり、検証関数で `D` の構造を直接確認している。

### 3. Self-test (smith_self_test)

手作り 8×V 行列で既知の Smith 標準形を生成・検証:
```
leaf0 = 0b0000_1111   leaf1 = 0b0011_0000   leaf2 = leaf0 XOR leaf1
leaf3 = 1 << 8        leaf4..7 = 0
期待: rank=3, dep_masks に 0b0000_0111 (= leaves{0,1,2}) を含む
```
実行結果: rank=3 ✓, dep に 0x07 ✓, U·leaves==basis ✓, V→対角 ✓
(空 leaf 4..7 の自明な dep 0x10/0x20/0x40/0x80 も同時に検出される)

## 結果サマリ (3 コーパス)

| コーパス | chars | leaves popcount 合計 | rank(A) | 列 XOR ops 数 | sig=0x00 列数 |
|---------|-------|---------------------|---------|--------------|---------------|
| 法律 6 法 | 685,074 | 170,585 | **8 (full)** | 194,846 | 8,954 |
| GitHub Rust | 164,128 | 41,784 | **8 (full)** | 57,442 | 45,105 |
| 混合 (法律+Rust) | 849,203 | 184,135 | **8 (full)** | 217,121 | 6,218 |

すべて `pop(D) = rank(A) = 8`、U 側検証 ✓、V 側検証 (真の対角) ✓。

## Atomic basis (parity-independent basis vectors)

完全 RREF 後の各 B_k と、それを構成する原 leaf 集合 U_k (XOR mask)。
基底自体は RREF 経路に依存するが、`span(B_k) = span(leaves)` と
`U_k mask が正確に B_k を生む` ことは検証済み。

### 法律 6 法

| k | pivot_col | popcount(B_k) | U_k hex | U_k = 原 leaf 集合 |
|--:|----------:|--------------:|:--------|:-------------------|
| 0 | 0  | 24,565 | 0x01 | {0} |
| 1 | 2  | 17,666 | 0x40 | {6} |
| 2 | 5  | 28,395 | 0x26 | {1,2,5} |
| 3 | 1  | 26,519 | 0xc8 | {3,6,7} |
| 4 | 4  | 27,395 | 0xd8 | {3,4,6,7} |
| 5 | 6  | 17,764 | 0xc0 | {6,7} |
| 6 | 8  | 28,074 | 0x62 | {1,5,6} |
| 7 | 10 | 24,476 | 0x82 | {1,7} |

### GitHub Rust

| k | pivot_col | popcount(B_k) | U_k hex | U_k = 原 leaf 集合 |
|--:|----------:|--------------:|:--------|:-------------------|
| 0 | 24 | 4,916 | 0x01 | {0} |
| 1 | 7  | 6,321 | 0x03 | {0,1} |
| 2 | 2  | 6,949 | 0x09 | {0,3} |
| 3 | 14 | 8,607 | 0x0d | {0,2,3} |
| 4 | 15 | 7,724 | 0x11 | {0,4} |
| 5 | 11 | 8,869 | 0x29 | {0,3,5} |
| 6 | 4  | 7,018 | 0x48 | {3,6} |
| 7 | 16 | 7,046 | 0x88 | {3,7} |

### 混合 (法律+Rust)

| k | pivot_col | popcount(B_k) | U_k hex | U_k = 原 leaf 集合 |
|--:|----------:|--------------:|:--------|:-------------------|
| 0 | 0  | 30,040 | 0x65 | {0,2,5,6} |
| 1 | 2  | 20,611 | 0x20 | {5} |
| 2 | 7  | 24,521 | 0x04 | {2} |
| 3 | 1  | 26,900 | 0xc8 | {3,6,7} |
| 4 | 6  | 29,430 | 0x64 | {2,5,6} |
| 5 | 5  | 29,792 | 0x56 | {1,2,4,6} |
| 6 | 10 | 29,318 | 0x74 | {2,4,5,6} |
| 7 | 4  | 26,517 | 0xa0 | {5,7} |

## 観察

1. **3 コーパスすべてで full rank (rank = 8)**: 8 leaf bitmap は GF(2) 上で
   線形独立 → 「leaf 部分集合の XOR が 0」となる原 leaf 間 F2-dependency は
   存在しない。これは natural data のスパース性 + V=65536 の余裕を反映。
2. **Rust corpus は sig=0x00 列が 45,105 / 65,536 ≈ 68.8%**: 法律の 13.7%
   に対し桁違いに多い。Rust の語彙的多様性が低く、4-gram ハッシュが当たる
   位置が限定されている。
3. **混合コーパスは sig=0x7F (leaf 0..6 出現, leaf 7 のみ欠落) が優勢**:
   leaf 7 は混合コーパス末尾 (= Rust 部分) なので、法律由来の高頻度 4-gram
   が leaf 0..6 を埋め leaf 7 で欠ける構造。
4. **n-gram 列の F2-dependency は signature 重複により大量に存在**:
   256 sig しか可能でない一方 V=65536 列 → 平均 256 列/sig がペアワイズに
   F2-dependent。

## Atomic basis B_k の役割 (謎のアセンブラ Layer 1→2)

- 原 leaf = "観測された bit パターン (= 仮想命令の効果)"
- atomic basis B_k = "互いに独立な atomic 命令の出力パターン候補"
- U_k mask = "atomic 命令を作るために組み合わせる原命令集合"
- 列操作 V = "ビット位置の役割を atomic 命令に対応させる decoder"

E163c (Boolean SVD) と E163d (Tropical SVD) は、同じ leaves 行列に対して
違う代数で同様の分解を行う。3 通りの分解が一致する atomic basis があれば、
それが「謎のアセンブラ」の真の基底命令となる候補。

## 浮動小数なしの保証

- `run.sh` 内で `grep -vE '^\s*//' src/main.rs | grep -nE '\bf32\b|\bf64\b|as f32|as f64'`
  を実行し、ヒットがあれば exit 2
- 全ての加算 / 乗算は u64 (XOR / AND) または u8 (mask) で実行
- 比較・カウントは u32 popcount (`u64::count_ones()`)
