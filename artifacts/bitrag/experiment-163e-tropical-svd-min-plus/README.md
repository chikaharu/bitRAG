# E163e — Tropical SVD ((min, +) 半環, OR/XOR 双対)

E163d ((max, +) on AND) の **双対**。
(min, +) 半環上で OR/XOR popcount スコア行列を整数因数化し、E161 の「OR/XOR は density 誘引」という観察を代数構造で裏付ける。

## 設定
- `N=4` (4-gram), `WORDS=1024`, `NSEG=8`, `QPS=2` (各 leaf 中央付近 2 個 → V=16 queries)
- 入力 `A_OR  ∈ ℤ^{V × NSEG}`, `A_OR [q, j] = popcount(Q_q OR  S_j)`
- 入力 `A_XOR ∈ ℤ^{V × NSEG}`, `A_XOR[q, j] = popcount(Q_q XOR S_j)`
- 出力 `A ≈ U ⊕ V`, `U: V×k`, `V: k×NSEG`, `(U⊕V)[i,j] = min_l (U[i,l] + V[l,j])`
- 浮動小数: **0 個** (run.sh の grep ガードで強制)

## アルゴリズム (Cuninghame-Green 風 greedy rank-1 deflation, 双対)
各 rank `l` で:
1. **pivot 列選択**: 残差合計 `Σ_i (current[i,j] − A[i,j])` が最大の `j*`
2. **u_l[i] = A[i, j*]**  (pivot 列を完全カバー: u + 0 = A)
3. **v_l[j] = max_i (A[i,j] − u_l[i])**  (Schur 補, super-approximation 保証)
4. **current[i,j] = min(current[i,j], u_l[i] + v_l[j])**
5. 残差合計 ≤ 0 で打ち切り

不変条件: `U[i,l] + V[l,j] ≥ A[i,j] ∀ i,j` (super-approximation, false-negative 一切なし)
初期化: `current = max(A)` (A の上界, bias rank `u≡0, v≡ceiling` で陽に表現)

## 評価指標
- **max-err** = `max_{i,j} |A[i,j] − current[i,j]|`
- **sum-err** = `Σ_{i,j} (current[i,j] − A[i,j])`  (super-approx なので非負)
- **argmin 一致** = `Σ_i [argmin_j A[i,j] == argmin_j current[i,j]] / V`  (OR/XOR は最小値で leaf を選ぶ)
- **Kendall τ ‰** = `(concordant − discordant) × 1000 / nontied_pairs`

## 結果サマリ (3 コーパス × 演算子 ∈ {OR, XOR} × k ∈ {4, 8})

| コーパス | 演算子 | k | max-err | sum-err | argmin 一致 | Kendall τ ‰ |
|---|---|---:|---:|---:|---:|---:|
| 法律 6法     | OR  | 4 | 22  | 427 | 16/16 (100%) | +986‰ |
| 法律 6法     | OR  | 8 | **0**   | **0**   | **16/16 (100%)** | **+1000‰** |
| 法律 6法     | XOR | 4 | 44  | 854 | 16/16 (100%) | +986‰ |
| 法律 6法     | XOR | 8 | **0**   | **0**   | **16/16 (100%)** | **+1000‰** |
| GitHub Rust  | OR  | 4 | 26  | 471 | 16/16 (100%) | +1000‰ |
| GitHub Rust  | OR  | 8 | **0**   | **0**   | **16/16 (100%)** | **+1000‰** |
| GitHub Rust  | XOR | 4 | 54  | 932 | 16/16 (100%) | +995‰ |
| GitHub Rust  | XOR | 8 | **0**   | **0**   | **16/16 (100%)** | **+1000‰** |
| 混合 (法律+Rust) | OR  | 4 | 26  | 430 | 16/16 (100%) | +1000‰ |
| 混合 (法律+Rust) | OR  | 8 | **0**   | **0**   | **16/16 (100%)** | **+1000‰** |
| 混合 (法律+Rust) | XOR | 4 | 52  | 846 | 16/16 (100%) | +1000‰ |
| 混合 (法律+Rust) | XOR | 8 | **0**   | **0**   | **16/16 (100%)** | **+1000‰** |

- monotonicity (k 単調増加で max-err, sum-err 共に非増加): **全 12 ケース ✓**
- **k=8 (= NSEG) で 6/6 行列が完全再構成** (max-err = sum-err = 0)
- **k=4 でも全 12 ケースで argmin 100% 一致**

## E163d ((max,+) on AND) との比較

| 設定 | argmin/argmax 一致率 (k=8) | Kendall τ ‰ (k=8) | k=8 で完全再構成 ? |
|---|---:|---:|:---:|
| **E163d AND (max,+) — 法律**     | 6/16 (37%)  | +615‰  | ✗ (max-err=19) |
| **E163d AND (max,+) — Rust**     | 14/16 (87%) | +798‰  | ✗ (max-err=14) |
| **E163d AND (max,+) — 混合**     | 8/16 (50%)  | +580‰  | ✗ (max-err=27) |
| **E163e OR  (min,+) — 全コーパス**  | **16/16 (100%)** | **+1000‰** | **✓** |
| **E163e XOR (min,+) — 全コーパス**  | **16/16 (100%)** | **+1000‰** | **✓** |

→ OR/XOR の (min,+) tropical rank は ≤ NSEG=8 (= 完全因数化可能)
→ AND の (max,+) tropical rank は > NSEG (= 完全因数化に到達しない)

## 観察

### 1. OR/XOR は (min,+) で「自明な構造」を持つ
3 コーパス × 2 演算子 すべてで k=8 で **完全再構成 (max-err = 0)** 達成。
理由は popcount の包除原理:
- `popcount(Q OR S)  = popcount(Q) + popcount(S) − popcount(Q AND S)`
- `popcount(Q XOR S) = popcount(Q) + popcount(S) − 2·popcount(Q AND S)`

`pop(S_j)` は j のみに依存する **列項** (= rank-1 寄与), `pop(Q_i)` は i のみに依存する **行項**, 残りの `pop(Q_i AND S_j)` が "interaction" 項。
クエリは AND popcount が小さい (≤ 37, leaf popcount は数千〜数万) ため、OR/XOR スコア行列は **leaf 密度 = pop(S_j) が支配的** で、列方向の自明な rank-1 構造で大半が説明される。

### 2. k=4 で argmin 100% 一致が出る
完全再構成前の k=4 段階でも argmin は全コーパスで一致。
これは「argmin = pop(S_j) + (pop(Q_i) - 2·pop(Q∩S_j)) が最小の j」が **leaf popcount のみで決まる**ためで、
クエリ依存の interaction 項は順位を変えるほど大きくない。

→ E161 の「OR/XOR は **density 誘引** (= 一番疎な leaf に常に寄せる)」という観察が、(min,+) 半環で **rank-1 の bias + leaf-popcount ベクトル** だけで argmin が確定することと等価であると代数的に裏付けられた。

### 3. AND との非対称性
- AND は (max,+) で完全因数化に **rank > NSEG** が必要 (E163d): スコア行列が真に query × leaf の interaction を運んでいる
- OR/XOR は (min,+) で **rank ≤ NSEG** で完全因数化: 行 + 列の加法構造に縮約される

これは E161 で AND が "signal 演算子" (実質情報を運ぶ), OR/XOR が "density 演算子" (leaf 統計に縮約) と分類されたことの代数的説明:
**(max,+) tropical rank が高い演算子 = 情報を運ぶ; (min,+) tropical rank が低い演算子 = 統計に縮約**

### 4. E161 の演算子等価グループへの代数解釈
| 演算子 | E161 観察 | E163 代数解釈 |
|---|---|---|
| AND       | signal (top-1 で leaf 弁別) | (max,+) で高 tropical rank, 低 rank 近似困難 |
| OR / XOR  | density 誘引 (疎な leaf へ収束) | (min,+) で tropical rank ≤ NSEG, 行 + 列で完全説明 |

### 5. 因数 (rank) の解釈
各 V[l,:] は 1 列 (= 1 leaf) で 0 を取り、他列は **leaf popcount 差**を運ぶ:
- bias rank: `v ≡ ceiling = max(A)` (= 一番密な leaf の OR popcount)
- rank 1 (法律 OR): `V[1] = [6913, 4276, 3882, 3855, 5819, 3873, 0, 732]` ← pivot leaf 6 (一番疎な L6=17666)
- 後続 rank: 残った leaf を順次 pivot, U_col は **leaf popcount + 微小 query 補正** に収束

→ U[:,l] の range が leaf popcount の幅 ([17666, 17692] など) と一致 → 「query は leaf 密度の周りで±ε の補正しかしない」

## 関連
- E163a (PowerIter): Task #91 — 整数 power iteration
- E163b (F2-SVD):    Task #92 — GF(2) Smith Normal Form
- E163c (Boolean):   Task #93 — OR-AND 半環 ASSO
- E163d (Tropical (max,+)):  Task #94 — AND popcount 因数化
- **E163e (Tropical (min,+)): Task #101 — 本実験 (OR/XOR popcount 双対)**
- E161 (全演算子比較): AND/OR/XOR ルーティングの基礎データ
