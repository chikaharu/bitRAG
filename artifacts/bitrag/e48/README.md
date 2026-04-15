# E48: コンパイル誘導型虚構トークン探索（XOR 反パターン埋め込み）

## 概要

Rust コードの `___` プレースホルダーに候補トークンを虚構挿入し、
`rustc --edition 2021` でコンパイルチェックを行う実験バイナリ。

コンパイル失敗した候補のビットセットを **XOR 全反転（NOT）** して「反パターン」に変換し、
XNOR 類似度空間で「方向の反転」として失敗信号を埋め込む。

## ビット演算原理

```
コンテキストビット C = 32bit fingerprint(コード - プレースホルダー)
候補ビット         T = 32bit fingerprint(トークン)
XNOR スコア        = popcount(XNOR(C, T)) / 32

失敗後:
  T' = NOT(T)   ←─ XOR 0xFFFF_FFFF（全ビット反転）
  スコア'  = popcount(XNOR(C, T')) / 32 = 1 - スコア
```

## ビルド

```sh
cd artifacts/bitrag/e48
cargo build --release
```

## 使い方

```sh
# stdin からコードテンプレートを渡す
echo 'fn main() { let x: ___ = 42; }' | ./target/release/bitrag_e48

# CLI 引数で渡す
./target/release/bitrag_e48 'fn add(x: i32) -> i32 { x ___ 1 }'

# 候補数を変更（デフォルト: 10, 最大: 50）
./target/release/bitrag_e48 --top-k 5 'fn main() { let _: ___ = 1u8; }'
./target/release/bitrag_e48 -k 15 'fn main() { let _: ___ = 1u8; }'
```

## JSON 出力モード

```sh
./target/release/bitrag_e48 --json 'fn main() { let x: ___ = 42; }'
```

`--json` を指定すると、候補ごとの結果を JSON Lines として出力します：

```json
{"token":"i32","original_score":0.75,"compiled":true,"bits_before":"...","bits_after":"...","xnor_score_after":0.75}
{"token":"Vec<i32>","original_score":0.81,"compiled":false,"bits_before":"...","bits_after":"...","xnor_score_after":0.19}
```

## 実装上の注意

- **類似度行列**: 全候補 × コンテキストの XNOR スコアを「直接計算」し上位 K 件を選択。
  行列を明示的に構築・保存するのではなく、同等のランキングをオンザフライで計算しています。
- **プレースホルダー制約**: `___` は 1 個のみ許可。複数ある場合はエラー終了します。

## 既知の制限

- プレースホルダー `___` は 1 個のみ対応（複数同時探索は Out of scope）
- 候補語彙はバイナリに埋め込まれた固定リスト（LLM 推論との連携なし）
- 探索履歴は永続化されない（セッション内のみ）
