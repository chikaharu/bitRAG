# E155b-GitHubRust: 非対蹠 Dyadic Ensemble — Rust コーパス

## 概要

Rust 5 リポジトリ (bore / git-absorb / htmlq / starship / xh) コーパスに対して、
E154 の dyadic K=8 から対蹠点 (sw/2) を除いた **非対蹠 dyadic アンサンブル** の性能を評価する。
sw/2 を sw/3 と 2sw/5 に置換した追加構成も同時に評価し、合計 5 構成を比較する。

関連実験: E154-GitHubRust (環状 dyadic K=8) → E155b (対蹠除外 / 置換),
E153-GitHubRust (非環状 dyadic)

## 実験設定

| パラメータ | 値 |
|-----------|-----|
| コーパス | Rust 5 リポジトリ (bore / git-absorb / htmlq / starship / xh) |
| 総文字数 | 164,133 chars |
| n-gram N | 4 |
| ビットマップ幅 | 65,536 bits (1024 × u64) |
| セグメント数 K | 8 (環状, 基本構成) |
| ルーティング | greedy (OR-tree) |
| 比較構成 | E154 (sw/2 含む K=8) / E155 (sw/2 除外 K=7) / E155b-a (sw/3 置換) / E155b-b (2sw/5 置換) / E155b-c (sw/3 + 2sw/5 両方) |
| クエリ数 | 16 |

## 実験未実行

> 本ディレクトリには `run.sh` が存在するが、`results/` ディレクトリが未生成のため
> 実際の数値結果は記録されていない。

実行コマンド:

```bash
cd artifacts/bitrag/experiment-155b-github-rust
cargo build --release
mkdir -p results
./run.sh
```

または:

```bash
./target/release/experiment-155b-github-rust > results/result.txt 2>&1
```

## 比較構成の詳細

| 構成 | オフセット集合 | K |
|------|--------------|---|
| E154 | {0, sw/2^7, sw/2^6, sw/2^5, sw/2^4, sw/2^3, sw/2^2, **sw/2**} | 8 |
| E155 (対蹠除外) | {0, sw/2^7, sw/2^6, sw/2^5, sw/2^4, sw/2^3, sw/2^2} | 7 |
| E155b-a (sw/3 置換) | {0, sw/2^7, sw/2^6, sw/2^5, sw/2^4, sw/2^3, sw/2^2, **sw/3**} | 8 |
| E155b-b (2sw/5 置換) | {0, sw/2^7, sw/2^6, sw/2^5, sw/2^4, sw/2^3, sw/2^2, **2sw/5**} | 8 |
| E155b-c (両方追加) | {0, sw/2^7, sw/2^6, sw/2^5, sw/2^4, sw/2^3, sw/2^2, **sw/3**, **2sw/5**} | 9 |

## 参考

Rust コーパスでは E153-GitHubRust で全オフセット 100% 達成済み。
E154 の環状化が Rust コーパスに与える影響と、対蹠除外の効果を確認する実験。


  ---

  ## 2026-04-24 結果再確認 (既存 result.txt + run.sh 統一)

  - 平均 OR=96.9%, AND=96.9% (per-offset)、後続スケールでは OR=AND=100.0%
  - 5 段比較で E155'-A / E155'-B はいずれも E155 除外と同等の hit 率
  