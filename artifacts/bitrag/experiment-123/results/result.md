=== E123-NHM-BLOOM-OUT-START ===
# E123: nibble_hash_matrix を bloom 用途に再導入

背景:
  - E122 で 子 hash の hex 埋込 + u4×4 nibble window が修復 0.667 (E118 .625 超)
  - 子 hash は 256bit FNV bloom を 64bit に fold した「カジュアル」hash
  - E56-E57 で nibble_hash_matrix は Avalanche 49.56%, 衝突率 1.002×理論上界
  - これを子 hash と親 bloom に再導入し、理論強度を bloom に直結

コーパス: 200 files, 総 leaf: 1778
親 (Stmt 子持ち Brace): 66

## Part S: 子 hash 関数の衝突率実測 (≥4byte leaf 最大 2000 件)

E57 では 2byte 入力で 1.002×理論上界。実コードの leaf content (>= 4byte) で実測:

| 子 hash | bits | 出力 distinct | 衝突率 |
|---------|------|---------------|--------|
| hex_fold64 (E122 旧) | 64 | 1015 | 0.32513 |
| hex_nhm16 | 16 | 1014 | 0.32580 |
| hex_nhm32 | 32 | 1020 | 0.32181 |
| hex_nhm64 | 64 | 1020 | 0.32181 |

## Part A: 親 Brace top-1 path 検索 (file-out)

| 名前 | path-rate | same-content-rate | bits/leaf | ms/q |
|------|-----------|-------------------|-----------|------|
| NoEmbed (基準=E116Plain) | 0.742 | 0.121 | 256 | 0.00 |
| B0 FNV-fold64 + byte n4 (E122) | 0.667 | 0.121 | 256 | 0.00 |
| B0 FNV-fold64 + u4x4    (E122 最強) | 0.742 | 0.121 | 256 | 0.00 |
| NHM16 + byte n4 | 0.652 | 0.121 | 256 | 0.00 |
| NHM16 + u4x4 ★本命1 | 0.727 | 0.121 | 256 | 0.00 |
| NHM32 + u4x4 | 0.652 | 0.121 | 256 | 0.00 |
| NHM64 + u4x4 | 0.682 | 0.121 | 256 | 0.00 |
| NHM16 + NHM-bloom ★本命2 (pure) | 0.758 | 0.121 | 256 | 0.00 |
| NHM64 + NHM-bloom | 0.758 | 0.121 | 256 | 0.00 |

## Part B: 親 Brace 修復 + rustc verify

| 名前 | n | orig | broken | **repaired** |
|------|---|------|--------|--------------|
| NoEmbed (基準=E116Plain) | 6 | 1.000 | 0.000 | **0.500** |
| B0 FNV-fold64 + byte n4 (E122) | 6 | 1.000 | 0.000 | **0.500** |
| B0 FNV-fold64 + u4x4    (E122 最強) | 6 | 1.000 | 0.000 | **0.667** |
| NHM16 + byte n4 | 6 | 1.000 | 0.000 | **0.500** |
| NHM16 + u4x4 ★本命1 | 6 | 1.000 | 0.000 | **0.333** |
| NHM32 + u4x4 | 6 | 1.000 | 0.000 | **0.333** |
| NHM64 + u4x4 | 6 | 1.000 | 0.000 | **0.333** |
| NHM16 + NHM-bloom ★本命2 (pure) | 6 | 1.000 | 0.000 | **0.500** |
| NHM64 + NHM-bloom | 6 | 1.000 | 0.000 | **0.500** |

=== E123-NHM-BLOOM-OUT-END ===
