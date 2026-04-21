# OODA Cycle — e167 c01 (sign2 tokenizer round-trip + 分布採取)

## メタ
- cycle_id: e167-c01
- task_ref: experiment-167-sign2-tokenizer (Task #114 §L2 系列)
- 開始時刻: 2026-04-21T01:00:00Z
- 担当: agent + scheduler

## O — Observe
- 入力: bitrag-core::{nibble4_tokenizer, iso, sign2}
- パイプライン: text → tokens → bytes → Sign2Block → bytes → tokens → text'
- 対象コーパス:
  - corpora/*.txt
  - experiment-36/github_corpus/*
  - experiment-38/rust_ui_dataset/*.rs
- 出力: results/result.txt

## O — Orient
- 既知公理との整合: A0 (Logic-Only) — 全変換が論理演算のみ
- T1/L2 の構成的最小実例 (sign2) と L6 (nibble4) を直列化した最初の例
- 符号分布バイアスは A0 とは独立に観察対象 (将来の sim_shift 設計に効く)

## D — Decide (DOE)
- 因子: { コーパス源 }
- 水準: 3 (規定 3 コーパス)
- 評価指標: 一致率 (期待 100%) + 符号分布 [+/0/-/*]
- 候補未来線:
  - F1: 規定 3 コーパスで全数 round-trip + 分布採取 (今周)
  - F2: nibble 統計を直接採取
  - F3: Spare チャネル付帯メタの利用試験
- 採択: F1

## A — Act
- 実行コマンド: `qsub "cd $PWD && bash run.sh"`
- 成果物パス: results/result.txt

## 終了
- 終了時刻: 2026-04-21T01:05:00Z
- scheduler verdict: DONE(0) (JOB 2)
- 結論:
  - round-trip 一致率 58/58 = 100% (corpora 1/1, github_corpus 1/1, rust_ui_dataset 56/56)。
  - 全 sign2 値 = 3,094,528 (= 6,044 ブロック × 512)。
  - 分布 [+ / 0 / - / *] = 32.84% / 25.69% / 25.73% / 15.72%。
  - 非ゼロ中の +1 比率 = 56.0% (理論 50% との偏差 +6pt)。
  - text → tokens → bytes → Sign2Block → bytes → tokens → text の 5 段直列同型が
    実コーパスで完全可逆であることを構成的に確認 (T1 の最初の直列実例)。
- 観察:
  - Spare(11) が 15.7% 出現 — 1024bit ブロックあたり ≒ 80 値 (160bit) が付帯チャネルとして自由。
  - 符号は +1 にやや偏る (UTF-8 バイトのビット出現偏りに由来; 後続実験で詳査要)。
- 次 cycle_id: e168-c01 (F2 ニブル統計直接採取 or F3 Spare チャネル付帯メタ試験)
