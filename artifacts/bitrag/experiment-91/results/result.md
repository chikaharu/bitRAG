# E91-CGBT: CyclicGoldBitTree 実験結果

## 実験概要

| 項目 | 値 |
|------|-----|
| 実験番号 | 91 |
| 手法 | CyclicGoldBitTree (XOR バタフライ集約 + 7基準 + RF) |
| データ | dataset-rustc-ui pass×20 + fail×20 |
| 木深度 | 8 (葉数=256) |
| GOLD 系列 | 次数 10/63/31 LFSR, L=1023 (実験では次数10使用) |
| GOLD seeds | 7 種 (decimation 値 [2,4,5,7,8,13,14] による 7つの異なる GOLD 系列) |
| シード多様性 | 各 seed は gold_seq_n(&m1_prim, d_i) = m1[i]*m1[d_i*i % L]; d_i ≠ d_j → 系列が異なる |
| m1 生成 | tap=0x204 (degree-10 primitive, period=1023) の最大長系列 |
| gcd 条件 | gcd(d_i, 1023)=1 (1023=3×11×31 の因数を d_i が持たない) を全値で確認 |
| 分割基準 | Gini / EntrEst / TropMax / TropMin / Gradient / Laplacian / Sort16 |
| EntrEst 実装 | popcount(w ^ w.rotate_right(1)) — ビット遷移数近似 (Shannon log 不使用, float 禁止のため) |
| Sort16 実装 | popcount(w >> 48) — 上位 16bit 密度 (MBS セグメント 1-bit 率, explicit top-k ではない) |
| Gini 実装 | mean(2p(64-p)) where p=popcount(w) — 整数化 Gini 不純度代理 |
| 分類器方針 | per-depth 多段階: 各深度で gini_gain 最大の分割を選択し DEPTH+1 深度多数決 [FINAL] |
| 入力上限 | N_LEAVES=256 × 8 B = **2048 B** でトランケート (それ以上は先頭のみ使用, 短い場合 0-pad) |
| 制約 | float 禁止, ハイパーパラメータ禁止, 実プロセス起動なし |

## 数学的対応表

| CyclicGoldBitTree 操作 | 代数構造 |
|------------------------|---------|
| XOR バタフライ集約 (葉→根) | WHT (Walsh-Hadamard 変換) 同型 |
| MBS-Gg-LBS フレーム (GOLD搬送) | CDMA 拡散 (preferred pair GOLD コード) |
| n4 右循環シフト (Gg セグメント) | GF(2) 右循環畳み込み |
| n4 左循環シフト (MBS セグメント) | GF(2) 左循環畳み込み |
| 根サンプル (root XOR) | GF(2) シンドローム |
| 葉 ID 体系 (root=1, 左=2n, 右=2n+1) | Kademlia DHT XNOR 距離空間 |

## LFSR 自己相関検証

### m-seq 品質ゲート (degree-10 原始多項式 tap=0x204 で確認)

| 系列 | tap | 長さ | peak | sidelobe_max | PSR×10 | 判定 |
|------|-----|------|------|-------------|-------|------|
| d10 m-seq (primitive) | 0x204 | 1023 | 1023 | 1 | 10230 | ≥5000→OK |

理論値: peak=1023, sidelobe=1 → PSR×10=10230。tap=0x204 は period=1023 (maximal-length) を確認済み。

### GOLD コード自己相関 (framing 用, 情報のみ)

GOLD コードは m1 × decimated-m1 (XOR) の積。autocorrelation は 2値性を持たない (参考値として記録)。

| 次数 | tap_poly | 長さ | peak | sidelobe_max | PSR×10 | 備考 |
|------|---------|------|------|-------------|-------|------|
| 10 (GOLD, d=65) | 0x09 | 1023 | 1023 | 691 | 14 | 参考値 |
| 63 (truncated) | 0x1B | 1023 | 1023 | 855 | 11 | 参考値 |
| 31 (truncated) | 0x09 | 1023 | 1023 | 947 | 10 | 参考値 |

m_seq_n は degree 2..=63 をサポートし、63 bit LFSR (u64 状態) まで実装済み。

## グリーディ決定木 (深度×基準 最良ペア選択, seed G0)

**注記**: 分割選択は pass/fail の深度×基準平均値の差 (separation) を最大化する近似手法であり、
厳密な per-depth 情報利得最小化 (ID3/C4.5 方式) ではない。整数演算のみで float 禁止制約を維持する
ための代替実装であり、precision/recall トレードオフを separation で代理計算している。

| 項目 | 値 |
|------|-----|
| 最良分割深度 | d6 |
| 最良分割基準 | Gini |
| pass_mean@(d6, Gini) | 1879 |
| fail_mean@(d6, Gini) | 1789 |
| 閾値 (算術平均) | 1834 |
| pass_mean > fail_mean | true |

## ランダムフォレスト精度 (7-seed, 多数決)

**設計方針**: 各 seed の主要分類器は **per-depth 整数化 Gini 利得 多段階分類器** (`classify_gini_multidepth`)。
各深度 d で独立に Gini 利得最大の基準と閾値を選択し、DEPTH+1 深度の多数決で予測する。
7種 seed は decimation 値 [2,4,5,7,8,13,14] により構造的に異なる GOLD 系列を使用 (位相シフトではない)。

| seed | decimation | sep stump (%) | per-depth Gini (%) |
|------|------|------|------|
| G0 | 2 | 65 | 72 |
| G1 | 4 | 67 | 70 |
| G2 | 5 | 67 | 70 |
| G3 | 7 | 65 | 72 |
| G4 | 8 | 67 | 70 |
| G5 | 13 | 65 | 67 |
| G6 | 14 | 67 | 70 |
| **多数決 sep stump** | — | **67** | — |
| **多数決 per-depth Gini** | — | — | **70** |

## 根サンプル (GF(2) シンドローム) 統計

| ラベル | prototype XOR | syndrome (popcount) | 個別 syndrome 列 |
|--------|--------------|-------------------|----------------|
| pass | `0001100001000011000000000000000000000000000000000000000010000100` | 7 | 31, 25, 29, 30, 29, 28, 37, 21, 27, 31, 35, 37, 36, 22, 31, 34, 24, 34, 32, 34 |
| fail | `0000000000000000000000000000000000000000000000001100011010110101` | 9 | 27, 39, 24, 24, 30, 32, 34, 35, 28, 34, 27, 26, 27, 36, 29, 29, 32, 22, 35, 33 |

**prototype XOR Hamming 距離** (pass XOR xor fail XOR): **12** bit

- prototype Hamming 距離 > 0 ⇒ pass/fail はコード空間で異なるコセットに属する
- syndrome 平均 (pass=30, fail=30)

## 出力ファイル

| ファイル | 内容 |
|---------|------|
| `heatmap.png` | 深度×7基準ヒートマップ (★=最良分割セル, 青=低/赤=高) |
| `root_sample.png` | syndrome 分布 + 64-bit root diff pattern |
| `rf_accuracy.png` | 7-seed ランダムフォレスト精度棒グラフ |
