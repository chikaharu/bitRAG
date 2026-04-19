# E115-REPAIR-GOLD — GOLD 推定 (削除+プール置換)

## 集計

| strategy | pass | rate | jaccard | composite |
|---|---|---|---|---|
| T0.buggy | 1 | 0.20 | 0.465 | 0.093 |
| T1.gold | 4 | 0.80 | 1.000 | 0.800 |
| T2.oracle_del | 2 | 0.40 | 0.713 | 0.285 |
| T3.pred_del | 2 | 0.40 | 0.109 | 0.044 |
| T4.pred_gold | 0 | 0.00 | 0.077 | 0.000 |

## 詳細

| pair | strategy | LOC | pass | jaccard | first_error |
|---|---|---|---|---|---|
| type-ascription | T0.buggy | 38 | ❌ | 0.395 | error[E0554]: `#![feature]` may not be used on the stable release channel |
| type-ascription | T1.gold | 33 | ✅ | 1.000 |  |
| type-ascription | T2.oracle_del | 25 | ❌ | 0.600 | error[E0425]: cannot find value `C2` in this scope |
| type-ascription | T3.pred_del | 12 | ❌ | 0.080 | error: unexpected closing delimiter: `}` |
| type-ascription | T4.pred_gold | 20 | ❌ | 0.062 | error: mismatched closing delimiter: `)` |
| typeid-consistency | T0.buggy | 93 | ❌ | 0.588 | error[E0463]: can't find crate for `typeid_consistency_aux1` |
| typeid-consistency | T1.gold | 111 | ❌ | 1.000 | error[E0463]: can't find crate for `typeid_consistency_aux1` |
| typeid-consistency | T2.oracle_del | 77 | ❌ | 0.704 | error[E0463]: can't find crate for `typeid_consistency_aux1` |
| typeid-consistency | T3.pred_del | 20 | ❌ | 0.025 | error: unexpected closing delimiter: `}` |
| typeid-consistency | T4.pred_gold | 45 | ❌ | 0.021 | error: this file contains an unclosed delimiter |
| type-check-defaults | T0.buggy | 27 | ❌ | 0.231 | error[E0277]: a value of type `i32` cannot be built from an iterator over elemen |
| type-check-defaults | T1.gold | 21 | ✅ | 1.000 |  |
| type-check-defaults | T2.oracle_del | 12 | ✅ | 0.429 |  |
| type-check-defaults | T3.pred_del | 6 | ✅ | 0.071 |  |
| type-check-defaults | T4.pred_gold | 11 | ❌ | 0.059 | error: this file contains an unclosed delimiter |
| type-unsatisfiable | T0.buggy | 59 | ✅ | 0.757 |  |
| type-unsatisfiable | T1.gold | 44 | ✅ | 1.000 |  |
| type-unsatisfiable | T2.oracle_del | 50 | ❌ | 1.000 | error: unexpected closing delimiter: `}` |
| type-unsatisfiable | T3.pred_del | 10 | ✅ | 0.036 |  |
| type-unsatisfiable | T4.pred_gold | 40 | ❌ | 0.023 | error: this file contains an unclosed delimiter |
| verbose | T0.buggy | 13 | ❌ | 0.357 | error[E0308]: mismatched types |
| verbose | T1.gold | 6 | ✅ | 1.000 |  |
| verbose | T2.oracle_del | 5 | ✅ | 0.833 |  |
| verbose | T3.pred_del | 2 | ❌ | 0.333 | error: unexpected closing delimiter: `}` |
| verbose | T4.pred_gold | 5 | ❌ | 0.222 | error: this file contains an unclosed delimiter |
