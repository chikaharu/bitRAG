# E163c — Boolean SVD via ASSO

E163 群 (4 種 SVD で atomic bit-pattern 独立基底を探る) の **c**.
OR-AND 半環上で leaf bitmap 行列を二値分解する ASSO ヒューリスティック実装。

## 設定
- `N=4` (4-gram), `WORDS=1024`, `V=65536` (16-bit FNV-1a hash 空間), `NSEG=8`
- 入力 `A ∈ {0,1}^{V × NSEG}`: bit position v × leaf segment j
- 出力 `A ≈ U ⊙ V`, `U: V×k`, `V: k×NSEG`,  `(U⊙V)[v,j] = ⋁_l (U[v,l] ∧ V[l,j])`
- 浮動小数: **0 個** (run.sh の grep ガードで強制)

## アルゴリズム
1. **Association matrix** `C[i,j] = 1 iff popcount(leaf_i ∧ leaf_j) / popcount(leaf_i) ≥ τ`
   を `τ ∈ {0.5, 0.7, 0.9}` の整数比較 (`inter*1000 ≥ pop*τ_milli`) で構築・観察用に出力
2. **候補 V_row 集合**: NSEG=8 と小さいので `1..=255` の全非零 8-bit pattern を網羅
3. **貪欲被覆**: 各イテレーションで全 255 候補 b を試行し、各 v で
   `pos = popcount(残差陽性[v] ∧ b)`, `neg = popcount(残差陰性[v] ∧ b)`,
   `pos > neg` なら `U_col[v]=1`、利得 `Σ(pos − neg)` 最大の (b, U_col) を採択
4. `current[j] |= U_col` (j ∈ support(b)) で更新を k 回 or 利得 ≤ 0 で停止

## 評価指標 (両方 basis points 整数)
- `task coverage = 1 − |A XOR UV| / |A|`  (false-pos も罰する厳密版)
- `recall = 1 − false_neg / |A|`  (1 セルの被覆のみ)

## 結果サマリ (3 コーパス × k ∈ {4, 8, 16})

| コーパス | |A| | k=4 cov / rec | k=8 cov / rec | k=16 cov / rec |
|---|---:|---:|---:|---:|
| 法律 6法 | 170,585 | 52.65% / 70.85% | 77.01% / 95.21% | **81.80%** / 100.00% |
| GitHub Rust | 41,784 | 49.87% / 57.76% | 84.51% / 92.39% | **92.11%** / 100.00% |
| 混合 (法律+Rust) | 183,935 | 52.02% / 72.05% | 75.27% / 95.29% | **79.97%** / 100.00% |

- 全コーパスで k=16 までに recall=100% 到達 (実選択 rank=9, 残 7 候補は利得 ≤ 0 で打ち切り)
- task coverage と recall の差 = false positive の効果。Rust コーパスは density 7.96% で
  false-pos 余地が大きいが、ASSO は実際 92.11% まで詰める
- monotonicity (k 単調増加で cov, rec 共に非減少) 全ケース ✓

## Topic 解釈例 (k=16, 上位 2 つ)
- **法律 topic[0]** `V_row=0xbf` (leaves 0..5,7) — 全法に広がる骨格 4-gram
  (`いで保証`, `の七第六`, `く。）中`, `拒むこと`, `の代表す`, `び公訴事`)
- **法律 topic[1]** `V_row=0x40` (leaf 6 専有) — 単一法に特異な 4-gram
  (`八年（あ`, `該事件の`, `始まる五`)
- **Rust topic[0]** `V_row=0xff` (全 leaf) — Rust 共通骨格 (`e.to`, `␣Opt`, `buf.`, `c::w`)
- **Rust topic[1]** `V_row=0x10` (leaf 4 専有) — リポジトリ固有 (`ACCE`, `:{io`, `?tem`)

## 観察
- 法律と Rust の τ=0.5 association matrix が大きく違う (法律 18 ペア vs Rust 8 ペア)
  → Rust は leaf 間 4-gram 共有が極端に少なく直交、法律は重複 ≥ 50% で連結している
- 混合コーパスは τ=0.5 で 23 ペア (両者の和より多い) — leaf 配置が境界で混ざり
  associativity が増えている
- topic[0] が常に「全 leaf 共通骨格」を取るのは ASSO 貪欲の自然な性質
  (高 pop の bit を最大利益で吸収)

## 関連
- E163a (PowerIter): Task #91
- E163b (F2-SVD):    Task #92
- E163c (Boolean):   Task #93 — 本実験
- E163d (Tropical):  Task #94 — pending
