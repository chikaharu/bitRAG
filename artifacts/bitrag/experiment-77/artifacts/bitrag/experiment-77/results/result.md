# E77: GOLD循環XCORR × 虚構挿入 (v2)

GOLD L=1023  |vocab|=0  PHASE_WINDOW=32

## 設計

```
差分GOLD xcorr:
  da[j] = G[j] if ∃g∈Gi_only: φ(g)=j,  else 0
  db[j] = G[j] if ∃g∈Gj_only: φ(g)=j,  else 0
  xcorr[k] = Σ_j da[j] · db[(j+k) mod L]  ← 差分信号のみ
  k* = argmax xcorr

GOLD誘導スワップ (方式A):
  gi∈Gi_only と gj∈Gj_only が phase_dist(φ(gj),(φ(gi)+k*)%L) ≤ W のとき
  同時に gi を削除し gj を挿入 (GOLD整列置換)
  非マッチ gj → IDF降順で追加挿入

被覆指標: IDF²重み付き coverage
  cov_idf2 = Σ_{g∈inter(Gv,Gg)} idf(g)² / Σ_{g∈Gg} idf(g)²
```

## ペア別結果

### ペア: type-ascription

|Gi_only|=0 |Gj_only|=0 初期被覆(idf2)=1.0000 初期被覆(uniform)=1.0000

**差分GOLD xcorr:**

- k* = 1022
- xcorr_peak = 0.00
- PSR = 0.0000

**GOLD誘導スワップ計画:**

- 整列ペア数 = 0 / 0 (gi側)
- 非マッチ gj = 0

**IDF²重み付き coverage (α=0→1):**

| 方式 | AUC | idf2=1.0到達ステップ |
|------|-----|--------------------|
| (A) GOLD誘導スワップ | 1.0000 | 0 |
| (B) IDF降順 独立処理 | 1.0000 | 0 |
| (C) 辞書順 baseline | 1.0000 | 0 |

グラフ: `artifacts/bitrag/experiment-77/results/xcorr_type-ascription.png`, `artifacts/bitrag/experiment-77/results/coverage_type-ascription.png`

### ペア: type-check-defaults

|Gi_only|=0 |Gj_only|=0 初期被覆(idf2)=1.0000 初期被覆(uniform)=1.0000

**差分GOLD xcorr:**

- k* = 1022
- xcorr_peak = 0.00
- PSR = 0.0000

**GOLD誘導スワップ計画:**

- 整列ペア数 = 0 / 0 (gi側)
- 非マッチ gj = 0

**IDF²重み付き coverage (α=0→1):**

| 方式 | AUC | idf2=1.0到達ステップ |
|------|-----|--------------------|
| (A) GOLD誘導スワップ | 1.0000 | 0 |
| (B) IDF降順 独立処理 | 1.0000 | 0 |
| (C) 辞書順 baseline | 1.0000 | 0 |

グラフ: `artifacts/bitrag/experiment-77/results/xcorr_type-check-defaults.png`, `artifacts/bitrag/experiment-77/results/coverage_type-check-defaults.png`

### ペア: type-unsatisfiable

|Gi_only|=0 |Gj_only|=0 初期被覆(idf2)=1.0000 初期被覆(uniform)=1.0000

**差分GOLD xcorr:**

- k* = 1022
- xcorr_peak = 0.00
- PSR = 0.0000

**GOLD誘導スワップ計画:**

- 整列ペア数 = 0 / 0 (gi側)
- 非マッチ gj = 0

**IDF²重み付き coverage (α=0→1):**

| 方式 | AUC | idf2=1.0到達ステップ |
|------|-----|--------------------|
| (A) GOLD誘導スワップ | 1.0000 | 0 |
| (B) IDF降順 独立処理 | 1.0000 | 0 |
| (C) 辞書順 baseline | 1.0000 | 0 |

グラフ: `artifacts/bitrag/experiment-77/results/xcorr_type-unsatisfiable.png`, `artifacts/bitrag/experiment-77/results/coverage_type-unsatisfiable.png`

### ペア: typeid-consistency

|Gi_only|=0 |Gj_only|=0 初期被覆(idf2)=1.0000 初期被覆(uniform)=1.0000

**差分GOLD xcorr:**

- k* = 1022
- xcorr_peak = 0.00
- PSR = 0.0000

**GOLD誘導スワップ計画:**

- 整列ペア数 = 0 / 0 (gi側)
- 非マッチ gj = 0

**IDF²重み付き coverage (α=0→1):**

| 方式 | AUC | idf2=1.0到達ステップ |
|------|-----|--------------------|
| (A) GOLD誘導スワップ | 1.0000 | 0 |
| (B) IDF降順 独立処理 | 1.0000 | 0 |
| (C) 辞書順 baseline | 1.0000 | 0 |

グラフ: `artifacts/bitrag/experiment-77/results/xcorr_typeid-consistency.png`, `artifacts/bitrag/experiment-77/results/coverage_typeid-consistency.png`

### ペア: verbose

|Gi_only|=0 |Gj_only|=0 初期被覆(idf2)=1.0000 初期被覆(uniform)=1.0000

**差分GOLD xcorr:**

- k* = 1022
- xcorr_peak = 0.00
- PSR = 0.0000

**GOLD誘導スワップ計画:**

- 整列ペア数 = 0 / 0 (gi側)
- 非マッチ gj = 0

**IDF²重み付き coverage (α=0→1):**

| 方式 | AUC | idf2=1.0到達ステップ |
|------|-----|--------------------|
| (A) GOLD誘導スワップ | 1.0000 | 0 |
| (B) IDF降順 独立処理 | 1.0000 | 0 |
| (C) 辞書順 baseline | 1.0000 | 0 |

グラフ: `artifacts/bitrag/experiment-77/results/xcorr_verbose.png`, `artifacts/bitrag/experiment-77/results/coverage_verbose.png`

## 総括

| ペア | k* | PSR | GOLD整列ペア | AUC(A)GOLD | AUC(B)IDF | A-B差 |
|------|-----|-----|------------|-----------|----------|-------|
| type-ascription | 1022 | 0.0000 (0.0) | 0 | 1.0000 | 1.0000 | +0.0000 |
| type-check-defaults | 1022 | 0.0000 (0.0) | 0 | 1.0000 | 1.0000 | +0.0000 |
| type-unsatisfiable | 1022 | 0.0000 (0.0) | 0 | 1.0000 | 1.0000 | +0.0000 |
| typeid-consistency | 1022 | 0.0000 (0.0) | 0 | 1.0000 | 1.0000 | +0.0000 |
| verbose | 1022 | 0.0000 (0.0) | 0 | 1.0000 | 1.0000 | +0.0000 |

## 考察

### GOLD誘導スワップ vs IDF独立処理

- A > B: 0/5  B > A: 0/5

```
IDF²重み付き coverage での差が生じる条件:
  GOLD誘導スワップが有利 ← 高IDF gramが k*整列ペアに多く含まれる
  IDF独立処理が有利 ← 高IDF gramが位相的に分散 (整列ペアに入らない)

PSR (peak / |Gi_only|+|Gj_only|) は xcorr の集中度:
  PSR高 → gi_only と gj_only が GOLD空間で一点に集中
        → k*整列ペアが多い → GOLD誘導スワップ有効
  PSR低 → 位相散在 → GOLD誘導効果小
```
