# 実験No.103 実行条件

## 環境

- ワークスペースルート: `/home/runner/workspace`
- rustc: 同梱の Nix store ツールチェーン (workflow と同じ)
- 言語: Rust 1.x (edition 2021), 依存ゼロ

## パラメータ

| 名前              | 値      | 意味                                                      |
|-------------------|---------|-----------------------------------------------------------|
| `NGRAM`           | 3       | FNV-1a n-gram 幅 (バイト)                                 |
| `TOP_K_USE`       | 6       | use スニペット上位件数                                    |
| `TOP_K_TYPE`      | 3       | type/struct/enum/trait/impl/const/static 上位件数        |
| `TOP_K_FN`        | 3       | fn スニペット上位件数                                    |
| `MAX_SYNTH_ITER`  | 20      | greedy drop-and-retry の最大反復回数                     |
| ranking           | density | `score × 1000 / |snippet.tokens|` の降順 (タイブレーク短文優先) |
| rustc 引数        | `--edition 2021 --crate-type bin -A warnings --emit=metadata` |

## 実行コマンド

```sh
# ビルド
cargo build --manifest-path artifacts/bitrag/experiment-103/Cargo.toml --release

# サンプルクエリ一括 (6 件)
./artifacts/bitrag/experiment-103/target/release/e103_synth

# CLI モード (任意の文字列クエリを 1 件合成)
./artifacts/bitrag/experiment-103/target/release/e103_synth \
    --query "use std collections HashMap fn main" \
    --out artifacts/bitrag/experiment-103/results/synth_cli_demo.rs

# smoke test
bash artifacts/bitrag/experiment-103/smoke_test.sh
```

## 入力

- コーパス: `artifacts/bitrag/dataset-rustc-ui/pass/*.rs` (200 ファイル)
  - 各ファイルから rustc UI ディレクティブ (`//~ ...`, `//@ ...`) を除去後、
    top-level item に分割

## 計測対象

1. corpus snippet 数 / vocab token 数
2. 各サンプルクエリで rustc 通過したか
3. 通過時の greedy 反復回数 (iters) と保持スニペット内訳 (kept(u/t/f))
4. CLI モードで任意クエリが扱えること

## 成功条件

- rustc 通過したクエリ数 ≥ 1 (= 合成器が最低限機能する)
- ★ 望ましくは use または type を保持したまま通過するクエリが ≥ 1 (実合成成立)

## ハードガード

- `RESULTS_DIR` 配下の出力が書けない / 0 件通過の場合は `panic!("E103 FATAL: ...")`
  でハードフェイル (silent fallback 禁止のプロジェクト規約準拠)
