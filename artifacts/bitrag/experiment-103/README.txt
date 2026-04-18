実験No.103

目的
  bitRAG (検索のみ・LLM 不使用・学習可能パラメータなし) で
  rustc を通過する Rust ソースを合成できるか検証する。

入力
  - クエリ文字列 (例: "const static fn main")
  - 正答コーパス: artifacts/bitrag/dataset-rustc-ui/pass/*.rs

出力
  results/synth_*.rs              合成された Rust ソース
  results/synth_log.tsv           クエリ × kept(u/t/f) × rustc_ok のフラット表
  results/result.md               バイナリが書く Markdown サマリ

実行
  # ビルド
  cargo build --manifest-path artifacts/bitrag/experiment-103/Cargo.toml --release

  # サンプルクエリ一括 (6 件)
  ./artifacts/bitrag/experiment-103/target/release/e103_synth

  # CLI: 任意クエリ 1 件
  ./artifacts/bitrag/experiment-103/target/release/e103_synth \
      --query "use std collections HashMap fn main" \
      --out artifacts/bitrag/experiment-103/results/synth_cli_demo.rs

  # smoke test
  bash artifacts/bitrag/experiment-103/smoke_test.sh

ファイル
  README.md / README.txt          概要
  experiment-class.md             実験クラス定義
  conditions.md                   実行条件・パラメータ
  仮説.md / novelHypothesis.md    事前仮説 / 新仮説
  novelKnowledge.md               新知見
  wasteHypothesis.md              棄却仮説
  result.md / result.txt          結果サマリ
  analysis.txt                    分析ログ
  stdout.md / stderr.md           実測 stdout / stderr
  code.txt                        コード要点
  src/main.rs                     実装本体 (依存ゼロ)
  smoke_test.sh                   バリデータ
  results/                        合成出力一式 (チェックイン済)
