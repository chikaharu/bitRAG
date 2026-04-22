# E200 M2 拡張: SWE-bench Lite (300) × 18 条件 (6 mode × 5 augment)

**実行日**: 2026-04-22
**実行時間**: 7.4 秒 (release build, 単スレッド)
**augment 定義**:
- `raw`  : クエリ自身をそのまま corpus に追加
- `not`  : 各 byte b → ~b
- `nor`  : 隣接 byte ペア (b[i], b[i+1 mod n]) で ~(a | b)
- `xnor` : 同上で ~(a ^ b)
- `xor`  : 同上で a ^ b

(query 未追加 = -0 では augment 無関係なので Raw のみ 3 行)

## 結果テーブル

### 「query 未追加」(-0): augment 無関係
| 条件 | R@1 | R@5 | R@10 | R@50 | MRR |
|---|---|---|---|---|---|
| A-0 | 0/300 | 0/300 | 0/300 | 0/300 | 0.000 |
| B-0 | 0/300 | 0/300 | 0/300 | 0/300 | 0.000 |
| C-0 | 0/300 | 0/300 | 0/300 | 0/300 | 0.000 |

### A-1 系 (buggy のみ corpus): augment で自己一致が崩壊
| 条件 | R@1 | R@10 | R@50 | MRR | Self-leak buggy |
|---|---|---|---|---|---|
| A-1-raw  | 0 | 0 | 0 | 0.000 | **300/300** ← 完全自己一致 |
| A-1-not  | 0 | 0 | 0 | 0.000 | 1/300 |
| A-1-nor  | 0 | 0 | 0 | 0.000 | 0/300 |
| A-1-xnor | 0 | 0 | 0 | 0.000 | 1/300 |
| A-1-xor  | 0 | 0 | 0 | 0.000 | 1/300 |

### B-1 系 (fixed のみ corpus): ★最大の発見★
| 条件 | R@1 | R@5 | R@10 | R@50 | MRR | Top1=Gold |
|---|---|---|---|---|---|---|
| **B-1-raw**  | **199/300** | 228 | 244 | 276 | **0.713** | **199/300** |
| B-1-not  | 1/300 | 1 | 2 | 11 | 0.005 | 1 |
| B-1-nor  | 0/300 | 1 | 1 | 9 | 0.002 | 0 |
| B-1-xnor | 2/300 | 4 | 6 | 27 | 0.013 | 2 |
| B-1-xor  | 0/300 | 2 | 4 | 18 | 0.005 | 0 |

### C-1 系 (両方 corpus)
| 条件 | R@1 | R@5 | R@10 | R@50 | MRR | Self-leak buggy |
|---|---|---|---|---|---|---|
| **C-1-raw**  | 0 | **215/300** | 232 | 266 | 0.353 | **300/300** |
| C-1-not  | 0 | 1 | 2 | 7 | 0.003 | 1 |
| C-1-nor  | 0 | 0 | 0 | 5 | 0.001 | 0 |
| C-1-xnor | 1 | 3 | 4 | 16 | 0.008 | 1 |
| C-1-xor  | 0 | 2 | 3 | 9 | 0.003 | 1 |

## 解釈

### 1. ★ ビット演算 augment は nibble n=3 シグネチャを完全に破壊する ★
B-1-raw の MRR 0.713 が、4 つの augment で 0.002〜0.013 (≈ ノイズフロア) まで落ちる。

| augment | B-1 MRR | raw からの低下率 |
|---|---|---|
| raw  | 0.713 | — |
| not  | 0.005 | **−99.3%** |
| nor  | 0.002 | **−99.7%** |
| xnor | 0.013 | **−98.2%** |
| xor  | 0.005 | **−99.3%** |

これは公理 A4 (非線型ハッシュ圧縮) の予測通り: bit_addr(i, g) = (4i + g) mod 1024 は gram 値 g を整数として用いるため、**ビット反転やビット単位 XOR では DocBits の局所構造が保存されない** (Task #111 の A4 加法性反証と同じ機構)。

### 2. xnor が他 3 つよりわずかに高い (B-1-xnor MRR=0.013, R@50=27)
xnor(a,b) = ~(a^b) は a=b のとき all-1 になるため、隣接同一 byte (空白・改行・繰り返しトークン) で**強い構造が残る**。SWE-bench Lite の Python コードはインデント・改行が多い → xnor がわずかな信号を保持。

### 3. self_leak_buggy が augment で 300→0〜1 に崩壊 (A-1)
A-1-raw では query=corpus 内 buggy がハミング 0 で必ずトップだったが、augment するとほぼ全件他人の buggy に勝てなくなる。**augment された query は元の query と「他人の buggy」より遠くなる**。これは bitRAG の DocBits が局所 4i+g 投影で構築されているため、byte レベルの摂動が広域に伝播することを示す。

### 4. C-1 で xnor だけが top1_is_gold=1 を出す (他は 0)
C-1-raw では buggy 自己一致が gold を弾き落としていたが、xnor 適用で query 自己一致も崩れ、**gold が再び top に出る道**ができた (1 件のみだが質的差)。これは「augment は self-leak を消す目的でなら使える」ことを示唆。

## 総合 verdict

| 主張 | verdict |
|---|---|
| 「query を NOT/NOR/XNOR/XOR で変換すれば retrieval の汎化が出る」 | **REFUTED** (全パターンで MRR < 0.02) |
| 「ビット演算は DocBits 局所構造を保存する」 | **REFUTED** (raw 0.713 → 0.002〜0.013) |
| 「xnor は他 3 つより構造保存性が高い」 | **WEAKLY SUPPORTED** (B-1: xnor MRR 2.6× 他平均) |
| 「augment は self-leak を消す目的では機能する」 | **WEAKLY SUPPORTED** (C-1-xnor で gold 再浮上) |
| 「公理 A4 (非加法性) は augment 実験でも整合」 | **SUPPORTED** (A4 反証 Task #111 と同じパターン) |

## 設計的含意

1. **bit-wise augment 単独では retrieval 改善に寄与しない**
2. **xnor の弱い信号** は「intra-token consistency」(同 byte 連続) に由来 → 言語学的トークン化と組合せれば意味を持つ可能性
3. **次の打ち手** (M2.5 系):
   - augment 適用先を「query bytes」ではなく「DocBits (1024-bit)」にすると違う結果になるはず (より公理整合)
   - IDF² 重み付けハミングで信号対雑音比を改善
   - augment を 2 種混合 (e.g. raw + xnor の和ハッシュ) で多視点検索

## Tightness メモ

- A-0, B-0, C-0 が全て 0/300 → ベースラインは確定済 (M2 と同じ)
- raw=B-1=199/300, augment=4種で平均 ≈1/300 → **augment 4 種は raw に対して -99.3% の劣化**
- 計 18 条件の TSV: `results/swe_bench_lite_18conditions.tsv`
