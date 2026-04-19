=== E128-STRING-DAG-OUT-START ===
# E128: string × dyadic + DAG 親子拡張 (Merkle 木 → DAG)

2 つの提案を統合:
  (1) string token の内部 byte 列 dyadic で 1 string → 多特徴
  (2) Merkle 木 → DAG (親に祖父 skip-edge / 多重 stride union)

コーパス: 200 files, 平均 token/file: 125.7

## Part S: string token の長さ分布と内部構造

| 長さ | 数 | 割合 |
|------|---:|----:|
| 0 | 11 | 0.030 |
| 1-3 | 130 | 0.355 |
| 4-7 | 66 | 0.180 |
| 8-15 | 55 | 0.150 |
| 16-31 | 42 | 0.115 |
| 32-63 | 31 | 0.085 |
| 64+ | 31 | 0.085 |

総 string 数: 366, 平均/file: 1.83
ユニーク string: 215 (0.587)

| scale n | window | inner.len ≥ window の string | 割合 |
|---------|--------|--------------------------------|------|
| 1 | 2 | 282 | 0.770 |
| 2 | 4 | 225 | 0.615 |
| 3 | 8 | 159 | 0.434 |
| 4 | 16 | 104 | 0.284 |
| 5 | 32 | 62 | 0.169 |
| 6 | 64 | 31 | 0.085 |

## Part A: 自己マッチ (前半 → 後半 top-1)

| 方式 | top-1 | top-5 | n | hash 計算量 |
|------|------:|------:|--:|-----:|
| B0: token scale 1 単独 (E125 best) | 0.245 | 0.370 | 200 | 2 ms (avg 109 bit) |
| B1: token Merkle 木 scale {1..4} | 0.050 | 0.125 | 200 | 5 ms (avg 212 bit) |
| S0: string 内部 全体 1 hash (E126 互換) | 0.055 | 0.085 | 200 | 1 ms (avg 5 bit) |
| S1: string 内部 dyadic scale {1} | 0.090 | 0.120 | 200 | 1 ms (avg 28 bit) |
| S2: string 内部 dyadic scale {1,2,3} | 0.075 | 0.110 | 200 | 1 ms (avg 46 bit) |
| S3: string 内部 dyadic scale {1,2,3,4} | 0.070 | 0.105 | 200 | 1 ms (avg 48 bit) |
| D1: token Merkle DAG (祖父 skip-edge) scale {1..4} | 0.045 | 0.105 | 200 | 5 ms (avg 213 bit) |
| D2: token 多重 stride scale 1 (stride 1,2,4) | 0.245 | 0.370 | 200 | 2 ms (avg 109 bit) |
| D2b: token 多重 stride scale {1,2,3} | 0.055 | 0.135 | 200 | 7 ms (avg 195 bit) |
| D3: scale 1 cross-XOR + Merkle scale {2,3,4} | 0.040 | 0.085 | 200 | 4 ms (avg 110 bit) |
| ★C1: token scale 1 + string 内部 dyadic {1,2,3} (2ch 独立) | 0.260 | 0.365 | 200 | 3 ms (avg 155 bit) |
| ★C2: token DAG (D1) + string 内部 dyadic {1,2,3} (2ch 独立) | 0.075 | 0.175 | 200 | 6 ms (avg 259 bit) |
| ★C3: 3ch (token scale 1, token DAG, string 内部 dyadic) | 0.300 | 0.410 | 200 | 6 ms (avg 368 bit) |
| ◆DFP-3: token 全ペア DAG scale {1,2,3} (3 pairs) | 0.030 | 0.075 | 200 | 7 ms (avg 242 bit) |
| ◆DFP-4: token 全ペア DAG scale {1..4} (6 pairs) | 0.010 | 0.045 | 200 | 11 ms (avg 250 bit) |
| ◆DFP-5: token 全ペア DAG scale {1..5} (10 pairs) | 0.010 | 0.055 | 200 | 15 ms (avg 252 bit) |
| ◆DFP-2ch: 全ペア DAG scale {1..4} + scale 1 単独 (2ch) | 0.345 | 0.445 | 200 | 12 ms (avg 358 bit) |
| ★★C4: 3ch (token scale 1, 全ペア DAG {1..4}, string 内部 dyadic) | 0.325 | 0.435 | 200 | 12 ms (avg 404 bit) |
| ◇LFP-cyc: リーフ層を環状 window {2,4,8,16,32} の完全グラフ (10 pairs) | 0.015 | 0.040 | 200 | 28 ms (avg 254 bit) |
| ◇LFP-cyc-2ch: リーフ完全グラフ + scale 1 (2ch) | 0.300 | 0.410 | 200 | 30 ms (avg 363 bit) |
| ◇LFP-2層: リーフ完全グラフ + 親 (環状 win=4 で hash) 完全グラフ | 0.005 | 0.025 | 200 | 46 ms (avg 256 bit) |
| ✦GP-B0: token scale 1 + gold padding (末尾も hash) | 0.235 | 0.360 | 200 | 2 ms (avg 109 bit) |
| ✦GP-DFP: 全ペア DAG (gold padding scale 1 から構築) + scale 1 (2ch) | 0.305 | 0.440 | 200 | 11 ms (avg 360 bit) |
| ✦GP-string: string 内部 gold padding scale {1,2,3} | 0.070 | 0.115 | 200 | 2 ms (avg 51 bit) |
| ✦✦GP-C: 3ch (gold scale 1 + gold DFP + gold string 内部) | 0.320 | 0.465 | 200 | 12 ms (avg 410 bit) |
| ★★★C5: 3ch (scale 1 + リーフ完全グラフ + 親完全グラフ) | 0.295 | 0.430 | 200 | 47 ms (avg 617 bit) |

## Part B: DAG vs Tree 直接対決 (scale 集約数を増やしたとき)

scale {1..K} で K=1..5 と変えて Merkle 木 vs DAG (祖父 skip-edge) を対決

| K (scale 上限) | Tree top-1 | DAG top-1 | Δ |
|---------|-----:|-----:|----:|
| 1 | 0.245 | 0.245 | +0.000 |
| 2 | 0.200 | 0.200 | +0.000 |
| 3 | 0.095 | 0.090 | -0.005 |
| 4 | 0.050 | 0.045 | -0.005 |
| 5 | 0.035 | 0.030 | -0.005 |

## Part C: string 内部 dyadic の scale 効果 (1 string → 何 hash 抽出?)

| scale | window | 平均 hash/string | 総 hash | 比 vs S0 (=1) |
|-------|--------|------------------:|--------:|--------------:|
| 1 | 2 | 21.64 | 7683 | 21.6× |
| 2 | 4 | 20.27 | 7197 | 20.3× |
| 3 | 8 | 18.22 | 6467 | 18.2× |
| 4 | 16 | 15.38 | 5460 | 15.4× |
| 5 | 32 | 11.81 | 4193 | 11.8× |
| 6 | 64 | 7.65 | 2716 | 7.7× |

=== E128-STRING-DAG-OUT-END ===
