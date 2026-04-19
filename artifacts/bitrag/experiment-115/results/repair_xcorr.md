# E115-REPAIR-XCORR — 実験22/23 由来 shift+popcount による Rust 修復

## 仮説

- H1. K を増やすと隣接 gram ずれを吸収し pool 内マッチが増える
- H2. K∈{1,2,3} で T4.pred_gold (K=0) より jaccard/pass が改善
- H3. 過度の K は構造破壊で劣化

## K 別集計 (typeid 除外)

| K | pass | rate | jaccard | composite |
|---|---|---|---|---|
| 0 | 0/4 | 0.00 | 0.092 | 0.000 |
| 1 | 0/4 | 0.00 | 0.092 | 0.000 |
| 2 | 0/4 | 0.00 | 0.091 | 0.000 |
| 3 | 0/4 | 0.00 | 0.086 | 0.000 |

## ベースライン比較

| 戦略 | rate | jaccard | comp |
|---|---|---|---|
| T3.pred_del (削除のみ) | 0.50 | 0.130 | 0.065 |
| T4.pred_gold K=0 置換 | 0.00 | 0.092 | 0.000 |

## 詳細 (per K, per pair)

| K | pair | LOC | pass | jaccard | first_error |
|---|------|-----|------|---------|-------------|
| 0 | type-ascription | 20 | ❌ | 0.062 | error: mismatched closing delimiter: `)` |
| 0 | typeid-consistency | 45 | ❌ | 0.021 | error: this file contains an unclosed delimiter |
| 0 | type-check-defaults | 11 | ❌ | 0.059 | error: this file contains an unclosed delimiter |
| 0 | type-unsatisfiable | 40 | ❌ | 0.023 | error: this file contains an unclosed delimiter |
| 0 | verbose | 5 | ❌ | 0.222 | error: this file contains an unclosed delimiter |
| 1 | type-ascription | 20 | ❌ | 0.062 | error: this file contains an unclosed delimiter |
| 1 | typeid-consistency | 45 | ❌ | 0.021 | error: this file contains an unclosed delimiter |
| 1 | type-check-defaults | 11 | ❌ | 0.059 | error: this file contains an unclosed delimiter |
| 1 | type-unsatisfiable | 40 | ❌ | 0.023 | error: this file contains an unclosed delimiter |
| 1 | verbose | 5 | ❌ | 0.222 | error: this file contains an unclosed delimiter |
| 2 | type-ascription | 21 | ❌ | 0.061 | error: this file contains an unclosed delimiter |
| 2 | typeid-consistency | 48 | ❌ | 0.021 | error: this file contains an unclosed delimiter |
| 2 | type-check-defaults | 11 | ❌ | 0.059 | error: this file contains an unclosed delimiter |
| 2 | type-unsatisfiable | 41 | ❌ | 0.023 | error: this file contains an unclosed delimiter |
| 2 | verbose | 5 | ❌ | 0.222 | error: this file contains an unclosed delimiter |
| 3 | type-ascription | 21 | ❌ | 0.061 | error: this file contains an unclosed delimiter |
| 3 | typeid-consistency | 48 | ❌ | 0.021 | error: this file contains an unclosed delimiter |
| 3 | type-check-defaults | 11 | ❌ | 0.059 | error: this file contains an unclosed delimiter |
| 3 | type-unsatisfiable | 41 | ❌ | 0.023 | error: this file contains an unclosed delimiter |
| 3 | verbose | 6 | ❌ | 0.200 | error: this file contains an unclosed delimiter |
