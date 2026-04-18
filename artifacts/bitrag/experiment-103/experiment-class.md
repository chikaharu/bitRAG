# 実験No.103 実験クラス

## クラス
**SYNTHESIS — bitRAG 検索のみで実行可能な Rust ソースを合成**

## 目的
LLM・学習可能パラメータを一切用いず、`dataset-rustc-ui/pass` の正答コーパス上の
ビット演算 (FNV-1a 3-byte n-gram + IDF² + 整数密度ランク) のみで、サンプルクエリ
に対し rustc を通過する Rust ソースを生成する。

## 入力
- 自然言語/疑似コード混じりのクエリ文字列 (例: `const static fn main`)
- 正答コーパス: `artifacts/bitrag/dataset-rustc-ui/pass/*.rs` (200 ファイル)

## 出力
- 単一 `.rs` ファイル (`results/synth_*.rs`)
- rustc stderr (失敗ケースのみ `*.stderr.txt`)
- 合成メタデータ TSV (`results/synth_log.tsv`) と Markdown サマリ (`results/result.md`)

## 成功条件
- 少なくとも 1 サンプルクエリで rustc が通過すること
- ★ 望ましくは use または type を保持したまま通過するクエリが ≥ 1
  (= スタブ退化でない真の合成)

## バリデータ
`smoke_test.sh` が次をすべて確認する:
- バイナリの正常終了
- `[E103] loading corpus` / `corpus snippets:` / `vocab:` / `[E103 FINAL] rustc-pass` の stdout マーカー
- `results/synth_*.rs` が ≥ 1 件
- 通過件数 ≥ 1

## 棄却条件
- すべてのサンプルクエリで rustc 不通過 → `panic!("E103 FATAL")`
- ranking に float / 学習パラメータが混入 → 規約違反としてやり直し
