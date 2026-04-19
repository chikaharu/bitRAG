# 実験No.75: 保存則の破裂点 — 4ビット演算ニブル全状態列挙

## Section 1: 16状態の論理分類

```
4ビット演算ニブル: [L_del | R_del | L_ins | R_ins]
                    bit3    bit2    bit1    bit0
del_side = (op >> 2) & 3
ins_side = op & 3
保存則:  popcount(del_side) == popcount(ins_side)
論理式:  (del_side == ins_side)
      OR (del_side ∉ {00,11} AND ins_side ∉ {00,11})
```

| op | 2進 | 操作 | Δ|Gv| | 保存則 | 論理式 |
|---|---|---|---|---|---|
| 0h | 0000 | no-op | 0 | ✓ | ✓ |
| 1h | 0001 | R_ins | +1 | 破裂 | ✓ |
| 2h | 0010 | L_ins | +1 | 破裂 | ✓ |
| 3h | 0011 | L_ins+R_ins | +2 | 破裂 | ✓ |
| 4h | 0100 | R_del | -1 | 破裂 | ✓ |
| 5h | 0101 | R_del+R_ins | 0 | ✓ | ✓ |
| 6h | 0110 | R_del+L_ins | 0 | ✓ | ✓ |
| 7h | 0111 | R_del+L_ins+R_ins | +1 | 破裂 | ✓ |
| 8h | 1000 | L_del | -1 | 破裂 | ✓ |
| 9h | 1001 | L_del+R_ins | 0 | ✓ | ✓ |
| Ah | 1010 | L_del+L_ins | 0 | ✓ | ✓ |
| Bh | 1011 | L_del+L_ins+R_ins | +1 | 破裂 | ✓ |
| Ch | 1100 | L_del+R_del | -2 | 破裂 | ✓ |
| Dh | 1101 | L_del+R_del+R_ins | -1 | 破裂 | ✓ |
| Eh | 1110 | L_del+R_del+L_ins | -1 | 破裂 | ✓ |
| Fh | 1111 | L_del+R_del+L_ins+R_ins | 0 | ✓ | ✓ |

## Section 2: ペア別シミュレーション (全16状態)

### ペア: type-ascription
|Gi_only|=415 |Gj_only|=99 初期gold被覆=0.8940

| op | 操作 | 保存則 | Δ|Gv|/step | 最終gold被覆 | k*(到達step) |
|---|---|---|---|---|---|
| 1001 | L_del+R_ins | ✓ | 0 | 1.0000 | 99 |
| 0110 | R_del+L_ins | ✓ | 0 | 0.8940 | 未達(0.894) |
| 0001 | R_ins | 破裂 | +1 | 1.0000 | 99 |
| 1000 | L_del | 破裂 | -1 | 0.8940 | 未達(0.894) |
| 0011 | L_ins+R_ins | 破裂 | +2 | 1.0000 | 99 |
| 1100 | L_del+R_del | 破裂 | -2 | 0.8940 | 未達(0.894) |
| 1111 | L_del+R_del+L_ins+R_ins | ✓ | 0 | 1.0000 | 99 |
| 1010 | L_del+L_ins | ✓ | 0 | 0.8940 | 未達(0.894) |
| 0101 | R_del+R_ins | ✓ | 0 | 1.0000 | 99 |

グラフ: `artifacts/bitrag/experiment-75/results/rupture_type-ascription.png`

### ペア: type-check-defaults
|Gi_only|=443 |Gj_only|=74 初期gold被覆=0.8976

| op | 操作 | 保存則 | Δ|Gv|/step | 最終gold被覆 | k*(到達step) |
|---|---|---|---|---|---|
| 1001 | L_del+R_ins | ✓ | 0 | 1.0000 | 74 |
| 0110 | R_del+L_ins | ✓ | 0 | 0.8976 | 未達(0.898) |
| 0001 | R_ins | 破裂 | +1 | 1.0000 | 74 |
| 1000 | L_del | 破裂 | -1 | 0.8976 | 未達(0.898) |
| 0011 | L_ins+R_ins | 破裂 | +2 | 1.0000 | 74 |
| 1100 | L_del+R_del | 破裂 | -2 | 0.8976 | 未達(0.898) |
| 1111 | L_del+R_del+L_ins+R_ins | ✓ | 0 | 1.0000 | 74 |
| 1010 | L_del+L_ins | ✓ | 0 | 0.8976 | 未達(0.898) |
| 0101 | R_del+R_ins | ✓ | 0 | 1.0000 | 74 |

グラフ: `artifacts/bitrag/experiment-75/results/rupture_type-check-defaults.png`

### ペア: type-unsatisfiable
|Gi_only|=403 |Gj_only|=4 初期gold被覆=0.9954

| op | 操作 | 保存則 | Δ|Gv|/step | 最終gold被覆 | k*(到達step) |
|---|---|---|---|---|---|
| 1001 | L_del+R_ins | ✓ | 0 | 1.0000 | 4 |
| 0110 | R_del+L_ins | ✓ | 0 | 0.9954 | 未達(0.995) |
| 0001 | R_ins | 破裂 | +1 | 1.0000 | 4 |
| 1000 | L_del | 破裂 | -1 | 0.9954 | 未達(0.995) |
| 0011 | L_ins+R_ins | 破裂 | +2 | 1.0000 | 4 |
| 1100 | L_del+R_del | 破裂 | -2 | 0.9954 | 未達(0.995) |
| 1111 | L_del+R_del+L_ins+R_ins | ✓ | 0 | 1.0000 | 4 |
| 1010 | L_del+L_ins | ✓ | 0 | 0.9954 | 未達(0.995) |
| 0101 | R_del+R_ins | ✓ | 0 | 1.0000 | 4 |

グラフ: `artifacts/bitrag/experiment-75/results/rupture_type-unsatisfiable.png`

### ペア: typeid-consistency
|Gi_only|=218 |Gj_only|=566 初期gold被覆=0.7306

| op | 操作 | 保存則 | Δ|Gv|/step | 最終gold被覆 | k*(到達step) |
|---|---|---|---|---|---|
| 1001 | L_del+R_ins | ✓ | 0 | 1.0000 | 566 |
| 0110 | R_del+L_ins | ✓ | 0 | 0.7306 | 未達(0.731) |
| 0001 | R_ins | 破裂 | +1 | 1.0000 | 566 |
| 1000 | L_del | 破裂 | -1 | 0.7306 | 未達(0.731) |
| 0011 | L_ins+R_ins | 破裂 | +2 | 1.0000 | 566 |
| 1100 | L_del+R_del | 破裂 | -2 | 0.7306 | 未達(0.731) |
| 1111 | L_del+R_del+L_ins+R_ins | ✓ | 0 | 1.0000 | 566 |
| 1010 | L_del+L_ins | ✓ | 0 | 0.7306 | 未達(0.731) |
| 0101 | R_del+R_ins | ✓ | 0 | 1.0000 | 566 |

グラフ: `artifacts/bitrag/experiment-75/results/rupture_typeid-consistency.png`

### ペア: verbose
|Gi_only|=403 |Gj_only|=26 初期gold被覆=0.9103

| op | 操作 | 保存則 | Δ|Gv|/step | 最終gold被覆 | k*(到達step) |
|---|---|---|---|---|---|
| 1001 | L_del+R_ins | ✓ | 0 | 1.0000 | 26 |
| 0110 | R_del+L_ins | ✓ | 0 | 0.9103 | 未達(0.910) |
| 0001 | R_ins | 破裂 | +1 | 1.0000 | 26 |
| 1000 | L_del | 破裂 | -1 | 0.9103 | 未達(0.910) |
| 0011 | L_ins+R_ins | 破裂 | +2 | 1.0000 | 26 |
| 1100 | L_del+R_del | 破裂 | -2 | 0.9103 | 未達(0.910) |
| 1111 | L_del+R_del+L_ins+R_ins | ✓ | 0 | 1.0000 | 26 |
| 1010 | L_del+L_ins | ✓ | 0 | 0.9103 | 未達(0.910) |
| 0101 | R_del+R_ins | ✓ | 0 | 1.0000 | 26 |

グラフ: `artifacts/bitrag/experiment-75/results/rupture_verbose.png`

## Section 3: 全ペア × 全16状態 gold被覆率(最終)

| op | 操作 | 保存 | Δ | type- | type- | type- | typei | verbo |
|---|---|---|---|---|---|---|---|---|
| 0000 | no-op | ✓ | = | 0.89 | 0.90 | 1.00 | 0.73 | 0.91 |
| 0001 | R_ins | × | +1 | k=99 | k=74 | k=4 | k=566 | k=26 |
| 0010 | L_ins | × | +1 | 0.89 | 0.90 | 1.00 | 0.73 | 0.91 |
| 0011 | L_ins+R_ins | × | +2 | k=99 | k=74 | k=4 | k=566 | k=26 |
| 0100 | R_del | × | -1 | 0.89 | 0.90 | 1.00 | 0.73 | 0.91 |
| 0101 | R_del+R_ins | ✓ | = | k=99 | k=74 | k=4 | k=566 | k=26 |
| 0110 | R_del+L_ins | ✓ | = | 0.89 | 0.90 | 1.00 | 0.73 | 0.91 |
| 0111 | R_del+L_ins+R_ins | × | +1 | k=99 | k=74 | k=4 | k=566 | k=26 |
| 1000 | L_del | × | -1 | 0.89 | 0.90 | 1.00 | 0.73 | 0.91 |
| 1001 | L_del+R_ins | ✓ | = | k=99 | k=74 | k=4 | k=566 | k=26 |
| 1010 | L_del+L_ins | ✓ | = | 0.89 | 0.90 | 1.00 | 0.73 | 0.91 |
| 1011 | L_del+L_ins+R_ins | × | +1 | k=99 | k=74 | k=4 | k=566 | k=26 |
| 1100 | L_del+R_del | × | -2 | 0.89 | 0.90 | 1.00 | 0.73 | 0.91 |
| 1101 | L_del+R_del+R_ins | × | -1 | k=99 | k=74 | k=4 | k=566 | k=26 |
| 1110 | L_del+R_del+L_ins | × | -1 | 0.89 | 0.90 | 1.00 | 0.73 | 0.91 |
| 1111 | L_del+R_del+L_ins+R_ins | ✓ | = | k=99 | k=74 | k=4 | k=566 | k=26 |

## Section 4: 考察

### 論理演算による保存則
```
del = (op >> 2) & 3        // 上位2bit = 削除側
ins = op & 3               // 下位2bit = 挿入側

conserved = (del == ins)
          | (del != 0 & del != 3 & ins != 0 & ins != 3)

// 等価: del.count_ones() == ins.count_ones()
// 等価: popcount(op >> 2) == popcount(op & 3)
```

### 破裂点の種類
| 種別 | op例 | Δ|Gv| | 意味 |
|---|---|---|---|
| 挿入のみ破裂 | 0001 (R_ins) | +1 | gold gram が追加され続ける。|Gv|は無制限成長 |
| 削除のみ破裂 | 1000 (L_del) | -1 | buggy gram が消える。|Gv|は収縮し最終的に∩のみ |
| 両挿入破裂   | 0011 (両ins) | +2 | 最速成長。gold 被覆が最速だが |Gv| が肥大 |
| 両削除破裂   | 1100 (両del) | -2 | 最速収縮。gram が枯渇 |
| 逆保存       | 0110         |  0 | |Gv|一定だが gold から遠ざかる |

