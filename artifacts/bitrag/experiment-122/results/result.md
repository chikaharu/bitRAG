=== E122-RECNIB-OUT-START ===
# E122: 再帰ハッシュ埋込 + u4×n パッキング窓 bloom

実装:
  - 親 = Brace leaf, 子 = 内部の Stmt leaf
  - 子 hash = bloom_ngram4(子.content) → 256bit を fold して 64bit
  - 64bit を 16 nibble の hex 文字列として親 content に再埋込
  - 親 fp = bloom( 再構築された親 content ) を NGRAM=4 byte もしくは u4×n nibble で取る
  - 比較: E116Plain / NibWin(n) / RecHashByteN4 / RecHashNibN(n) for n in {2,4,8,16}

コーパス: 200 files, 総 leaf: 1778
親 (Stmt 子持ち Brace): 66
平均子数: 1.24

## Part A: 親 Brace leaf top-1 検索 (file-out, 全親 query)

| 名前 | path-rate | same-parent-content | bits/leaf | ms/q |
|------|-----------|---------------------|-----------|------|
| E116Plain (基準) | 0.742 | 0.121 | 256 | 0.00 |
| NibWin(4) u4×4=16bit window | 0.788 | 0.121 | 256 | 0.00 |
| NibWin(8) u4×8=32bit window | 0.758 | 0.121 | 256 | 0.00 |
| NibWin(16) u4×16=64bit window | 0.712 | 0.121 | 256 | 0.00 |
| RecHash + byte NGRAM=4 | 0.667 | 0.121 | 256 | 0.00 |
| RecHash + u4×4 | 0.742 | 0.121 | 256 | 0.00 |
| RecHash + u4×8 | 0.697 | 0.121 | 256 | 0.00 |
| RecHash + u4×16 | 0.576 | 0.121 | 256 | 0.00 |

## Part B: 親 Brace 修復 + rustc verify

| 名前 | n | orig | broken | **repaired** |
|------|---|------|--------|--------------|
| E116Plain (基準) | 6 | 1.000 | 0.000 | **0.500** |
| NibWin(4) u4×4=16bit window | 6 | 1.000 | 0.000 | **0.333** |
| NibWin(8) u4×8=32bit window | 6 | 1.000 | 0.000 | **0.333** |
| NibWin(16) u4×16=64bit window | 6 | 1.000 | 0.000 | **0.333** |
| RecHash + byte NGRAM=4 | 6 | 1.000 | 0.000 | **0.500** |
| RecHash + u4×4 | 6 | 1.000 | 0.000 | **0.667** |
| RecHash + u4×8 | 6 | 1.000 | 0.000 | **0.333** |
| RecHash + u4×16 | 6 | 1.000 | 0.000 | **0.667** |

## Part C: 再帰埋込による content 圧縮率 (parent 単位)

| metric | value |
|--------|-------|
| 親数 (子持ち) | 66 |
| 元 content 平均長 | 46.9 byte |
| 再構築 content 平均長 | 31.6 byte |
| **圧縮率 (rec / orig)** | **0.674** |

=== E122-RECNIB-OUT-END ===
