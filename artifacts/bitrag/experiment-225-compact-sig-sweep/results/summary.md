# E225 — compact sig sweep

## 公理 A0

整数演算のみ。浮動小数は使っていない。

## 数学的要点

chain decode の lossless 条件は sig の単射性のみ。4-gram bitmap の XOR 衝突は decode に影響しない。

## 結果

| corpus | alphabet | lossless 境界 SIG_BITS | bytes/char | result |
|---|---:|---:|---:|---|
| 500KB | 99 | 16 | 2 | PASS |
| 2MB | 194 | 32 | 4 | PASS |
| 8MB | 513 | 32 | 4 | PASS |

## 衝突した構成

| SIG_BITS | 500KB collisions | 2MB collisions | 8MB collisions |
|---:|---:|---:|---:|
| 4 | 93 | 188 | 507 |
| 8 | 48 / 59 | 131 / 138 | 443 / 457 |
| 16 | 4 / 0 | 17 / 1 | 65 / 8 |

## 結論

- 2MB corpus では SIG_BITS=32 が lossless 境界だった。
- 8MB corpus でも SIG_BITS=32 が lossless で、4 byte/char を達成した。
- E224 の 1024 bit/sig (= 128 byte/char) に対して、E225 は同じ lossless を 4 byte/char で達成し、32x コンパクトだった。
- SIG_BITS=512 / 1024 も lossless だが、bit-by-bit ROL のため実測は重い。
