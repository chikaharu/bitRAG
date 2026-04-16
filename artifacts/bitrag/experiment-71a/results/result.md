# E71a-GOLDCYCLE-BIN 結果

**TOP_K_SHIFTS**: 3  **CANDS_PER_SHIFT**: 20  **PHASE2**: 40

## 結果サマリ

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

### 循環 XCorr の意義

線形 xcorr では端でビットが消えるのに対し、循環 xcorr は
全シフト対称性を保ちソース間の大域的アライメントを発見できる。
k* はバグありソースとゴールドソースの最適大域位相シフトを示す。

### Phase1 誘導の効果

k* アライメントでの gold nibble 置換が oracle 受理された場合、
循環 XCorr が意味的に有効な nibble を同定できることを示す。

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
