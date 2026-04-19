=== E120-HASHBENCH-OUT-START ===
# E120: bit 表現 hash 関数 横並び比較 (E1〜E119)

コーパス: 200 files from artifacts/bitrag/dataset-rustc-ui/pass
総 leaf: 1778

評価: 各 leaf を query に、自ファイル除外で top-1 引き当て
- kind 一致率: top-1 の LeafKind が query と同じ
- path 一致率: parent_path 完全一致
- 同 kind 内 path: kind を固定して top-1 を引き、parent_path 一致
- avg ms/query: 計算時間 (1 hash 計算 + 全 leaf 走査)

| 実験 | hash | kind-rate | path-rate | same-kind-path | bits | ms/q |
|------|------|-----------|-----------|----------------|------|------|
| E1 | byte_xor_64 | 0.689 | 0.362 | 0.375 | 64 | 0.01 |
| E22 | shift_popcount | 0.720 | 0.366 | 0.376 | 64 | 0.01 |
| E59 | xor_hamming_64 | 0.689 | 0.362 | 0.375 | 64 | 0.01 |
| E65 | and_set_256 | 0.767 | 0.400 | 0.427 | 256 | 0.01 |
| E91 | butterfly_128 | 0.511 | 0.310 | 0.340 | 128 | 0.01 |
| E103 | fnv1a_3gram_256 | 0.679 | 0.417 | 0.430 | 256 | 0.01 |
| E116 | ngram4_bloom_256 | 0.794 | 0.438 | 0.431 | 256 | 0.01 |
| E117 | fp_1024_4band | 0.766 | 0.390 | 0.391 | 1024 | 0.02 |
| E119 | merkle_rotate_256 | 0.693 | 0.361 | 0.361 | 256 | 0.01 |

## hash 関数の構造的特徴

| 実験 | 演算 | bit 数 | 系譜 |
|------|------|--------|------|
| E1 | byte_xor_64 | 64 | 8byte XOR で畳む素朴 hash, 64bit |
| E22 | shift_popcount | 64 | バイト popcount を rotate XOR, 64bit |
| E59 | xor_hamming_64 | 64 | 8byte ブロック XOR, Hamming 用 64bit |
| E65 | and_set_256 | 256 | 出現バイトを 256bit set にマーク, AND popcount |
| E91 | butterfly_128 | 128 | XOR バタフライ + 循環シフト, 128bit |
| E103 | fnv1a_3gram_256 | 256 | 3byte FNV-1a + IDF²(leading_zeros), 256bit bloom |
| E116 | ngram4_bloom_256 | 256 | 4byte ngram, 2 hash, 256bit bloom |
| E117 | fp_1024_4band | 1024 | NGRAM=4 + ops/len/count, 1024bit |
| E119 | merkle_rotate_256 | 256 | 8byte 子 fp を rotate-XOR Merkle, 256bit |

=== E120-HASHBENCH-OUT-END ===
