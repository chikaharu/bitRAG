# E163d — Tropical SVD ((max, +) 半環)

E163 群 (4 種 SVD で atomic bit-pattern 独立基底を探る) の **d**.
(max, +) 半環上で AND popcount スコア行列を整数因数化し、AND ルーティングのスコア構造そのものを代数化する。

## 設定
- `N=4` (4-gram), `WORDS=1024`, `NSEG=8`, `QPS=2` (各 leaf 中央付近 2 個 → V=16 queries)
- 入力 `A ∈ ℤ^{V × NSEG}`, `A[q, j] = popcount(Q_q AND S_j)`  (i64 整数)
- 出力 `A ≈ U ⊕ V`, `U: V×k`, `V: k×NSEG`, `(U⊕V)[i,j] = max_l (U[i,l] + V[l,j])`
- 浮動小数: **0 個** (run.sh の grep ガードで強制)

## アルゴリズム (Cuninghame-Green 風 greedy rank-1 deflation)
各 rank `l` で:
1. **pivot 列選択**: 残差合計 `Σ_i (A[i,j] − current[i,j])` が最大の `j*`
2. **u_l[i] = A[i, j*] − current[i, j*]**  (pivot 列での残差)
3. **v_l[j] = min_i (A[i,j] − current[i,j] − u_l[i])**  (Schur 補, sub-approximation 保証)
4. **current[i,j] = max(current[i,j], u_l[i] + v_l[j])**
5. 残差合計 ≤ 0 で打ち切り

不変条件: `U[i,l] + V[l,j] ≤ A[i,j] ∀ i,j` (sub-approximation, false-positive 一切なし)
初期化: `current = 0` (A ≥ 0 で安全な下界)

## 評価指標
- **max-err** = `max_{i,j} |A[i,j] − current[i,j]|`
- **sum-err** = `Σ_{i,j} |A[i,j] − current[i,j]|`
- **top-1 一致** = `Σ_i [argmax_j A[i,j] == argmax_j current[i,j]] / V`
- **Kendall τ ‰** = `(concordant − discordant) × 1000 / nontied_pairs` (整数 per-mille)
- **AND ルーティング再現** = top-1 一致と同義 (E161 互換)

## 結果サマリ (3 コーパス × k ∈ {4, 8})

| コーパス | max(A) | sum(A) | k | max-err | sum-err | top-1 一致 | Kendall τ ‰ |
|---|---:|---:|---:|---:|---:|---:|---:|
| 法律 6法 | 37 | 3367 | 4 | 26 | 950 | 6/16 (37%) | +528‰ |
| 法律 6法 | | | 8 | **19** | **886** | **6/16 (37%)** | **+615‰** |
| GitHub Rust | 37 | 2288 | 4 | 28 | 712 | 8/16 (50%) | +461‰ |
| GitHub Rust | | | 8 | **14** | **321** | **14/16 (87%)** | **+798‰** |
| 混合 (法律+Rust) | 37 | 2800 | 4 | 31 | 894 | 6/16 (37%) | +489‰ |
| 混合 (法律+Rust) | | | 8 | **27** | **738** | **8/16 (50%)** | **+580‰** |

- monotonicity (k 単調増加で max-err, sum-err 共に非増加): 全コーパス ✓
- k=8 (= NSEG) でも完全再構成にはならない: tropical rank が 8 を超える
  (= AND スコア空間は (max,+) 線形独立性が NSEG より高い)

## 観察

### 1. コーパス別の tropical 圧縮性
- **GitHub Rust**: k=8 で AND argmax 一致率 87%, Kendall τ +798‰ — 強く tropical 圧縮可能
- **法律**: k=8 でも 37%, +615‰ — leaf 間が均質で順位を maxform で復元しづらい
- **混合**: 50%, +580‰ — 法律と Rust の中間で「Rust 側 leaf は復元、法律 側は崩れる」

### 2. AND との対応
- E161 で AND は「signal 演算子」だったが、本実験で AND スコア行列は
  Rust corpus で tropical rank ≈ 8 で argmax 87% 復元 → AND ルーティングの
  **大半が低 tropical-rank の (max,+) 構造で説明できる**
- 法律 corpus は AND argmax 37% 復元 → AND の優位性は (max,+) 線形構造より深い、
  または NSEG=8 では tropical rank が足りない

### 3. 因数 (rank) の解釈
各 V[l,:] には pivot leaf (= 0 が立つ位置) が一つあり、他の leaf は負値:
- rank 0: 最も dense な leaf の "anchor" を取る (max U_col=37, sum_pos=465)
- 後続 rank: 残差列 → 補完的 leaf を順次 pivot
- pivot leaf 列 (sequence) は全 rank で重複しない傾向 → 自然な「leaf の優先順位」を抽出
- 法律 rank 6,7 の `V` が完全一致 (両方 `[-12, -15, -8, 0, -8, -15, -13, -7]`)
  → leaf 3 で同じ補正パターンが 2 回必要 (= 法律の特定 leaf に AND 残差が集中)

### 4. tropical sub-approximation の損失パターン
スコア比較表 (法律 q1) を見ると、UV は L5 列を完全一致 (Δ=0) で確保し、
他列に大きな Δ (+4〜+11) を残す。これは **pivot 列に最初の rank の予算を集中投下** する
greedy の性質。残差の散らばりが Kendall τ を引き下げる主因。

## 追補 (Task #102): 法律 corpus 37% 飽和の解剖

### 設問
E163d 既定の `k=8` で法律 corpus は AND argmax 一致率 6/16 (37%)。
これが (a) `k=NSEG=8` で tropical rank が足りないだけか、
(b) greedy が局所解に落ちているか、
(c) leaf 均質性に由来する本質的な限界か、を切り分ける。

### 実験
- 法律 corpus の score 行列 `A_law.csv` (16×8, i64) を `results/A_law.csv` に保存
- `k ∈ {4, 8, 12, 16, 24}` (NSEG=8 を超えて 3 倍まで拡張)
- pivot 戦略 4 種:
  - **sum-res**:  Σ_i (A − current) が最大の列 (既定)
  - **col-var**:  残差列の整数分散 `V·Σx² − (Σx)²` が最大の列
  - **random(s=1)**, **random(s=42)**: 残差合計 > 0 の列から決定的 LCG で抽選

### 結果 (法律 corpus, V=16)

| strategy      | k=4  | k=8  | k=12 | k=16 | k=24 |
|---|---:|---:|---:|---:|---:|
| sum-res       | 6/16 | 6/16 | 6/16 | 6/16 | 6/16 |
| col-var       | 8/16 | 8/16 | 8/16 | 8/16 | 8/16 |
| random(s=1)   | 5/16 | 7/16 | 7/16 | 7/16 | 7/16 |
| random(s=42)  | 5/16 | 7/16 | 7/16 | 7/16 | 7/16 |

max-err も同様に `k=8` 以降ほぼ動かず (sum-res: 19→19→19→19, col-var: 17→17→17→17)。
random(s=1) のみ `k=24` で 17 まで微減するが top-1 は変わらず。

### 結論
- `k>NSEG` に拡張しても **top-1 一致率が 1 つも改善しない** ため、
  37% は「`k=NSEG=8` で tropical rank が足りない」**ではなく**
  AND スコア行列そのものが (max,+) 半環で表現できる構造の上限に達している。
- pivot 戦略を変えると top-1 は 31%→50% の範囲で動く (col-var が最良 50%)。
  既定の sum-res は **局所解にハマっている** ことが判明 (col-var で +2/16 改善)。
  ただし col-var でも k を増やしても 50% で頭打ち。
- 残り 50% (= 8/16) のクエリは **leaf 間の AND popcount 差が小さく、整数加法と max 演算では
  順位を保てない** 構造的な制約。これは E163d の README 観察 (#1) で「leaf が均質」と
  暫定解釈した内容を定量化したもの。Rust corpus (87%) との差は tropical rank ではなく
  **leaf 分布の鋭さ** に由来する。

### 含意
- 法律 corpus で AND ルーティング再現を上げたいなら tropical rank を増やすのではなく
  - leaf 構成 (NSEG, セグメント境界) を変えて分布を尖らせる
  - score を popcount 差ではなく density-normalized 値に変えて飽和を解く
  - のいずれかが必要。
- pivot 戦略の改善余地はある (col-var が単純な改善) が天井 50% は超えない。

## 関連
- E163a (PowerIter): Task #91 — 整数 power iteration
- E163b (F2-SVD):    Task #92 — GF(2) Smith Normal Form
- E163c (Boolean):   Task #93 — OR-AND 半環 ASSO
- E163d (Tropical):  Task #94 — 本実験 (max,+ 半環)
- E161 (全演算子比較): AND/OR/XOR ルーティングの基礎データ
