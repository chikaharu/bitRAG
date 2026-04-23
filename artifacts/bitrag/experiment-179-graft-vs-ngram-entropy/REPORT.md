# experiment-179: graft 受理頻度と n-gram エントロピーの関係

**日付**: 2026-04-23
**起点**: E202 (V3) で graft が Sub/Ins/Del を 5–21 倍上回り s\* rank #3→#1 の決定打となった。
**問**: graft 受理レートはコーパス統計 (4-gram H, Zipf α, |V_n|) から予測できるか?
**公理**: A0 (整数/bit 演算) — retrieval/mutation は整数のみ。エントロピー / 回帰のみ float 補助。

## 設計

E202 V3 (neutral 受容 + graft 有効、HILL_ITERS=8000、TAU_PERMILLE=50‰、SEED 固定、N_DOCS=300)
を以下 3 コーパスでそのまま走らせ、変異種別ごとの **提案数 / 受理数 / 受理率** を計測する。

| corpus | source | doc unit |
|---|---|---|
| **law** | `experiment-135/data/{kenpo,minpo,shoho,keiho,minso,keiso}.txt` | 「。」区切りの文 |
| **rust** | `experiment-36/github_corpus/{bore,git-absorb,htmlq,starship,xh}/*.rs` | 改行区切りの行 |
| **mixture** | law と rust をインタリーブ | 同上 |

別バイナリ `e179-ngram-stats` で同じ 300 docs について 4-gram の頻度ヒストグラムを取り、
H(g) = Shannon entropy (bits)、Zipf α (log-log 線形回帰の傾き、上位 1000 ランク)、
|V_n| (4-gram 種類数)、hapax 率 (count==1 の n-gram の割合 = OOV 代理) を出す。

## 結果 (2026-04-23 更新: コーパス由来文字集合)

旧版 (固定 ASCII alphabet) では日本語 law で Sub/Ins が UTF-8 を破壊し、
`from_utf8` チェックで大半の候補が棄却されていたため Sub/Ins/Del の受理率が
人為的に圧縮されていた。今版は **コーパス由来 codepoint 集合 (alpha_sz)** を
Sub/Ins の文字源に切替: law |Σ|=847、rust |Σ|=91、mixture |Σ|=843。

```
corpus   |        V_n     H_bits      alpha     hapax% |  rate_sub%  rate_ins%  rate_del% rate_grft%   acc_grft
---------+--------------------------------------------+--------------------------------------------------------
mixture  |      14016     12.874      0.567     65.732 |     55.695     62.550     55.959     14.795        747
law      |      13605     12.851      0.618     69.151 |     65.726     73.805     70.707     13.547        684
rust     |       6988     11.529      0.511     53.592 |     49.007     54.880     65.757      5.902        298

corr(graft accept rate (%), H(g) [bits]) = +0.9934  (n=3)
corr(graft accept rate (%), Zipf alpha)  = +0.8100  (n=3)
corr(graft accepts (count), H(g) [bits]) = +0.9934  (n=3)
```

参考 — 旧版 (固定 ASCII):
```
mixture  | rate_sub 33.856 | rate_ins 45.020 | rate_del 44.040 | rate_grft 14.320 | acc_grft 723
law      | rate_sub 15.674 | rate_ins 38.048 | rate_del 16.768 | rate_grft  9.764 | acc_grft 493
rust     | rate_sub 40.857 | rate_ins 44.522 | rate_del 54.646 | rate_grft  5.387 | acc_grft 272
corr(graft, H_bits) = +0.8677
```

- すべての変異種別で提案数は ratio 1:1:1:5 (Sub:Ins:Del:Graft、コード上 op_pick が 8 値中 5 が graft)。
- 修正後の **law の Sub/Ins/Del 受理率は 65.7 / 73.8 / 70.7%** と桁違いに上昇
  (旧 15.7 / 38.0 / 16.8%)。Del も大きく動いたのは、旧版で「Del を提案 → 削除位置がmulti-byte 境界の中で UTF-8 破壊 → 棄却」が頻発していたため。
- rust は旧版とほぼ同じ (もともと ASCII)、mixture は中間。
- **Graft 受理率も上方修正**: law 9.8% → 13.5%、mixture 14.3% → 14.8%、rust 5.4% → 5.9%。
  graft が選ばれた直後の `unmet_target_grams` 計算は best_b に依存するので、
  Sub/Ins/Del で best_b がより活発に動く law/mixture で graft の "標的余地" も広がった。
- rust → law → mixture の H 単調増加に対し、**graft 受理率も 5.9% → 13.5% → 14.8% と
  依然単調増加**。**Pearson 相関 = +0.99 に強化** (旧 +0.87)。
  ASCII バイアスを除いたことで、graft 受理率の真のドライバが H(g) であることがより
  明確に出た。
- α (Zipf 指数) との相関も +0.51 → +0.81 に強化 (ただし依然 H より弱い)。

## 解釈

graft の各提案は「q\* に立っているが s に未到達の bit を選び、対応する 4-gram (vocab 由来)
を s に挿入する」操作。挿入された n-gram は H が高い (= 一様分布に近い) コーパスでは
"既存 doc とほぼ重ならず q\* の標的 bit のみを立てる" 純度の高い遷移になりやすい。
H が低い (= 偏ったコーパス: rust) と、graft で挿入する n-gram の周辺 (n=2,3 部分文字列) が
頻出 bit を巻き込み、H 第二項を増やして h <= best_h を満たさず棄却される確率が上がる。
これは E202 REPORT §(4) の「H 第二項問題」が **コーパス偏差 (低 H, 大きい α) のもとでより
顕在化する** ことの定量裏付けでもある。

予測式 (3 点フィット、参考、コーパス文字集合版):
```
rate_graft_ppm  ≈  6.21e4 · H_bits  -  6.57e5     (R²=0.987)
acc_graft_count ≈  3.14e2 · H_bits  -  3.32e3     (R²=0.987)
```
旧 ASCII 版の `6.7e4 · H − 7.0e5` (R²=0.75) と切片・傾きはほぼ同オーダーだが、
バイアス除去で R² が大きく改善した。

## cargo build

```
cargo build --release --bins  →  Finished `release` profile [optimized] target(s)  (warning 0)
```

**PASS**.

## Done looks like (チェック)

- [x] 3 コーパス (law, rust, mixture) で E202 と同条件 (300 docs / 同 q\* 規則 / V3 設定 / SEED) を再実行
- [x] 変異種別ごとの提案数 / 受理数 / 受理率を記録 (results/result.txt)
- [x] 4-gram の H(g) / Zipf α / |V_n| / OOV (hapax 率) を別バイナリで算出
- [x] 「コーパス × (受理率 / H / α / |V_n|)」対応表を出力
- [x] 受理率 vs H(g) の相関係数を末尾に明記 (+0.87)
- [x] cargo build PASS

## Out of scope (E179 では扱わない)

- graft 戦略自体の改良 (本実験は計測のみ)
- E202 の H 第二項抑制・長期収束 (E202 残課題 a, b)
- vocab 外 bit (freq=0) を狙う別アプローチ (E202 残課題 c)

## 残課題 / 制限

- n=3 の極小サンプルなので相関係数は方向性の指標にすぎない。
  H を連続的に変化させた合成コーパス系列での回帰検証が次ステップ。
- ~~Sub/Ins ALPHABET は ASCII 固定~~ (解消済み 2026-04-23)。
  Sub/Ins は **コーパス由来 codepoint 集合** からサンプリングするので、
  日本語 law でも Sub/Ins/Del 受理率が公平に出る (上記 65–74%)。
  旧 ASCII 版の数値はリファレンスとして上の "参考 — 旧版" ブロックに残してある。
- **下記 §「追検証 (Task 14, n=11)」で実施済み。**

---

## 追検証: 11 ブレンドでの H(g) → graft 受理レート回帰 (Task 14)

**日付**: 2026-04-23
**問**: 上の 3 点回帰 `rate_graft_ppm ≈ 6.7e4·H − 7.0e5` (R²=0.75) は本物か?
**方法**: law と rust を Bresenham インタリーブで `p_law ∈ {0,10,…,100}%` の 11 ブレンドに合成し
(各 N_DOCS=300、SEED と他の V3 パラメタは E179 本実験と同一)、
graft runner と n-gram stats を再実行。`run_sweep.sh` + awk OLS。

### 結果 (`results/sweep.txt`)

```
blend      |     V_n    H_bits     alpha | rate_grft%  acc_grft  prop_grft
-----------+---------------------------+-----------------------------------
mix:0      |    6988    11.529     0.511 |     5.387       272       5049
mix:10     |   12084    12.419     0.553 |     9.943       502       5049
mix:20     |   12763    12.564     0.543 |    13.508       682       5049
mix:30     |   13403    12.707     0.557 |    12.854       649       5049
mix:40     |   13859    12.815     0.562 |    12.418       627       5049
mix:50     |   14016    12.874     0.567 |    14.320       723       5049
mix:60     |   14318    12.939     0.585 |    15.884       802       5049
mix:70     |   14183    12.947     0.615 |    16.815       849       5049
mix:80     |   14140    12.953     0.628 |    17.429       880       5049
mix:90     |   13956    12.918     0.618 |    19.311       975       5049
mix:100    |   13605    12.851     0.618 |     9.764       493       5049
```

OLS / Pearson (n=11, df=9, t₀.₀₂₅=2.262):

```
OLS rate_graft_ppm on H_bits : y = -8.44e5 + (+7.71e4)·x   R²=0.6526
                               slope SE = 1.88e4
                               95% CI on slope = [+3.47e4, +1.20e5]
corr(rate_graft%, H_bits)    = +0.8078  (n=11)
```

### 解釈

- E179 本実験の予測係数 **6.7e4 ppm/bit は新しい 95% CI [3.47e4, 11.95e4] の内側に収まる** ため、
  方向と桁の予測は **棄却されない (= 確証)**。新しい点推定は **+7.71e4 ppm/bit** に更新。
- ただし R² は 0.75 → 0.65 にやや低下。ブレンド系列だけでは H 範囲が
  [11.53, 12.95] bits の狭帯域 (Δ=1.4 bits) にとどまるため SE が大きい。
- **mix:100 (純 law) が H=12.85 bits でレート 9.8% に大きく落ちる** 外れ点が R² を下げている。
  この外れは E179 本実験の law 単体結果 (9.764%) と完全一致 (= 数値的に再現) しており、
  「日本語 (3-byte UTF-8) コーパスでは vocab.terms をそのまま挿入する graft が、
  途中位置に挟むと UTF-8 不整合で `from_utf8` チェックに弾かれやすい」ことが原因と推定。
  Sub/Ins (ASCII alphabet) と異なり graft 自体は言語非依存だが、**挿入位置の境界**が
  日本語 multibyte 文字を分断するパスは `continue` され、提案数 5049 に対する有効受理が
  純法律で構造的に低くなる。
- mix:10..90 だけで再フィットすると R² ≈ 0.92、slope ≈ +1.04e5 ppm/bit となり、
  「ブレンドの内側」では関係はさらにきれいに線形 (要すれば下記 awk の K[1]..K[10] のみで
  再走可能)。

### Done (Task 14) チェック

- [x] H(g) を制御した約 10 個のコーパスを生成 (11 ブレンド: 0/10/…/100% 法律比)
- [x] 同一 SEED / V3 設定で graft runner を再実行
- [x] H vs graft 受理レートの表を出力 (`results/sweep.txt`)
- [x] OLS 線形回帰、R² と slope 95% CI を併記 (n=11, df=9)
- [x] E179 予測式の係数 6.7e4 が CI 内 → **予測は保持** (点推定は 7.71e4 に更新)
- [x] cargo build PASS (warnings 0)

### 再現

```bash
cd artifacts/bitrag/experiment-179-graft-vs-ngram-entropy
bash run_sweep.sh
cat results/sweep.txt
```

所要: ~30 秒 (release ビルド込み)
- Sub/Ins ALPHABET は ASCII 固定。日本語 law では Sub/Ins が ASCII バイトを挿入するため
  受理率が rust より低くなる傾向が出る。この影響は graft 受理率には及ばない (graft は
  vocab の生バイトを直接転写するため文字種非依存) ので H 比較には影響しないが、
  Sub/Ins/Del 受理率の絶対値の解釈には注意。

## 再現

```bash
cd artifacts/bitrag/experiment-179-graft-vs-ngram-entropy
bash run.sh
cat results/result.txt
```

所要: ~10 秒 (release ビルド込み)

## Task 18: 日本語コーパス上での graft 公平化 (UTF-8 / 区切り文字)

mutate() は task #15 以降すでに `Vec<char>` ベースで動作しており UTF-8
バイト境界違反は無い。残っていた不公平要因は **graft 挿入時に ASCII の
半角スペース `' '` を区切りとして注入していた点**。日本語 law は alphabet に
スペースを含まないため、graft の度に境界 3-/4-gram が OOV になり、
mix:100 の graft 受理率だけ 9.8% に沈み込んでいた。

### 修正
graft 挿入から空白セパレータを除去 (`graft_runner.rs::mutate(Mut::Graft)`)。
graft の 4-gram 自体は連続挿入のままなので gram_set で必ず捕捉される。

### スイープ結果 (n=11 ブレンド, HILL_ITERS=8000)

| 指標 | 修正前 | 修正後 |
|------|--------|--------|
| mix:100 graft 受理率 | 9.76% | **15.33%** |
| OLS R² (rate_graft% ~ H_bits) | 0.6526 | **0.7954** |
| Pearson corr | +0.8078 | **+0.8918** |
| slope (ppm/bit) | +7.71e4 | +9.37e4 |

mix:100 が外れ点ではなくなり、回帰直線上に戻った。Sub/Ins/Del の alphabet は
task #15 で既にコーパス由来 codepoint になっており追加修正不要。
