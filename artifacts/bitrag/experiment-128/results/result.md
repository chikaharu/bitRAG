=== E128-STRING-DAG-OUT-START ===
# E128: string × dyadic + DAG 親子拡張 (統合版)

2 つの提案を統合:
  (1) string token の内部 byte 列 dyadic で 1 string → 多特徴
  (2) Merkle 木 → DAG (親に祖父 skip-edge / 多重 stride union)

コーパス: 200 files, 平均 token/file: 125.7, 平均 string/file: 1.83

## Part S: string token の長さ分布と内部構造

string 総数 366: mean=21.8 byte, p50=6, p90=57, p99=227, max=339

| 長さ | 数 | 割合 |
|------|---:|----:|
| 0 | 11 | 0.030 |
| 1-3 | 130 | 0.355 |
| 4-7 | 66 | 0.180 |
| 8-15 | 55 | 0.150 |
| 16-31 | 42 | 0.115 |
| 32-63 | 31 | 0.085 |
| 64+ | 31 | 0.085 |

ユニーク string: 215 (0.587)

| scale n | window | inner.len ≥ window の string | 割合 |
|---------|--------|--------------------------------|------|
| 1 | 2 | 282 | 0.770 |
| 2 | 4 | 225 | 0.615 |
| 3 | 8 | 159 | 0.434 |
| 4 | 16 | 104 | 0.284 |
| 5 | 32 | 62 | 0.169 |
| 6 | 64 | 31 | 0.085 |

## Part T: string 内部 byte の文字種統計 (定型文 vs 真ユニーク 切り分け)

| 属性 | 個数 | 比率 |
|------|-----:|-----:|
| ASCII printable のみ | 274 | 0.749 |
| 数字含む | 44 | 0.120 |
| escape sequence (\) 含む | 7 | 0.019 |
| 文章っぽい (alpha + space + 句読点, len≥4) | 51 | 0.139 |

## Part H: 各 string-internal scale の hash 統計

| 方式 | 平均 hash/file | distinct 率 |
|------|---------------:|------------:|
| string scale {1} | 38.41 | 0.112 |
| string scale {2} | 35.98 | 0.393 |
| string scale {3} | 32.34 | 0.615 |
| string scale {4} | 27.30 | 0.805 |
| string scale {1,2,3} 集約 | 106.73 | 0.345 |
| token-level scale 1 (E126 比較用) | 124.73 | 0.204 |
| string-only token-level (E126 M6 string ch) | 1.43 | 0.773 |

## Part A: 自己マッチ (前半 → 後半 top-1 / top-5)

| 方式 | top-1 | top-5 | n | hash 計算量 |
|------|------:|------:|--:|-----:|
| B0: token scale 1 単独 (E125 best) | 0.245 | 0.370 | 200 | 2 ms (avg 109 bit) |
| B1: token Merkle 木 scale {1..4} | 0.050 | 0.125 | 200 | 4 ms (avg 212 bit) |
| BD: E126 M6 (kind 別 4ch token-level) baseline | 0.230 | 0.290 | 200 | 3 ms (avg 143 bit) |
| S0: string 内部 全体 1 hash (E126 互換) | 0.055 | 0.085 | 200 | 1 ms (avg 5 bit) |
| S1: string 内部 dyadic scale {1} | 0.090 | 0.120 | 200 | 1 ms (avg 28 bit) |
| S2: string 内部 dyadic scale {1,2,3} | 0.075 | 0.110 | 200 | 1 ms (avg 46 bit) |
| S3: string 内部 dyadic scale {1,2,3,4} | 0.070 | 0.105 | 200 | 1 ms (avg 48 bit) |
| S2-3ch: string 内部 scale {1,2,3} 独立 3ch | 0.080 | 0.110 | 200 | 2 ms (avg 87 bit) |
| S3-4ch: string 内部 scale {1..4} 独立 4ch | 0.080 | 0.110 | 200 | 2 ms (avg 114 bit) |
| S2-XOR: string 内部 scale {1,2,3} XOR 1ch | 0.070 | 0.095 | 200 | 1 ms (avg 31 bit) |
| S3-XOR: string 内部 scale {1..4} XOR 1ch | 0.040 | 0.070 | 200 | 2 ms (avg 25 bit) |
| D1: token Merkle DAG (祖父 skip-edge) scale {1..4} | 0.045 | 0.105 | 200 | 5 ms (avg 213 bit) |
| D2: token 多重 stride scale 1 (stride 1,2,4) | 0.245 | 0.370 | 200 | 2 ms (avg 109 bit) |
| D2b: token 多重 stride scale {1,2,3} | 0.055 | 0.135 | 200 | 7 ms (avg 195 bit) |
| D3: scale 1 cross-XOR + Merkle scale {2,3,4} | 0.040 | 0.085 | 200 | 4 ms (avg 110 bit) |
| ★C1: token scale 1 + string 内部 dyadic {1,2,3} (2ch 独立) | 0.260 | 0.365 | 200 | 3 ms (avg 155 bit) |
| ★C2: token DAG (D1) + string 内部 dyadic {1,2,3} (2ch 独立) | 0.075 | 0.175 | 200 | 6 ms (avg 259 bit) |
| ★C3: 3ch (token scale 1, token DAG, string 内部 dyadic) | 0.300 | 0.410 | 200 | 6 ms (avg 368 bit) |
| ◆DFP-3: token 全ペア DAG scale {1,2,3} (3 pairs) | 0.030 | 0.075 | 200 | 6 ms (avg 242 bit) |
| ◆DFP-4: token 全ペア DAG scale {1..4} (6 pairs) | 0.010 | 0.045 | 200 | 11 ms (avg 250 bit) |
| ◆DFP-5: token 全ペア DAG scale {1..5} (10 pairs) | 0.010 | 0.055 | 200 | 16 ms (avg 252 bit) |
| ◆DFP-2ch: 全ペア DAG scale {1..4} + scale 1 単独 (2ch) | 0.345 | 0.445 | 200 | 11 ms (avg 358 bit) |
| ★★C4: 3ch (token scale 1, 全ペア DAG {1..4}, string 内部 dyadic) | 0.325 | 0.435 | 200 | 12 ms (avg 404 bit) |
| ◇LFP-cyc: リーフ層を環状 window {2,4,8,16,32} の完全グラフ (10 pairs) | 0.015 | 0.040 | 200 | 31 ms (avg 254 bit) |
| ◇LFP-cyc-2ch: リーフ完全グラフ + scale 1 (2ch) | 0.300 | 0.410 | 200 | 28 ms (avg 363 bit) |
| ◇LFP-2層: リーフ完全グラフ + 親 (環状 win=4 で hash) 完全グラフ | 0.005 | 0.025 | 200 | 45 ms (avg 256 bit) |
| ★★★C5: 3ch (scale 1 + リーフ完全グラフ + 親完全グラフ) | 0.295 | 0.430 | 200 | 49 ms (avg 617 bit) |
| ★C6: M6 4ch + string 内部 s1 (5ch) | 0.270 | 0.315 | 200 | 3 ms (avg 171 bit) |
| ★C7: S2-3ch + token-level scale 1 (4ch) | 0.265 | 0.360 | 200 | 3 ms (avg 196 bit) |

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

| scale | window | 平均 hash/string | 総 hash |
|-------|--------|------------------:|--------:|
| 1 | 2 | 21.64 | 7683 |
| 2 | 4 | 20.27 | 7197 |
| 3 | 8 | 18.22 | 6467 |
| 4 | 16 | 15.38 | 5460 |
| 5 | 32 | 11.81 | 4193 |
| 6 | 64 | 7.65 | 2716 |

## Part X: 確認用: ident token にも内部 byte dyadic を試す (本筋外)

| ident hash-byte dyadic scale 2 | top-1 0.160 | top-5 0.245 | n 200 |

## 総括

- E125/E127 token scale 1 単独: top-1 ~0.225
- E126 M6 (kind 別 4ch baseline): top-1 ~0.34 (報告値)
- 本実験は string × dyadic と DAG 拡張を 1 frame で比較
- 上の Part A 表で C1/C2/C3 の統合 ensemble が天井 0.25 を超えるか確認

=== E128-STRING-DAG-OUT-END ===

## 結論 (統合版 v4 post-hoc 解釈)

**統合 ensemble + 全ペア DAG で天井を大幅突破 (0.245 → 0.345)。**
v4 で追加した環状 (cyclic) window + 親階層完全グラフは ★★★C5 = 0.295 にとどまり、
DFP-2ch / ★★C4 を超えなかった。

主要結果 (200 file, rustc-ui pass):
- B0 token scale 1 単独 (従来天井): **0.245**
- D1 token DAG (祖父 skip-edge): 0.045
- ◆DFP-3/4/5 全ペア DAG 単独: 0.010-0.030
- ◆**DFP-2ch (全ペア DAG + scale 1, 2ch): 0.345** ★ 系譜最高
- ★★**C4 (token s1 + 全ペア DAG + string 内部 3ch): 0.325**
- ★C3 (token s1 + 祖父 DAG + string 内部 3ch): 0.300
- ◇LFP-cyc-2ch (環状リーフ完全グラフ + scale 1, 2ch): 0.300
- ★★★C5 (scale 1 + リーフ完全グラフ + 親完全グラフ, 3ch): 0.295
- ★C6 (M6 4ch + string 内部 s1, 5ch): 0.270
- ★C7 (S2-3ch + token s1, 4ch): 0.265

**真の収穫**:
1. 「全ペア DAG (完全グラフ)」は単独だと破壊的だが scale 1 と組合せると **+0.100** という飛躍
2. string 内部 dyadic は補助 channel として継続的に有効
3. 環状 window + 親階層完全グラフ (v4) は単独 0.005-0.015 / 2ch 0.300 で
   非循環版 (DFP-2ch 0.345) を超えなかった: 環状化のオーバーラップが希釈効果
4. 親階層 hash (LFP-2層) は単独 0.005 で明確に劣化、bloom 表現力の限界示唆
5. ★★C4 (DFP ensemble) > ★★★C5 (cyclic LFP ensemble): 全ペア DAG の方が有効

**Part B (DAG vs Tree)**: 修正版 DAG では K=2 で同等、K≥3 でも Tree との差が縮まり破綻が緩和。

**次の方向**:
- E129: bloom 1024bit 拡張 で DFP-2ch / C4 系の天井を確認
- E130: 他コーパスで DFP-2ch / C4 が再現するか
- E131: 全ペア DAG の pair_combine variant (XOR / shuffle 等) を試す
