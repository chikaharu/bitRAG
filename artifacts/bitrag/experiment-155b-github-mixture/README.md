# E155b-GitHubMixture: 非対蹠 Dyadic Ensemble — 法律6 + Rust5 混合コーパス

## 概要

法律 6 文書 + Rust 5 リポジトリの混合コーパスに対して、
E154 の dyadic K=8 から対蹠点 (sw/2) を除いた **非対蹠 dyadic アンサンブル** の性能を評価する。
sw/2 を sw/3 と 2sw/5 に置換した追加構成も同時に評価し、合計 5 構成を比較する。

E154 で k=7 (sw/2 対蹠点) の per-offset 一致率が崩壊したことを受け、
対蹠点を除外または置換することで ensembleが改善するかを検証する。

関連実験: E154-GitHubMixture (環状 dyadic K=8) → E155b (対蹠除外 / 置換),
E153-GitHubMixture (非環状 dyadic)

## 実験設定

| パラメータ | 値 |
|-----------|-----|
| コーパス | 法律 6 文書 + Rust 5 リポジトリ |
| n-gram N | 4 |
| ビットマップ幅 | 65,536 bits (1024 × u64) |
| セグメント数 K | 8 (環状) |
| ルーティング | greedy (OR-tree) |
| 比較構成 | E154 (sw/2 含む K=8) / E155 (sw/2 除外 K=7) / E155b-a (sw/3 置換) / E155b-b (2sw/5 置換) / E155b-c (sw/3 + 2sw/5 両方) |
| クエリ数 | 16 |

## 実験未実行

> 本ディレクトリには `run.sh` が存在するが、`results/` ディレクトリが未生成のため
> 実際の数値結果は記録されていない。

実行コマンド:

```bash
cd artifacts/bitrag/experiment-155b-github-mixture
cargo build --release
mkdir -p results
./run.sh
```

または:

```bash
./target/release/experiment-155b-github-mixture > results/result.txt 2>&1
```

## 比較構成の詳細

| 構成 | オフセット集合 | K |
|------|--------------|---|
| E154 | {0, sw/2^7, sw/2^6, sw/2^5, sw/2^4, sw/2^3, sw/2^2, **sw/2**} | 8 |
| E155 (対蹠除外) | {0, sw/2^7, sw/2^6, sw/2^5, sw/2^4, sw/2^3, sw/2^2} | 7 |
| E155b-a (sw/3 置換) | {0, sw/2^7, sw/2^6, sw/2^5, sw/2^4, sw/2^3, sw/2^2, **sw/3**} | 8 |
| E155b-b (2sw/5 置換) | {0, sw/2^7, sw/2^6, sw/2^5, sw/2^4, sw/2^3, sw/2^2, **2sw/5**} | 8 |
| E155b-c (両方追加) | {0, sw/2^7, sw/2^6, sw/2^5, sw/2^4, sw/2^3, sw/2^2, **sw/3**, **2sw/5**} | 9 |
