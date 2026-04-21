# 実験テンプレート (`experiment_template/`)

新規実験はこのディレクトリを `experiment-NNN-<slug>/` にコピーして使う。
ディレクトリ名のみ ASCII (rustc/clang リンカが日本語パスで失敗するため)。

## 規約

- Rust CLI バイナリ 1 本 (`bin = experiment-template`、コピー後にリネーム)
- サブコマンド 3 種を必ず備える:
  - `run` — 主処理。結果は stdout に JSON 1 行
  - `doe` — 実験計画法の因子・水準・直交配列・候補未来線を JSON で列挙
  - `observe` — 直前出力を読んで OODA の Observe ブロックを生成
- f32/f64 禁止 (`run.sh` が事前に grep で弾く)
- 結果は `results/` 配下に保存
- 1 周終わるごとに `../OODAテンプレート.md` を複製して 1 レコード書き、`../OODA_history.json` に追記する

## 走らせ方

```sh
./run.sh
```

scheduler に投げる場合:

```sh
qsub "cd $(pwd) && ./run.sh"
```
