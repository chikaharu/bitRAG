# E77: GOLD循環XCORR × 虚構挿入 (v2)

GOLD L=1023  |vocab|=40184  PHASE_WINDOW=32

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

|Gi_only|=415 |Gj_only|=99 初期被覆(idf2)=0.8586 初期被覆(uniform)=0.8940

**差分GOLD xcorr:**

- k* = 75
- xcorr_peak = 26.00
- PSR = 0.0506

**GOLD誘導スワップ計画:**

- 整列ペア数 = 99 / 415 (gi側)
- 非マッチ gj = 0

**IDF²重み付き coverage (α=0→1):**

| 方式 | AUC | idf2=1.0到達ステップ |
|------|-----|--------------------|
| (A) GOLD誘導スワップ | 0.9303 | 199 |
| (B) IDF降順 独立処理 | 0.9618 | 199 |
| (C) 辞書順 baseline | 0.9355 | 199 |

グラフ: `artifacts/bitrag/experiment-77/results/xcorr_type-ascription.png`, `artifacts/bitrag/experiment-77/results/coverage_type-ascription.png`

### ペア: type-check-defaults

|Gi_only|=443 |Gj_only|=74 初期被覆(idf2)=0.9012 初期被覆(uniform)=0.8976

**差分GOLD xcorr:**

- k* = 858
- xcorr_peak = 23.00
- PSR = 0.0445

**GOLD誘導スワップ計画:**

- 整列ペア数 = 74 / 443 (gi側)
- 非マッチ gj = 0

**IDF²重み付き coverage (α=0→1):**

| 方式 | AUC | idf2=1.0到達ステップ |
|------|-----|--------------------|
| (A) GOLD誘導スワップ | 0.9539 | 199 |
| (B) IDF降順 独立処理 | 0.9775 | 199 |
| (C) 辞書順 baseline | 0.9511 | 199 |

グラフ: `artifacts/bitrag/experiment-77/results/xcorr_type-check-defaults.png`, `artifacts/bitrag/experiment-77/results/coverage_type-check-defaults.png`

### ペア: type-unsatisfiable

|Gi_only|=403 |Gj_only|=4 初期被覆(idf2)=0.9989 初期被覆(uniform)=0.9954

**差分GOLD xcorr:**

- k* = 858
- xcorr_peak = 3.00
- PSR = 0.0074

**GOLD誘導スワップ計画:**

- 整列ペア数 = 4 / 403 (gi側)
- 非マッチ gj = 0

**IDF²重み付き coverage (α=0→1):**

| 方式 | AUC | idf2=1.0到達ステップ |
|------|-----|--------------------|
| (A) GOLD誘導スワップ | 0.9994 | 175 |
| (B) IDF降順 独立処理 | 0.9994 | 175 |
| (C) 辞書順 baseline | 0.9994 | 175 |

グラフ: `artifacts/bitrag/experiment-77/results/xcorr_type-unsatisfiable.png`, `artifacts/bitrag/experiment-77/results/coverage_type-unsatisfiable.png`

### ペア: typeid-consistency

|Gi_only|=218 |Gj_only|=566 初期被覆(idf2)=0.6776 初期被覆(uniform)=0.7306

**差分GOLD xcorr:**

- k* = 0
- xcorr_peak = 82.00
- PSR = 0.1046

**GOLD誘導スワップ計画:**

- 整列ペア数 = 218 / 218 (gi側)
- 非マッチ gj = 348

**IDF²重み付き coverage (α=0→1):**

| 方式 | AUC | idf2=1.0到達ステップ |
|------|-----|--------------------|
| (A) GOLD誘導スワップ | 0.8839 | 200 |
| (B) IDF降順 独立処理 | 0.9091 | 200 |
| (C) 辞書順 baseline | 0.8410 | 200 |

グラフ: `artifacts/bitrag/experiment-77/results/xcorr_typeid-consistency.png`, `artifacts/bitrag/experiment-77/results/coverage_typeid-consistency.png`

### ペア: verbose

|Gi_only|=403 |Gj_only|=26 初期被覆(idf2)=0.8975 初期被覆(uniform)=0.9103

**差分GOLD xcorr:**

- k* = 315
- xcorr_peak = 13.00
- PSR = 0.0303

**GOLD誘導スワップ計画:**

- 整列ペア数 = 26 / 403 (gi側)
- 非マッチ gj = 0

**IDF²重み付き coverage (α=0→1):**

| 方式 | AUC | idf2=1.0到達ステップ |
|------|-----|--------------------|
| (A) GOLD誘導スワップ | 0.9439 | 197 |
| (B) IDF降順 独立処理 | 0.9787 | 197 |
| (C) 辞書順 baseline | 0.9347 | 197 |

グラフ: `artifacts/bitrag/experiment-77/results/xcorr_verbose.png`, `artifacts/bitrag/experiment-77/results/coverage_verbose.png`

## 総括

| ペア | k* | PSR | GOLD整列ペア | AUC(A)GOLD | AUC(B)IDF | A-B差 |
|------|-----|-----|------------|-----------|----------|-------|
| type-ascription | 75 | 0.0506 (26.0) | 99 | 0.9303 | 0.9618 | -0.0315 |
| type-check-defaults | 858 | 0.0445 (23.0) | 74 | 0.9539 | 0.9775 | -0.0235 |
| type-unsatisfiable | 858 | 0.0074 (3.0) | 4 | 0.9994 | 0.9994 | +0.0000 |
| typeid-consistency | 0 | 0.1046 (82.0) | 218 | 0.8839 | 0.9091 | -0.0252 |
| verbose | 315 | 0.0303 (13.0) | 26 | 0.9439 | 0.9787 | -0.0348 |

## 考察

### GOLD誘導スワップ vs IDF独立処理

- A > B: 0/5  B > A: 4/5

```
IDF²重み付き coverage での差が生じる条件:
  GOLD誘導スワップが有利 ← 高IDF gramが k*整列ペアに多く含まれる
  IDF独立処理が有利 ← 高IDF gramが位相的に分散 (整列ペアに入らない)

PSR (peak / |Gi_only|+|Gj_only|) は xcorr の集中度:
  PSR高 → gi_only と gj_only が GOLD空間で一点に集中
        → k*整列ペアが多い → GOLD誘導スワップ有効
  PSR低 → 位相散在 → GOLD誘導効果小
```
