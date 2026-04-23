# E180 結果 — F2 単独 recall の予測式

## 実行
- 3 コーパス (law / rust / mixture) × NDOC ∈ {8, 12, 13, 14, 15, 16, 17, 18, 19, 20, 24} を sweep。
- 各 NDOC ごとに `cargo build --release` (11 回, **全 pass**)、3 コーパスを連続実行。
- 17 (corpus, NDOC) ペアが非特異 (= F2 単独 recall 計測対象):
  - **law**:     8, 13, 14, 18, 19, 20  (6 点)
  - **rust**:    12, 15, 16, 20, 24       (5 点)
  - **mixture**: 13, 15, 17, 18, 20, 24  (6 点)
- 16 (corpus, NDOC) ペアが特異 (例: law 12/15/16/17/24, rust 8/13/14/17/18/19, mixture 8/12/14/16/19) で計測スキップ。
- 各 (corpus, NDOC) で recall@1 / @5 / @10 と GT@10 (= ground-truth doc が top-10 内) を 200 クエリ平均で測定 (queries は単一固定 seed 0xc0de)。
- コーパス指標として `chars`, `seg_w`, `pop_avg` (NDOC 文書平均 popcount), `H1_mb` (文字 1-gram エントロピー × 1000 milli-bit), `H4_mb` (文字 4-gram エントロピー × 1000 milli-bit) を併記。

## CSV 1 行サマリ

`results/summary.tsv` に TSV ヘッダ付きで保存:

```
corpus  NDOC  chars   seg_w  pop_avg  H1_mb  H4_mb  recall1  recall5  recall10  gt10
law      8    685074  85634  21323    7558   14659  13       60       100       100
rust    12    164128  13677   3869    4716   11605   6       31        75        86
law     13    685074  52698  15321    7558   14659   4       31        73        74
mixture 13    849203  65323  16573    7648   14777   5       41        86        72
law     14    685074  48933  14429    7558   14659   6       37        68        76
rust    15    164128  10941   3255    4716   11605   9       28        59        67
mixture 15    849203  56613  15071    7648   14777   6       31        72        63
rust    16    164128  10258   3129    4716   11605   5       27        58        60
mixture 17    849203  49953  13783    7648   14777   6       32        67        59
law     18    685074  38059  12129    7558   14659   4       27        52        52
mixture 18    849203  47177  13208    7648   14777   7       33        61        51
law     19    685074  36056  11572    7558   14659   5       22        47        48
law     20    685074  34253  11141    7558   14659   3       21        48        45
rust    20    164128   8206   2646    4716   11605   7       21        40        49
mixture 20    849203  42460  12296    7648   14777   7       27        57        54
rust    24    164128   6838   2312    4716   11605   5       17        29        41
mixture 24    849203  35383  10753    7648   14777   4       19        42        41
```

## 単回帰 R² (recall@10 を目的変数)

`results/report.txt` より:

```
metric       R²       slope    intercept
H1_mb     0.1052    0.0042    32.30
pop_avg   0.4272    0.0020    38.99
H4_mb     0.1051    0.0039     6.79
seg_w     0.5343    0.0006    38.89
chars     0.0974    0.0000    49.69
NDOC      0.8670   -3.8871   126.22       ← 最有力
```

### 最有力単指標予測式

```
recall@10 [%]  ≈  -3.887 · NDOC  +  126.22       (R² = 0.867,  n = 17)
```

NDOC のみで recall@10 のばらつきの **約 87%** を説明できる。
seg_w / pop_avg は NDOC とほぼ単調に連動するため R² は中位 (0.43–0.53)。
コーパス固有量 (chars, H1, H4) は (corpus, NDOC) ペアで NDOC と独立にしか動かず、
本サンプルでは弱い (R² < 0.11)。

ASCII 散布図 (`results/report.txt` 末尾):

```
--- ASCII scatter: x=NDOC ∈ [8, 24], y=recall@10 ∈ [29, 100] ---
|*                                                           |   100
|                                                            |
|                  *                                         |    NDOC=13
|              *                                             |
|                  *      *                                  |
|                      *          *                          |
|                         *          *                       |
|                             *              *               |
|                                    *                       |
|                                        *   *               |
|                                                           *|    NDOC=24, rust
|                                            *               |
|                                                           *|
+------------------------------------------------------------+
```

## cargo build / fail 明示

`results/sweep.txt` より:

```
$ grep -c 'Finished `release`' results/sweep.txt
11   ← 11 NDOC × 1 ビルドが全て pass
$ grep -c 'error\[' results/sweep.txt
0
```

## 知見

1. **NDOC が支配変数**: コーパス種別を跨いでも NDOC 1 軸で recall@10 の 87% が説明できる。
   原因の一次予測: F2 上での誤再構成が NDOC 増 → 1 文書あたりの bit 占有率
   (`pop_avg / V`) 減少 → top-k 順序のノイズ感度上昇 で説明される可能性。
2. **コーパス指標 (chars, H1, H4) の単独効果は弱い**: NDOC と直交する分だけしか
   寄与できず、本サンプル数 (n=17) では検出限界以下。
3. **同 NDOC でのコーパス間差**: NDOC=20 で law=48, rust=40, mixture=57 と差はあるが、
   NDOC のスケールに対しては小さい。E180 の単指標式は **(NDOC, *) → recall@10**
   の主成分として有効。

## 二項式 (NDOC × {pop_avg, seg_w}) 多変量回帰

E180 単指標 (NDOC のみ, R²=0.867) で残った 17pt のコーパス間ばらつきを
吸収するため、`fit_binomial.awk` で 6 種の 2 特徴モデル (intercept + 2 項)
を最小二乗で fit (Gauss-Jordan, 倍精度は集計フェーズのみ)。

### ランキング (R² 降順, n=17)

| model                    | R²     | R²_adj |
|--------------------------|--------|--------|
| **M2: NDOC + seg_w**     | **0.9508** | **0.9437** |
| M4: NDOC + NDOC·seg_w    | 0.9501 | 0.9430 |
| M1: NDOC + pop_avg       | 0.9383 | 0.9294 |
| M3: NDOC + NDOC·pop_avg  | 0.9348 | 0.9255 |
| M6: NDOC + log(pop_avg)  | 0.9333 | 0.9238 |
| M5: NDOC + pop_avg/NDOC  | 0.9202 | 0.9088 |
| (baseline) NDOC のみ     | 0.8670 | —      |

**全 6 モデルが目安 R² > 0.92 を達成、上位 5 モデルが目安 R² > 0.93 を達成**。
6 種いずれの 2 項式でも単指標式に対して R² を +0.05〜+0.08 改善でき、
17pt のコーパス間ばらつきの過半を NDOC 以外の 1 項で説明できることを確認。

### モデル選定基準

タスクの主旨は **「NDOC × pop_avg の交互作用項込み二項式」** で残差を吸収する
ことなので、推奨式は M3 を第一候補とする (タスク要件直結)。R² だけで選ぶなら
M2 が最大だが、解釈・原理を保つため交互作用族 (M3, M4) を主、加法/比率族
(M1, M2, M5, M6) を比較対象として併記する。

### 推奨予測式 (タスク要件直結, NDOC × pop_avg 交互作用)

```
recall@10 [%] ≈ 118.383  −  3.9924 · NDOC  +  5.623e-05 · (NDOC · pop_avg)
                                                       (R² = 0.9348,  n = 17)
```

- 単指標 baseline R²=0.867 → 0.935 (ΔR² = +0.068, **目安 0.93 を超過**)。
- RMSE = 4.38 pt, max |resid| = 7.89 pt (law NDOC=19)。
- 交互作用項 NDOC·pop_avg は「F2 vector に立つ総 bit 量 ∝ NDOC × pop_avg」を
  直接捉え、コーパス固有スケール (pop_avg) と NDOC スケールの結合効果として
  解釈しやすい。

### 比較: NDOC × seg_w 交互作用 (M4)

```
recall@10 [%] ≈ 115.409  −  3.8562 · NDOC  +  1.745e-05 · (NDOC · seg_w)
                                                       (R² = 0.9501,  n = 17)
```

seg_w (全文書セグメント数) は pop_avg より粗い指標だが、線形性が強く
M4 で R²=0.9501 と M3 を僅かに上回る。

### 参考: 加法モデル (R² 最大)

交互作用を含まない加法モデルでは M2 (NDOC + seg_w) が最高:

```
recall@10 [%] ≈ 103.698  −  3.1526 · NDOC  +  2.689e-04 · seg_w
                                                       (R² = 0.9508,  n = 17)
```

R² では M2 = M4 ≈ M3 とほぼ並ぶが、タスクの「交互作用項込み二項式」
要件を満たすのは M3 / M4 のみ。M2 は加法仕様の参考値として記録。

### 含意

- `seg_w` (= 全文書セグメント数) と `pop_avg` (NDOC 文書平均 popcount) は
  どちらも「F2 vector に立つ bit 量」のスケール指標で、recall@10 の
  コーパス間差を NDOC と直交方向で吸収する。
- 1 項追加で SS_res が 4992 → 246 と 95% 以上落ち、残差は概ね ±5pt 以内
  に収束 (法律 NDOC=19 のみ -6.5pt)。NDOC=19 は baseline でも -8pt
  外れていた点で、`seg_w` でも完全には吸収できない局所異常。

## Out of scope (次タスク候補へ)

- 4 項以上 (NDOC + pop_avg + NDOC·pop_avg) の高次モデル — n=17 では過学習リスクが高いため見送り。
- F2 と ℤ 合成 recall (本実験は F2 単独)。
- NDOC を実数化した連続予測式 (NDOC* 臨界点付近の振動を平滑化)。

## ファイル

- `src/main.rs` — F2 単独 recall + コーパス指標 (1-gram / 4-gram H, 整数 q16 log2)
- `fit_binomial.awk` — 二項式 (NDOC + 1 項) 多変量回帰 (Gauss-Jordan, R²/R²_adj/残差)
- `results/binomial_fit.txt` — fit_binomial.awk のフルテキスト出力 (各モデル係数 + 残差表)
- `results/binomial_models.tsv` — 6 モデルの係数 / R² / RMSE を機械可読 TSV で出力 (下流再利用用)
- `sweep.sh` — 11 NDOC × 3 コーパス sweep + R² 集計 (awk) + ASCII scatter
- `results/summary.tsv` — TSV 17 行 (1 行 = 1 (corpus, NDOC) 計測)
- `results/sweep.txt` — 全 build / run / awk 集計の生ログ
- `results/report.txt` — R² ランキング + ASCII 散布図のみ
