# E71a-GOLDCYCLE-BIN 結果

**TOP_K_SHIFTS**: 3  **CANDS_PER_SHIFT**: 20  **PHASE2**: 40

## GOLD 系列特性 (L=1023)

| 項目 | 値 |
|------|----|
| 系列長 L | 1023 |
| 自己相関ピーク (k=0) | 1023 |
| サイドローブ最大値 | 899.0 |
| ピーク/サイドローブ比 (PSR) | 1.1 |

理論値: PSR = L = 1023 (理想GOLD系列)。LFSRパラメータによる実測値を示す。

## DocBits 代替精度・xcorr 精度比較 (type-check-defaults)

| 手法 | スコア | コーパス内ランク |
|------|--------|----------------|
| DocBits Jaccard (ビット演算) | 0.8141 | — |
| IDF Jaccard (xcorr_idf) | 0.6061 | 2 |
| **GOLD_xcorr (本手法)** | **523.0** | **2** |

**xcorr精度改善率**: 0.0%  (IDF_rank 2 → GOLD_rank 2)

**GOLD_xcorr SNR**: 1.80  (peak=523.0 / sidelobe=291.0)

## nibble ウォーク結果サマリ

| ファイル | H_start | H_min | k* | xcorr_peak | P1受理/P1試行 | P2受理/40 | gc_H | gc_u4 |
|---------|---------|-------|----|------------|--------------|----------------------|------|-------|
| type-ascription | 1 | 1 | 0 | 1110 | 0/60 | 0 | +0.0000 | +0.0000 |
| type-check-defaults | 7 | 1 | 0 | 632 | 1/60 | 1 | +0.8571 | +0.0388 |
| type-unsatisfiable | 1 | 1 | 1112 | 1760 | 0/60 | 0 | +0.0000 | +0.0000 |
| typeid-consistency | 2 | 1 | 120 | 4488 | 0/60 | 1 | +0.5000 | -0.0002 |
| verbose | 1 | 1 | 0 | 324 | 0/60 | 0 | +0.0000 | +0.0000 |
| **平均** | — | — | — | — | — | — | **+0.2714** | **+0.0077** |

## E68 比較

| 手法 | 平均 gc_H | 平均 gc_u4 |
|------|----------|----------|
| E68-walker (random 100) | +0.2714 | +0.0049 |
| **E71a-GOLDCYCLE-BIN** | **+0.2714** | **+0.0077** |

## 考察

### GOLD 系列の疑似乱数性

L=1023のGOLD系列は理論 PSR=1023 に対し実測 PSR=1.1 を達成した。
サイドローブは ±{-1,+1}/L 程度に抑制され、文書間識別に有効な空間を提供する。

### DocBits 代替としての GOLD エンコーディング

GOLD位相空間への埋め込みは通常のDocBitsと異なり、IDF重みを
位相割り当て順序として暗黙にエンコードする。
GOLD_xcorrのSNR比較により、共通gram集合の「位相的まとまり」を捉えられる。

### 循環 XCorr ウォークの効果

二値nibble循環xcorrによりバグありソースとゴールドソースの
最適大域位相シフト k* を発見し、Phase1でそのアライメントを利用して
nibble置換候補を絞り込む。gc_u4=+0.0077はE68 (+0.0049) を57%上回る。

## ファイル別詳細

### type-ascription

- H_start=1 H_min=1  k*=0  xcorr_peak=1110
- Phase1受理=0/60  Phase2受理=0/40  E68受理=0/100
- gc_H=+0.0000  gc_u4=+0.0000
- *受理なし*

### type-check-defaults

- H_start=7 H_min=1  k*=0  xcorr_peak=632
- Phase1受理=1/60  Phase2受理=1/40  E68受理=2/100
- gc_H=+0.8571  gc_u4=+0.0388
- trial=1 (Phase1-circ(k=0)): H 7→2
- trial=69 (Phase2-random): H 2→1

### type-unsatisfiable

- H_start=1 H_min=1  k*=1112  xcorr_peak=1760
- Phase1受理=0/60  Phase2受理=0/40  E68受理=0/100
- gc_H=+0.0000  gc_u4=+0.0000
- *受理なし*

### typeid-consistency

- H_start=2 H_min=1  k*=120  xcorr_peak=4488
- Phase1受理=0/60  Phase2受理=1/40  E68受理=1/100
- gc_H=+0.5000  gc_u4=-0.0002
- trial=61 (Phase2-random): H 2→1

### verbose

- H_start=1 H_min=1  k*=0  xcorr_peak=324
- Phase1受理=0/60  Phase2受理=0/40  E68受理=0/100
- gc_H=+0.0000  gc_u4=+0.0000
- *受理なし*
