# dataset-rustc-ui — Rust コンパイルベンチマークデータセット

出典: rust-lang/rust `tests/ui/` (2025-04 HEAD, depth=1 sparse checkout)

## 収集条件

| 条件 | 基準 |
|------|------|
| サイズ | ≤ 10 KB |
| 行数 | ≤ 300 行 |
| `#![feature(` | 含まない (nightly 回避) |
| `//@ aux-build:` / `//@ aux-crate` | 含まない (補助クレート依存回避) |
| `extern crate ` | 含まない (外部クレート依存回避) |
| `//@ ignore-` / `//@ only-` | 含まない (環境依存回避) |
| E38 重複 | 除外 (56 ファイル) |

rustc 単体で完結するファイルのみを収録。

## ラベル定義

| ラベル | アノテーション |
|--------|--------------|
| `pass` | `//@ run-pass` または `//@ check-pass` を含む |
| `fail` | `//~ ERROR` を含み pass アノテーションがない |

## 規模と精度

```
候補: pass=4558  fail=7065 (フィルタ前 20,241 ファイルから)
収録: pass= 200  fail= 200 (FNV-1a ハッシュ順 先頭 200 件)

ラベル精度 (rustc --edition 2021 --crate-type lib -A warnings):
  pass: actual_ok=187/200 (93.5%)
  fail: actual_fail=196/200 (98.0%)
```

残る不一致 (~5%) はUI-testディレクティブ除去後の環境差によるもの。

## ファイル構成

```
dataset-rustc-ui/
  pass/        ← 200 .rs ファイル (pass ラベル)
  fail/        ← 200 .rs ファイル (fail ラベル)
  manifest.tsv ← path/label/actual_ok/bytes/line_count/has_feature/annotations
  README.md
```

## manifest.tsv 列定義

| 列 | 内容 |
|----|------|
| `path` | ファイルパス (リポジトリルート相対、例: `artifacts/bitrag/dataset-rustc-ui/pass/foo.rs`) |
| `label` | `pass` または `fail` |
| `actual_ok` | rustc 実行結果 (`true`=コンパイル成功) |
| `bytes` | ファイルサイズ (バイト) |
| `line_count` | 行数 |
| `has_feature` | `#![feature(` の有無 (常に false) |
| `annotations` | 検出したアノテーション種別 |

## rustc 検証コマンドの詳細

```
rustc --edition 2021 --crate-type <TYPE> -A warnings --emit=metadata -o <tmp>
```

`<TYPE>` は以下の規則で選択 (UI-testディレクティブ除去後のソースを検査):
- `fn main()` を含む → `bin`
- それ以外 → `lib`

pass/fail ディレクトリにコピーされたファイルは、UI-testディレクティブ (`//~`, `//@ ...`) の
行を除去した上で上記コマンドで検証されています。
