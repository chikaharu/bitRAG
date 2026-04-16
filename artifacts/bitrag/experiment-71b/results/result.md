# E71b-GOLDCYCLE-NIB 結果

**TOP_K_SHIFTS**: 3  **CANDS_PER_SHIFT**: 20  **PHASE2**: 40

## 結果サマリ

| ファイル | H_start | H_min | k* | xcorr_peak | P1受理/P1試行 | P2受理/40 | gc_H | gc_u4 |
|---------|---------|-------|----|------------|--------------|----------------------|------|-------|
| type-ascription | 1 | 1 | 928 | 50723 | 0/60 | 0 | +0.0000 | +0.0000 |
| type-check-defaults | 7 | 1 | 0 | 35854 | 1/60 | 1 | +0.8571 | +0.0178 |
| type-unsatisfiable | 1 | 1 | 1112 | 72170 | 0/60 | 0 | +0.0000 | +0.0000 |
| typeid-consistency | 2 | 1 | 120 | 224178 | 1/60 | 0 | +0.5000 | -0.0013 |
| verbose | 1 | 1 | 0 | 15076 | 0/60 | 0 | +0.0000 | +0.0000 |
| **平均** | — | — | — | — | — | — | **+0.2714** | **+0.0033** |

## E68 / E71a 比較

| 手法 | 平均 gc_H | 平均 gc_u4 |
|------|----------|----------|
| E68-walker (random 100) | +0.2714 | +0.0049 |
| E71a-GOLDCYCLE-BIN | +0.2714 | +0.0077 |
| **E71b-GOLDCYCLE-NIB** | **+0.2714** | **+0.0033** |

## 考察

### 二値 vs nibble 循環 XCorr の比較

E71a (二値) では nibble ≥ 8 の符号のみを使うのに対し、
E71b (nibble) では 0-15 の値域全体を使う。
nibble xcorr は `|diff| 降順` ソートで差異の大きな nibble を優先し、
より積極的な変換を試みる。gc_H が高い場合、nibble 粒度の
アライメントが oracle を通過しやすい変換を同定していることになる。

## ファイル別詳細

### type-ascription

- H_start=1 H_min=1  k*=928  xcorr_peak=50723
- Phase1受理=0/60  Phase2受理=0/40  E68受理=0/100
- gc_H=+0.0000  gc_u4=+0.0000
- *受理なし*

### type-check-defaults

- H_start=7 H_min=1  k*=0  xcorr_peak=35854
- Phase1受理=1/60  Phase2受理=1/40  E68受理=2/100
- gc_H=+0.8571  gc_u4=+0.0178
- trial=1 (Phase1-circ-nib(k=0)): H 7→2
- trial=69 (Phase2-random): H 2→1

### type-unsatisfiable

- H_start=1 H_min=1  k*=1112  xcorr_peak=72170
- Phase1受理=0/60  Phase2受理=0/40  E68受理=0/100
- gc_H=+0.0000  gc_u4=+0.0000
- *受理なし*

### typeid-consistency

- H_start=2 H_min=1  k*=120  xcorr_peak=224178
- Phase1受理=1/60  Phase2受理=0/40  E68受理=1/100
- gc_H=+0.5000  gc_u4=-0.0013
- trial=23 (Phase1-circ-nib(k=238)): H 2→1

### verbose

- H_start=1 H_min=1  k*=0  xcorr_peak=15076
- Phase1受理=0/60  Phase2受理=0/40  E68受理=0/100
- gc_H=+0.0000  gc_u4=+0.0000
- *受理なし*
