# dataset-rustc-ui — Rust コンパイルベンチマークデータセット

出典: rust-lang/rust `tests/ui/` (2025-04 HEAD, depth=1 sparse checkout)

## 収集条件

| 条件 | 基準 |
|------|------|
| サイズ | ≤ 10 KB |
| 行数 | ≤ 300 行 |
| `#![feature(` | 含まない (nightly 回避) |
| `//@ aux-build:` | 含まない (補助依存回避) |
| `//@ ignore-` / `//@ only-` | 含まない (環境依存回避) |
| E38 重複 | 除外 |

## ラベル定義

| ラベル | アノテーション |
|--------|--------------|
| `pass` | `//@ run-pass` または `//@ check-pass` を含む |
| `fail` | `//~ ERROR` を含み pass アノテーションがない |

## 規模と精度

```
pass: 200 ファイル — actual_ok=185 (92.5%)
fail: 200 ファイル — actual_fail=182 (91.0%)
```

`actual_ok` = `rustc --edition 2021 --crate-type lib --cap-lints allow` の実行結果。
ラベルと実動結果の不一致はUI-testディレクティブ除去後の環境差によるもの。

## ファイル構成

```
dataset-rustc-ui/
  pass/     ← 200 .rs ファイル (pass ラベル)
  fail/     ← 200 .rs ファイル (fail ラベル)
  manifest.tsv ← path/label/actual_ok/bytes/line_count/has_feature/annotations
  README.md
```
