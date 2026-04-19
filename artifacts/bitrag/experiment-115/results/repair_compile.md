# E115-REPAIR-COMPILE — 行レベル再構成 + rustc 通過率

## 通過率

| strategy | pass | total | rate |
|---|---|---|---|
| T0.buggy | 1 | 5 | **0.20** |
| T1.gold | 4 | 5 | **0.80** |
| T2.oracle | 2 | 5 | **0.40** |
| T3.pred | 2 | 5 | **0.40** |

## 通過率 (typeid-consistency 除外)

| strategy | pass | total | rate |
|---|---|---|---|
| T0.buggy | 1 | 4 | **0.25** |
| T1.gold | 4 | 4 | **1.00** |
| T2.oracle | 2 | 4 | **0.50** |
| T3.pred | 2 | 4 | **0.50** |

## 詳細

| pair | strategy | lines | pass | first_error |
|---|---|---|---|---|
| type-ascription | T0.buggy | 38 | ❌ | error[E0554]: `#![feature]` may not be used on the stable release channel |
| type-ascription | T1.gold | 33 | ✅ |  |
| type-ascription | T2.oracle | 25 | ❌ | error[E0425]: cannot find value `C2` in this scope |
| type-ascription | T3.pred | 12 | ❌ | error: unexpected closing delimiter: `}` |
| typeid-consistency | T0.buggy | 93 | ❌ | error[E0463]: can't find crate for `typeid_consistency_aux1` |
| typeid-consistency | T1.gold | 111 | ❌ | error[E0463]: can't find crate for `typeid_consistency_aux1` |
| typeid-consistency | T2.oracle | 77 | ❌ | error[E0463]: can't find crate for `typeid_consistency_aux1` |
| typeid-consistency | T3.pred | 20 | ❌ | error: unexpected closing delimiter: `}` |
| type-check-defaults | T0.buggy | 27 | ❌ | error[E0277]: a value of type `i32` cannot be built from an iterator over elements of type `i32` |
| type-check-defaults | T1.gold | 21 | ✅ |  |
| type-check-defaults | T2.oracle | 12 | ✅ |  |
| type-check-defaults | T3.pred | 6 | ✅ |  |
| type-unsatisfiable | T0.buggy | 59 | ✅ |  |
| type-unsatisfiable | T1.gold | 44 | ✅ |  |
| type-unsatisfiable | T2.oracle | 50 | ❌ | error: unexpected closing delimiter: `}` |
| type-unsatisfiable | T3.pred | 10 | ✅ |  |
| verbose | T0.buggy | 13 | ❌ | error[E0308]: mismatched types |
| verbose | T1.gold | 6 | ✅ |  |
| verbose | T2.oracle | 5 | ✅ |  |
| verbose | T3.pred | 2 | ❌ | error: unexpected closing delimiter: `}` |
