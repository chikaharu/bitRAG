=== E132-OUT-START ===
# E132: 大規模修復タスク (1000 GitHub Rust file)

コーパス: cargo (rust-lang/cargo) ソースコード
corruption: 各 file ランダム 1 位置に 1 deletion (長さ 5..15, 平均 10)

候補 file 数: 943
ロード完了: 943 files (282 ms)
総 byte: 9664047 (9.7 MB), 平均: 10248 bytes/file

corruption 完了 (14 ms)
平均 deletion 長: 10.03 char (理論 10)

## 指紋計算 (各方式 × 1000 originals + 1000 corrupted)

平均 token/file (original): 1211
平均 token/file (corrupted): 1201

## Part A: 修復タスク (corrupted → 1000 originals から top-K 検索)

| 方式 | top-1 | top-5 | top-10 | top-20 | 指紋計算 (ms) | 検索 (ms) |
|------|------:|------:|-------:|-------:|------:|------:|
| B0 token scale 1 単独 | 0.696 | 0.785 | 0.804 | 0.836 | 96 | 15 |
| ◆DFP-2ch (E128 v2 王者) | 0.698 | 0.784 | 0.804 | 0.836 | 620 | 19 |
| ✦✦GP-C (E128 v5 top-5 王者) | 0.698 | 0.786 | 0.805 | 0.832 | 626 | 17 |

## Part B: baseline (random 1000 から正解を引く確率の理論値)

- 完全ランダム top-1 = 1/943 = 0.0011
- 完全ランダム top-5 = 5/943 = 0.0053
- 完全ランダム top-10 = 10/943 = 0.0106

## Part C: corruption 統計

| 削除長 | 数 |
|--------|---:|
| 5 | 74 |
| 6 | 101 |
| 7 | 87 |
| 8 | 85 |
| 9 | 91 |
| 10 | 70 |
| >10 | 435 |

=== E132-OUT-END ===
