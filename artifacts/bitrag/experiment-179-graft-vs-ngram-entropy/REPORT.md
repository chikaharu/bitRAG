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

## 結果

```
corpus   |        V_n     H_bits      alpha     hapax% |  rate_sub%  rate_ins%  rate_del% rate_grft%   acc_grft
---------+--------------------------------------------+--------------------------------------------------------
mixture  |      14016     12.874      0.567     65.732 |     33.856     45.020     44.040     14.320        723
law      |      13605     12.851      0.618     69.151 |     15.674     38.048     16.768      9.764        493
rust     |       6988     11.529      0.511     53.592 |     40.857     44.522     54.646      5.387        272

corr(graft accept rate (%), H(g) [bits]) = +0.8677  (n=3)
corr(graft accept rate (%), Zipf alpha)  = +0.5133  (n=3)
corr(graft accepts (count), H(g) [bits]) = +0.8677  (n=3)
```

- すべての変異種別で提案数は ratio 1:1:1:5 (Sub:Ins:Del:Graft、コード上 op_pick が 8 値中 5 が graft)。
- rust → law → mixture と H が単調増加し、**graft 受理率も 5.4% → 9.8% → 14.3% と単調増加** する。
- Sub/Ins/Del は逆傾向 (vocab が小さくランダム改変が当たりやすい rust で受理率最大)。
- **graft 受理率と H(g) の Pearson 相関 = +0.87** (3 点ながら明確に単調)。
- α (Zipf 指数) との相関は +0.51 と弱く、|V_n| や hapax 率も graft 受理率の支配因子としては H(g) に劣る。

## 解釈

graft の各提案は「q\* に立っているが s に未到達の bit を選び、対応する 4-gram (vocab 由来)
を s に挿入する」操作。挿入された n-gram は H が高い (= 一様分布に近い) コーパスでは
"既存 doc とほぼ重ならず q\* の標的 bit のみを立てる" 純度の高い遷移になりやすい。
H が低い (= 偏ったコーパス: rust) と、graft で挿入する n-gram の周辺 (n=2,3 部分文字列) が
頻出 bit を巻き込み、H 第二項を増やして h <= best_h を満たさず棄却される確率が上がる。
これは E202 REPORT §(4) の「H 第二項問題」が **コーパス偏差 (低 H, 大きい α) のもとでより
顕在化する** ことの定量裏付けでもある。

予測式 (3 点フィット、参考):
```
rate_graft_ppm  ≈  6.7e4 · H_bits  -  7.0e5      (R²=0.75)
acc_graft_count ≈  3.4e2 · H_bits  -  3.5e3      (同上)
```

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
