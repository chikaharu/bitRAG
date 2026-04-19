# E83 — 5 ターゲット rustc 直接コンパイル + 修復軌跡突合

rustc 1.88, `--edition 2021 --crate-type lib --emit=metadata -A warnings`

## Phase 1 — buggy / gold 直接コンパイル

| target | buggy_ok | buggy_errors | gold_ok | gold_errors | Σ\|ΔA[k]\| |
|---|---|---|---|---|---|
| type-ascription | false | 2 | true | 0 | 833222 |
| type-check-defaults | false | 8 | true | 0 | 1341860 |
| type-unsatisfiable | true | 0 | true | 0 | 936302 |
| typeid-consistency | false | 3 | false | 3 | 1214348 |
| verbose | false | 2 | true | 0 | 694574 |

## Phase 2 — greedy steepest descent 修復軌跡 (per step)

各ステップで buggy のチャンク 1 つを gold で置換し、その時点のバイト列を rustc にかける。
step=0 は buggy 原本, step=16 は全 16 チャンク適用後。


### type-ascription

| step | chunk | L1_spec(E83 再計算) | L1_spec(E80 既出) | rustc_ok | rustc_errors | bytes |
|---|---|---|---|---|---|---|
| 0 | (init) | 833222 | 833222 | false | 2 | 958 |
| 1 | c12 | 826326 | 826326 | false | 3 | 958 |
| 2 | c7 | 819760 | 819760 | false | 3 | 958 |
| 3 | c14 | 813844 | 813844 | false | 3 | 958 |
| 4 | c1 | 810108 | 810108 | false | 3 | 958 |
| 5 | c2 | 807590 | 807590 | false | 4 | 958 |
| 6 | c6 | 806626 | 806626 | false | 4 | 958 |
| 7 | c11 | 805314 | 805314 | false | 4 | 958 |
| 8 | c8 | 804666 | 804666 | false | 4 | 958 |
| 9 | c3 | 804154 | 804154 | false | 5 | 958 |
| 10 | c15 | 804154 | 804154 | false | 5 | 958 |
| 11 | c9 | 804352 | 804352 | false | 5 | 958 |
| 12 | c0 | 805898 | 805898 | false | 5 | 958 |
| 13 | c10 | 807822 | 807822 | false | 5 | 958 |
| 14 | c5 | 809844 | 809844 | false | 5 | 958 |
| 15 | c4 | 811860 | 811860 | false | 4 | 958 |
| 16 | c13 | 815508 | 815508 | false | 4 | 958 |

### type-check-defaults

| step | chunk | L1_spec(E83 再計算) | L1_spec(E80 既出) | rustc_ok | rustc_errors | bytes |
|---|---|---|---|---|---|---|
| 0 | (init) | 1341860 | 1341860 | false | 8 | 979 |
| 1 | c7 | 1333904 | 1333904 | false | 2 | 979 |
| 2 | c6 | 1327154 | 1327154 | false | 2 | 979 |
| 3 | c3 | 1320634 | 1320634 | false | 4 | 979 |
| 4 | c5 | 1315664 | 1315664 | false | 4 | 979 |
| 5 | c9 | 1311202 | 1311202 | false | 4 | 979 |
| 6 | c4 | 1307096 | 1307096 | false | 4 | 979 |
| 7 | c13 | 1305598 | 1305598 | false | 4 | 979 |
| 8 | c14 | 1305380 | 1305380 | false | 4 | 979 |
| 9 | c0 | 1305380 | 1305380 | false | 4 | 979 |
| 10 | c15 | 1305380 | 1305380 | false | 4 | 979 |
| 11 | c10 | 1305534 | 1305534 | false | 4 | 979 |
| 12 | c11 | 1307310 | 1307310 | false | 4 | 979 |
| 13 | c8 | 1309114 | 1309114 | false | 4 | 979 |
| 14 | c2 | 1312060 | 1312060 | false | 6 | 979 |
| 15 | c1 | 1316138 | 1316138 | false | 6 | 979 |
| 16 | c12 | 1320908 | 1320908 | false | 6 | 979 |

### type-unsatisfiable

| step | chunk | L1_spec(E83 再計算) | L1_spec(E80 既出) | rustc_ok | rustc_errors | bytes |
|---|---|---|---|---|---|---|
| 0 | (init) | 936302 | 936302 | true | 0 | 1216 |
| 1 | c10 | 928820 | 928820 | false | 2 | 1216 |
| 2 | c11 | 922780 | 922780 | false | 2 | 1216 |
| 3 | c6 | 918582 | 918582 | false | 2 | 1216 |
| 4 | c14 | 914980 | 914980 | false | 2 | 1216 |
| 5 | c15 | 911528 | 911528 | false | 2 | 1216 |
| 6 | c3 | 908278 | 908278 | false | 3 | 1216 |
| 7 | c4 | 906956 | 906956 | false | 3 | 1216 |
| 8 | c13 | 905894 | 905894 | false | 3 | 1216 |
| 9 | c1 | 905816 | 905816 | false | 2 | 1216 |
| 10 | c12 | 906332 | 906332 | false | 2 | 1216 |
| 11 | c0 | 907830 | 907830 | false | 3 | 1216 |
| 12 | c8 | 909704 | 909704 | false | 3 | 1216 |
| 13 | c5 | 912638 | 912638 | false | 3 | 1216 |
| 14 | c2 | 918516 | 918516 | false | 3 | 1216 |
| 15 | c9 | 924710 | 924710 | false | 3 | 1216 |
| 16 | c7 | 932294 | 932294 | false | 3 | 1216 |

### typeid-consistency

| step | chunk | L1_spec(E83 再計算) | L1_spec(E80 既出) | rustc_ok | rustc_errors | bytes |
|---|---|---|---|---|---|---|
| 0 | (init) | 1214348 | 1214348 | false | 3 | 3534 |
| 1 | c9 | 1203424 | 1203424 | false | 3 | 3534 |
| 2 | c8 | 1194152 | 1194152 | false | 3 | 3534 |
| 3 | c13 | 1185408 | 1185408 | false | 4 | 3534 |
| 4 | c1 | 1176890 | 1176890 | false | 3 | 3534 |
| 5 | c12 | 1169814 | 1169814 | false | 3 | 3534 |
| 6 | c14 | 1164406 | 1164406 | false | 3 | 3534 |
| 7 | c7 | 1159434 | 1159434 | false | 3 | 3534 |
| 8 | c6 | 1153970 | 1153970 | false | 3 | 3534 |
| 9 | c11 | 1150024 | 1150024 | false | 3 | 3534 |
| 10 | c15 | 1148246 | 1148246 | false | 3 | 3534 |
| 11 | c4 | 1146564 | 1146564 | false | 3 | 3534 |
| 12 | c0 | 1145238 | 1145238 | false | 3 | 3534 |
| 13 | c2 | 1145424 | 1145424 | false | 3 | 3534 |
| 14 | c3 | 1146442 | 1146442 | false | 3 | 3534 |
| 15 | c5 | 1150542 | 1150542 | false | 3 | 3534 |
| 16 | c10 | 1161010 | 1161010 | false | 3 | 3534 |

### verbose

| step | chunk | L1_spec(E83 再計算) | L1_spec(E80 既出) | rustc_ok | rustc_errors | bytes |
|---|---|---|---|---|---|---|
| 0 | (init) | 694574 | 694574 | false | 2 | 407 |
| 1 | c4 | 691846 | 691846 | false | 2 | 407 |
| 2 | c12 | 689538 | 689538 | false | 2 | 407 |
| 3 | c11 | 687870 | 687870 | false | 2 | 407 |
| 4 | c9 | 686954 | 686954 | false | 2 | 407 |
| 5 | c2 | 686486 | 686486 | false | 2 | 407 |
| 6 | c8 | 686168 | 686168 | false | 2 | 407 |
| 7 | c6 | 686052 | 686052 | false | 2 | 407 |
| 8 | c1 | 686048 | 686048 | false | 2 | 407 |
| 9 | c13 | 686048 | 686048 | false | 2 | 407 |
| 10 | c14 | 686048 | 686048 | false | 2 | 407 |
| 11 | c15 | 686048 | 686048 | false | 2 | 407 |
| 12 | c0 | 686188 | 686188 | false | 2 | 407 |
| 13 | c3 | 687202 | 687202 | false | 2 | 407 |
| 14 | c10 | 688482 | 688482 | false | 2 | 407 |
| 15 | c5 | 691334 | 691334 | false | 3 | 407 |
| 16 | c7 | 694500 | 694500 | false | 2 | 407 |

## Phase 3 — 突合サマリ

| target | Σ\|ΔA[k]\| | buggy_compile | gold_compile | first_step_compile_ok | final_step_compile_ok |
|---|---|---|---|---|---|
| type-ascription | 833222 | false | true | (never) | (never) |
| type-check-defaults | 1341860 | false | true | (never) | (never) |
| type-unsatisfiable | 936302 | true | true | 0 | 0 |
| typeid-consistency | 1214348 | false | false | (never) | (never) |
| verbose | 694574 | false | true | (never) | (never) |
