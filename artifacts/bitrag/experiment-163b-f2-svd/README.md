# E163b: F2 Smith Normal Form (GF(2) 上 SVD)

## 目的

bitmap 行列 `A ∈ GF(2)^{NSEG×V}` (NSEG=8, V=65536) について GF(2) 上の Smith
標準形 `A = U·D·V^T` を XOR Gaussian elimination のみで計算する。
浮動小数演算は一切なし、bit 列演算は全て u64 word-parallel。

これは E163 SVD 4 本立ての (b) に相当する。
最終目標である「謎のアセンブラ」(E163 群の終点) では、原 leaf bitmap を
"原始演算子の出力" とみなし、それらを XOR で線形結合した **atomic 命令の独立基底**
を構築する必要がある。F2-SVD の Smith 標準形は、この独立基底集合の最初の候補を
直接与える。

## 入出力

- 入力: 法律 6 法 / GitHub Rust / 混合 の 3 コーパス
  各コーパスを NSEG=8 等分し、4-gram FNV ハッシュで V=65536-bit bitmap に投影
- 出力: `results/result.txt`
  - 各コーパスの `rank(A)`、Smith D の対角 (= rank 個の 1)
  - rank 個の atomic basis B_k (V-bit) と U_k (原 leaf 集合の XOR mask)
  - `U_basis · leaves == basis` の直接検証 (XOR=0 dependency も同時検証)
  - 256 種の n-gram 列 signature (u8) の頻度上位 10
  - 同一 signature ペアおよび signature 三つ組による F2-dependency 例 ≥ 4 件

## 実行
```bash
./run.sh
# results/result.txt が生成される
```

## アルゴリズム (word-parallel F2 行簡約)

```
a[0..NSEG] ← leaves
u[i] ← (1 << i)             // 原 leaf の XOR マスク
basis ← []
for i in 0..NSEG:
    // 既存 pivot で a[i] の対応列をゼロ化
    for k in 0..len(basis):
        if test_bit(a[i], pivot_col[k]):
            a[i] ^= basis[k]            // u64 word-parallel XOR
            u[i] ^= u_basis[k]          // 8-bit XOR
    // 新しい先頭 1 を pivot として採用
    match first_set(a[i]):
        Some(c) → basis.push(a[i]); u_basis.push(u[i]); pivot_cols.push(c)
        None    → dep_masks.push(u[i])    // 零行 = leaf F2-dependency
```

`U_basis` (rank × NSEG GF(2) 行列) は単に u8 配列として保持する。
零行を生んだ `u[i]` は「その leaf 部分集合の XOR が 0」を意味し、
原 leaf の F2-dependency をそのまま与える。

## 結果サマリ (3 コーパス)

| コーパス | chars | leaves popcount 合計 | rank(A) | sig=0x00 列数 | sig=0xFF (or 0x7F) 列数 |
|---------|-------|---------------------|---------|---------------|------------------------|
| 法律 6 法 | 685,074 | 170,585 | **8 (full)** | 8954 | 1835 (sig=0xFF) |
| GitHub Rust | 164,128 | 41,784 | **8 (full)** | 45105 | 345 (sig=0xFF) |
| 混合 (法律+Rust) | 849,203 | 184,135 | **8 (full)** | 6218 | 1635 (sig=0x7F, leaf 0..6) |

すべて `pop(D) = rank(A) = 8`、`U_basis · leaves == basis` 検証 ✓、零行 dep の
XOR == 0 検証 ✓。

### 観察

1. **3 コーパスすべてで full rank (rank=8)**: 8 つの leaf bitmap は GF(2) 上で
   線形独立 → 「leaf 部分集合の XOR が 0」となる原 leaf 間 F2-dependency は存在
   しない。これは natural data のスパース性 + V=65536 の余裕により予想通り。
2. **GitHub Rust は sig=0x00 列が 45,105 / 65536 ≈ 68.8%**: 法律の 13.7% に対し
   桁違いに多い。Rust コーパスの語彙的多様性が低く、4-gram ハッシュが当たる
   位置が限定されることを反映。
3. **混合コーパスでは sig=0xFF (全 leaf 出現) より sig=0x7F (leaf 0..6 出現,
   leaf 7 のみ欠落) のバケットが優勢**: leaf 7 は混合コーパスの末尾 = Rust 部分
   なので、法律由来の高頻度 4-gram は leaf 0..6 を埋め leaf 7 で欠ける構造。
4. **n-gram 列の F2-dependency は signature 重複により大量に存在**: 256 種の
   signature しか可能でない一方で V=65536 列あるため、平均 256 列/sig が
   ペアワイズに F2-dependent (XOR=0)。

## Atomic basis B_k の役割

各 B_k = U_k mask が指す原 leaf 部分集合の XOR (V-bit ベクトル) で、
`{B_0, …, B_{rank-1}}` は GF(2) 上の `span(leaves)` の基底をなす。

最終目標の「謎のアセンブラ」Layer 1→2 において:
- 原 leaf = "観測された bit パターン (= 仮想命令の効果)"
- atomic basis B_k = "互いに独立な atomic 命令の出力パターン候補"
- U_k mask = "atomic 命令を作るために組み合わせる原命令集合"

E163b で計算される U_k は次層で再利用される設計を前提としている。

## 浮動小数なしの保証

- `run.sh` 内で `grep -vE '^\s*//' src/main.rs | grep -nE '\bf32\b|\bf64\b|as f32|as f64'`
  を実行し、ヒットがあれば exit 2
- 全ての加算 / 乗算は u64 (XOR / AND) または u8 (mask) で実行
- 比較・カウントは u32 popcount (64-bit `count_ones()`)
