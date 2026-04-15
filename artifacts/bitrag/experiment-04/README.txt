実験No.4

目的
bitset + popcount が naive pair count よりどれだけ高速かを測定する。

観測対象
- 実行時間
- 順位の一致
- スコアの相対関係

結果
- bitset + popcount は naive pair count より大幅に高速だった。
- 順位はほぼ一致した。
- 2次関係を保ったまま、1次計算で近似できた。

考察
この実験は、bitRAG の検索部が「正確さ」と「速度」を両立できることを示す。