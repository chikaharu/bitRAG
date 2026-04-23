# E180 実験条件

## 実験対象
- F2 単独 逆引き recall (`evaluate_recall_f2` in `src/main.rs`)
- コーパス指標 (`entropy1_mb`, `entropy4_mb`, `pop_bm`)

## 入力
| パラメータ | 値 |
|---|---|
| NDOC | {8, 12, 13, 14, 15, 16, 17, 18, 19, 20, 24} |
| コーパス | law (E135 6 法), rust (E36 5 リポ), mixture (law+rust) |
| n_queries | 200 / (corpus, NDOC) |
| query seed | 0xc0de (固定) |
| query 構成 | leaf_g から bit を 1/2 確率で残す (random_subset, keep_prob_inv=2) |
| V | 65536 bit |
| N_GRAM | 4 |

## 環境
- Rust edition: 2021
- 使用クレート: なし (std のみ)
- 実行: `bash sweep.sh` (scheduler 経由可: `qrun bash sweep.sh`)

## 測定対象
- recall@1 / @5 / @10 (true top-k と recovered top-k の Jaccard %, 200 クエリ平均)
- GT@10 (ground-truth doc g が recovered top-10 に含まれる割合 %)
- 1 文書平均 popcount
- 文字 1-gram エントロピー (整数 q16 log2 → milli-bit)
- 文字 4-gram エントロピー (同上)

## 成功条件
- 3 コーパス × NDOC 3 点以上で recall@10 と指標を取得 → 達成 (law 6, rust 5, mixture 6)
- 単指標 R² を比較し最有力指標を提示 → 達成 (NDOC, R²=0.867)
- cargo build pass / fail 明示 → 達成 (11/11 pass)

## 公理
- A0 (f32/f64 不使用) を行列演算と整数 log2 で遵守。
  R² と ASCII scatter は集計フェーズの awk (double) で計算する。
