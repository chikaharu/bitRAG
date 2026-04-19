# E115-REPAIR-BINARY — gram-level KEEP/DELETE 二値分類

- 5 (buggy, gold) ペア × char n-gram (n=2,3,4)
- per-gram 256-bit signature, XCORR baseline, leave-one-pair-out

## 結果

| held-out | n_test | KEEP | DEL | TP | FP | TN | FN | P | R | F1 | acc |
|----------|--------|------|-----|----|----|----|----|---|---|----|----|
| type-ascription | 1250 | 835 | 415 | 468 | 167 | 248 | 367 | 0.737 | 0.560 | **0.637** | 0.573 |
| typeid-consistency | 1753 | 1535 | 218 | 901 | 90 | 128 | 634 | 0.909 | 0.587 | **0.713** | 0.587 |
| type-check-defaults | 1092 | 649 | 443 | 394 | 222 | 221 | 255 | 0.640 | 0.607 | **0.623** | 0.563 |
| type-unsatisfiable | 1262 | 859 | 403 | 484 | 169 | 234 | 375 | 0.741 | 0.563 | **0.640** | 0.569 |
| verbose | 667 | 264 | 403 | 160 | 151 | 252 | 104 | 0.514 | 0.606 | **0.557** | 0.618 |

## マクロ平均
- P 0.708 / R 0.585 / **F1 0.634**
