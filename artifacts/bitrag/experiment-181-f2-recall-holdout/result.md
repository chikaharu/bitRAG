# E181 結果 — F2 単独 recall 予測式の汎化検証

## 目的
E180 で得た二項式
```
recall@10 [%] ≈ 103.7  −  3.153 · NDOC  +  2.689e-04 · seg_w   (R²=0.9508, n=17)
```
が、**学習に使っていない (corpus, NDOC) でも当たるか** を、
(a) 内部交差検証 (LOO + LOCO) と
(b) 外部ホールドアウト (E180 sweep に存在しない NDOC を新規測定して試験データ化)
の 2 段で検証する。

判定基準: **ホールドアウト R² ≥ 0.9 かつ どの 1 点も |残差| ≤ 10pt**。

---

## (1) 外部ホールドアウト測定 (新規 7 点)

`sweep_external.sh` で E180 の Cargo プロジェクトを再利用し、
学習で一度も使われていない NDOC を新規測定:

- 試験 NDOC = **{10, 11, 21, 22}** × {law, rust, mixture}  (12 候補)
- うち rust は 4 NDOC 全部で F2 単独逆引きが特異 (低 seg_w 帯の構造的脆弱性) → 自動除外
- 非特異 = **7 点**: law/mixture × {10,11,21,22} (mixture NDOC=22 も特異だったため -1)

`results/summary_external.tsv`:

```
corpus   NDOC  chars   seg_w  pop_avg  r1  r5  r10  gt10
law      10    685074  68507  18192    10  45  100  100
mixture  10    849203  84920  19913    16  58  100  100
law      11    685074  62279  17061    11  43   86   96
mixture  11    849203  77200  18631    11  47   90   91
law      21    685074  32622  10780     6  22   45   49
mixture  21    849203  40438  11767     4  25   56   46
law      22    685074  31139  10442     3  17   41   41
```
(mixture NDOC=22 は F2 特異 → SINGULAR180、rust NDOC∈{10,11,21,22} も全 SINGULAR180)

### 7 点での外部ホールドアウト評価 (E180 17 点で fit, 上記 7 点で試験)

| model     | ext R² | ext RMSE | max\|resid\| | 判定 (R² ≥ 0.9 & max ≤ 10) |
|-----------|--------|----------|--------------|----------------------------|
| **M2** (NDOC + seg_w, E180 推奨)       | **0.9560** | 5.02 |  9.40 | ✓ PASS |
| **M_ndoc2** (NDOC + NDOC² + seg_w)     | **0.9589** | 4.85 |  8.92 | ✓ PASS |
| M_segwN (NDOC + seg_w/NDOC)            | 0.9477 | 5.47 |  9.34 | ✓ PASS |
| M_pop (NDOC + pop_avg)                 | 0.9411 | 5.81 |  9.55 | ✓ PASS |
| M_popN (NDOC + pop_avg/NDOC)           | 0.9408 | 5.82 |  9.24 | ✓ PASS |
| M_quad (NDOC² + seg_w)                 | 0.9375 | 5.98 | 11.99 | ✗ max>10 (law NDOC=10) |
| M_log (NDOC + log seg_w)               | 0.9334 | 6.17 | 10.48 | ✗ max>10 (law NDOC=10) |
| M_logpop (NDOC + log pop_avg)          | 0.9252 | 6.54 | 10.49 | ✗ max>10 (law NDOC=10) |

(8 モデルすべてが intercept + 線形項の最小二乗 fit。M_ndoc2 のみ 3 項、他は 2 項。
完全な特徴定義は `holdout.awk` の `feat()` 関数および `external.awk` の
`feat_train` / `feat_test` を参照。)

>>> **結論 1: E180 推奨式 M2 は外部ホールドアウト R² = 0.956 で目安 0.9 を余裕で超過。
全 7 点で残差 ≤ 9.40pt (≤ 10pt 基準を満たす)。**

代表予測 (M2):

| corpus  | NDOC | y (実測) | ŷ (予測) | resid |
|---------|------|----------|----------|-------|
| law     | 10   | 100      | 90.60    | +9.40 |
| mixture | 10   | 100      | 95.01    | +4.99 |
| law     | 11   |  86      | 85.77    | +0.23 |
| mixture | 11   |  90      | 89.78    | +0.22 |
| law     | 21   |  45      | 46.27    | -1.27 |
| mixture | 21   |  56      | 48.37    | +7.63 |
| law     | 22   |  41      | 42.71    | -1.71 |

最大残差は law NDOC=10 の +9.40 pt — recall 100% の天井点で正の overshoot
(予測 90.6 → 実測 100)、すなわち予測が低めに出ている方向の安全側ズレ。

**E180 で式を提示するときは「測定済みコーパスかつ NDOC ∈ [8, 24] 内」 を
明示的な適用範囲とし、その範囲内なら未測定 NDOC でも実用精度で予測できる。**

---

## (2) 内部交差検証 (LOO-NDOC-group + LOCO)

学習に使った 17 点だけで、**NDOC のユニーク値 (11 値) ごとに、その NDOC を持つ全 corpus
の点を一括除外**して 11 回 fit しなおし、抜いた NDOC 値の点 (1〜3 corpus 分) を予測
(これが本来の「未学習 NDOC への汎化」テスト。同 NDOC の他 corpus 行が学習に残ると
リークになるため、グループ単位で抜くことが必須)。
さらにコーパス単位で抜く LOCO を 3 回行った。
詳細は `results/holdout.txt`、機械可読は `results/holdout_metrics.tsv`。

### サマリ表

| model     | full R² | LOO-grp R² | LOO RMSE | LOCO R² | LOCO RMSE |
|-----------|---------|------------|----------|---------|-----------|
| **M2**    | 0.9508  | **0.9302** | 4.53 |  0.3660 | 13.65 |
| M_log     | 0.9417  | 0.9191 | 4.87 | -3.2708 | 35.42 |
| M_ndoc2   | 0.9514  | 0.8935 | 5.59 | -0.1184 | 18.12 |
| M_quad    | 0.9329  | 0.8662 | 6.27 |  0.3216 | 14.12 |
| M_pop     | 0.9383  | 0.9179 | 4.91 | -0.8347 | 23.21 |
| M_segwN   | 0.9230  | 0.8389 | 6.88 | **0.6044** | **10.78** |
| M_logpop  | 0.9333  | 0.9088 | 5.18 | -16.834 | 72.37 |
| M_popN    | 0.9202  | 0.8706 | 6.16 | 0.5915 | 10.95 |

(LOO-grp = leave-one-NDOC-group-out。素朴な 1-row LOO ではなく真の NDOC 汎化テスト。)

- **LOO-grp (同コーパス内未学習 NDOC、リークなし)**: M2, M_log, M_pop, M_logpop が
  R² ≥ 0.90。M2 max|resid| = 8.80pt (rust NDOC=12)、M_segwN は law NDOC=8 で 19.83pt
  外す。外部ホールドアウト (上記) と整合し、「学習集合の seg_w スケール内では未学習
  NDOC でも当たる」を再確認。
- **LOCO (新規コーパス相当)**: 8 モデル全てで R² < 0.7。最良の M_segwN でも 0.604。
  rust を抜いたとき M2 の RMSE = 21.6pt が示すように、コーパスの seg_w スケール
  (rust: 6,838〜13,677 vs law/mixture: 35,383〜85,634) が学習データに含まれて
  いないと、絶対量ベースの式は外挿で大きくズレる。
  **scale-aware (seg_w/NDOC) は rust 抜きでの RMSE を 21.6 → 6.0 と劇的に改善する**
  が、law NDOC=8 の 100% 天井点をオーバーシュートして全体 R² では 0.6 止まり。

>>> **結論 2: 同コーパス内なら未測定 NDOC で R² ≥ 0.92 を保証 (内部 LOO + 外部 7 点で
ダブルで実証)。一方で「学習集合に居ない seg_w スケール帯のコーパス」 (例: rust 規模の
小コーパス) には絶対量ベースの式は転移しない。新規コーパスを足したい場合は、最低 1 点
測定して再 fit するか、scale-aware (M_segwN / M_popN) に切り替えることを推奨。**

---

## (3) 外部ホールドアウトの限界 (rust が試験から抜けた件)

NDOC ∈ {10, 11, 21, 22} の rust 計測は **4 点全て F2 特異** で SINGULAR180 (CSV180 出力なし)。
これは E180 sweep でも観察された rust の構造的特性 (低 seg_w 帯では F2 単独逆引きが
解けない pair が多発) と一致。よって外部ホールドアウト 7 点は law/mixture に偏っており、
rust への汎化は外部試験では検証できなかった。

→ rust への汎化判断は **(2) の LOCO 結果に依拠** する: rust を抜いて学習すると
M2 では rust 復元 RMSE=21.6pt と大きくズレるため、「学習集合に rust 規模の
コーパスを含めない」場合は M2 をそのまま rust に適用してはいけない。

---

## 含意 (downstream)

- **E180 推奨式 M2 の適用範囲**:
  - **measured corpora (law/rust/mixture) かつ NDOC ∈ [8, 24]** → 未測定 NDOC でも
    R² ≈ 0.95, max|resid| ≤ 9.4pt で外挿できる (本実験で実証)。
  - **未学習コーパス** には適用前に最低 1 点測定 + 再 fit が必須。
- **NDOC² 項を加えた M_ndoc2** は外部 R² 0.9589 で M2 を僅かに上回るが (n=17 fit) 過学習
  リスクと係数増のトレードオフ。E180 二項式 (M2) を主、M_ndoc2 を補欠候補とするのが妥当。
- 元タスクの「ホールドアウト R² が 0.9 を切る場合は seg_w 以外の項を追加」要件: **M2 は
  外部 R²=0.956 で 0.9 を切らなかったため代替式は必須ではない**。ただし新規コーパスへの
  転用を視野に入れるなら scale-aware 式 (M_segwN / M_popN) を併記 (LOCO で唯一改善)。

## Out of scope (次タスク候補)

- 第 4 コーパス (wikipedia 等) を追加して LOCO の実証延長 → follow-up #48 で登録済。
- F2 と ℤ 合成 recall への同様検証 (本実験は E180 同様 F2 単独)。

## ファイル

- `holdout.awk`             — 17 点を内部 CV (LOO + LOCO) で 8 モデル評価
- `external.awk`            — 17 点 train + 7 点外部 test で 8 モデル評価
- `sweep_external.sh`       — 外部 NDOC ∈ {10,11,21,22} × 3 corpora 新規測定 (cargo build × 4)
- `sweep.sh`                — 内部 CV + 外部評価をまとめて回す統合ラッパ
- `results/summary.tsv`     — 学習 17 点 (E180 から再利用)
- `results/summary_external.tsv` — 外部試験 7 点 (新規測定; rust 4 点は SINGULAR で除外)
- `results/holdout.txt`     — 内部 CV (LOO + LOCO) の詳細レポート
- `results/holdout_metrics.tsv` — 同 機械可読 TSV
- `results/external.txt`    — 外部 7 点での予測 / 残差 / 判定詳細
- `results/external_metrics.tsv` — 同 機械可読 TSV
- `results/sweep_external.txt` — 外部測定 sweep の生ログ (cargo build / SINGULAR180 含む)
- `results/sweep.txt`       — sweep.sh の統合ログ
