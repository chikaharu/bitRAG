=== E121-QUAD-OUT-START ===
# E121: NGRAM=4 + dual hash bloom を 4 象限化 → 1024bit

仮説: E116 (256bit) を 1024bit (4 帯) に拡張する 3 通り:
  - **A**: NGRAM={2,4,8,16} 多解像度 各 256bit
  - **B**: NGRAM=4 で 4 つの異なる hash primer 各 256bit
  - **C**: 混合 (NGRAM=4×2 primer + NGRAM=8 + NGRAM=16)

コーパス: 200 files, 総 leaf: 1778

## Part A: leaf top-1 検索 (file-out, 800 query)

| 名前 | bits | kind-rate | path-rate | same-kind-path | ms/q |
|------|------|-----------|-----------|----------------|------|
| E116 (基準)     |  256 | 0.794 | 0.438 | 0.431 | 0.01 |
| E121-A NGRAM多解 | 1024 | 0.767 | 0.401 | 0.403 | 0.03 |
| E121-B 4primer  | 1024 | 0.796 | 0.444 | 0.431 | 0.02 |
| E121-C 混合     | 1024 | 0.780 | 0.445 | 0.438 | 0.02 |

## Part B: Brace leaf 修復 + rustc verify (E118 と同条件)

| 名前 | n | orig | broken | **repaired** |
|------|---|------|--------|--------------|
| E116 | 16 | 1.000 | 0.000 | **0.438** |
| E121-A NGRAM多解 | 16 | 1.000 | 0.000 | **0.500** |
| E121-B 4primer | 16 | 1.000 | 0.000 | **0.438** |
| E121-C 混合 | 16 | 1.000 | 0.000 | **0.438** |

=== E121-QUAD-OUT-END ===
