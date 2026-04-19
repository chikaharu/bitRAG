# E115 言語分類 — bit-gram 決定木

- 言語: rust, c, go, javascript, python
- 特徴次元: 1084 (popcount + k=2..5 bit-gram)
- 総データ: 787 件 (train=629, test=158)
- 学習時間: 213 ms

## 精度

- **テスト**: 0.5696 (90/158)
- 学習: 0.7170 (451/629)

## 混同行列

| true \ pred | rust | c | go | javascript | python | total |
|---|---|---|---|---|---|---|
| **rust** | 19★ | 8 | 6 | 4 | 1 | 38 |
| **c** | 3 | 29★ | 6 | 4 | 2 | 44 |
| **go** | 4 | 5 | 28★ | 2 | 1 | 40 |
| **javascript** | 7 | 5 | 2 | 11★ | 0 | 25 |
| **python** | 4 | 1 | 3 | 0 | 3★ | 11 |

## 決定木 (max_depth=10)

```
bit720 <= 0.50
  bit140 <= 0.50
    bit333 <= 0.50
      bit1019 <= 0.50
        bit287 <= 0.50
          [Leaf] class=rust samples=27 dist=[10, 5, 3, 4, 5]
        else
          [Leaf] class=go samples=9 dist=[0, 0, 8, 1, 0]
      else
        [Leaf] class=rust samples=16 dist=[15, 0, 0, 1, 0]
    else
      bit61 <= 0.50
        [Leaf] class=go samples=5 dist=[1, 1, 2, 0, 1]
      else
        [Leaf] class=python samples=19 dist=[0, 0, 0, 1, 18]
  else
    bit128 <= 0.50
      [Leaf] class=python samples=11 dist=[2, 1, 2, 2, 4]
    else
      bit78 <= 0.50
        [Leaf] class=rust samples=5 dist=[1, 1, 1, 1, 1]
      else
        [Leaf] class=go samples=77 dist=[1, 0, 75, 0, 1]
else
  bit731 <= 0.50
    bit890 <= 0.50
      bit638 <= 0.50
        bit947 <= 0.50
          bit478 <= 0.50
            [Leaf] class=javascript samples=46 dist=[1, 0, 0, 44, 1]
          else
            [Leaf] class=javascript samples=5 dist=[2, 0, 0, 3, 0]
        else
          [Leaf] class=rust samples=10 dist=[4, 0, 2, 3, 1]
      else
        [Leaf] class=go samples=11 dist=[2, 2, 4, 1, 2]
    else
      k5_01110 <= 0.02
        bit896 <= 0.50
          [Leaf] class=rust samples=16 dist=[14, 1, 0, 0, 1]
        else
          [Leaf] class=javascript samples=7 dist=[2, 0, 1, 3, 1]
      else
        bit160 <= 0.50
          [Leaf] class=go samples=8 dist=[0, 0, 7, 0, 1]
        else
          [Leaf] class=javascript samples=12 dist=[2, 1, 1, 4, 4]
  else
    bit627 <= 0.50
      [Leaf] class=c samples=67 dist=[2, 56, 6, 2, 1]
    else
      bit473 <= 0.50
        bit371 <= 0.50
          [Leaf] class=go samples=5 dist=[1, 1, 2, 1, 0]
        else
          [Leaf] class=rust samples=26 dist=[25, 0, 0, 0, 1]
      else
        bit972 <= 0.50
          bit481 <= 0.50
            [Leaf] class=javascript samples=10 dist=[0, 2, 0, 7, 1]
          else
            bit123 <= 0.50
              [Leaf] class=c samples=5 dist=[0, 5, 0, 0, 0]
            else
              [Leaf] class=go samples=14 dist=[0, 2, 11, 1, 0]
        else
          bit12 <= 0.50
            [Leaf] class=go samples=13 dist=[0, 1, 8, 0, 4]
          else
            bit908 <= 0.50
              bit462 <= 0.50
                [Leaf] class=javascript samples=7 dist=[1, 1, 1, 4, 0]
              else
                [Leaf] class=rust samples=17 dist=[17, 0, 0, 0, 0]
            else
              bit880 <= 0.50
                [Leaf] class=c samples=19 dist=[0, 17, 1, 1, 0]
              else
                bit311 <= 0.50
                  [Leaf] class=rust samples=11 dist=[10, 0, 1, 0, 0]
                else
                  bit65 <= 0.50
                    [Leaf] class=rust samples=16 dist=[11, 2, 1, 1, 1]
                  else
                    bit310 <= 0.50
                      [Leaf] class=c samples=9 dist=[0, 9, 0, 0, 0]
                    else
                      bit740 <= 0.50
                        [Leaf] class=go samples=7 dist=[1, 0, 5, 1, 0]
                      else
                        [Leaf] class=c samples=119 dist=[37, 48, 11, 4, 19]
```
