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

## Out of scope (次タスク候補へ)

- 多変量回帰 (NDOC × pop_avg, NDOC × H4 などの相互作用項)。
- F2 と ℤ 合成 recall (本実験は F2 単独)。
- NDOC を実数化した連続予測式 (NDOC* 臨界点付近の振動を平滑化)。

## ファイル

- `src/main.rs` — F2 単独 recall + コーパス指標 (1-gram / 4-gram H, 整数 q16 log2)
- `sweep.sh` — 11 NDOC × 3 コーパス sweep + R² 集計 (awk) + ASCII scatter
- `results/summary.tsv` — TSV 17 行 (1 行 = 1 (corpus, NDOC) 計測)
- `results/sweep.txt` — 全 build / run / awk 集計の生ログ
- `results/report.txt` — R² ランキング + ASCII 散布図のみ
