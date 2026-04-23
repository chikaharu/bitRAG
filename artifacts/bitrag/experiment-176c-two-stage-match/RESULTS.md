# E176c — タグ bit ヒット → n-gram 検証 二段照合プロトタイプ

## プロトコル
1. クエリ生成: target doc g のセグメントから長さ L の文字窓を取り,
   その n-gram bit + tag bit{g} + ランダム false タグ × `extra_tag` 個を立て,
   n-gram 部にランダムノイズ density (ppm) を注入。
2. Stage 1: タグ bit AND popcount で上位 m 候補を抽出。
3. Stage 2: 候補集合内で n-gram bit AND popcount を最大化する doc を返す。

## 評価指標
- 各クエリは真ドキュメント g を 1 件持つ → 真陽性 = {g}。
  top-1 を返す方式では **precision@1 = recall@1 = accuracy**。
  表中の `succ/N` はこれら 3 つを兼ねた単一の数値。
- 加えて Stage 1 候補集合の包含率 `S1@m = P[g ∈ top-m by tag]` を報告。
  これは「Stage 2 が達成可能な recall の理論上限」であり, 真の二段ボトルネック
  (Stage 1 がそもそも g を取り逃がした) と (Stage 2 が候補内の re-rank に失敗) を
  分離するための診断量。

## NDOC スイープ × 3 corpora × 7 density × 4 extra_tag × 2 win_len
NDOC ∈ {8, 16, 32, 64} を実機 sweep (Vec<u64> tag bitmap で実装)。
完全ログ: `results/run-all.log` (808 行)。

### NDOC スケーリング — GitHubRust, win_short, density=200kppm
(全エントリは /200 trials, S1@m は Stage 1 候補集合 recall = 二段の理論上限)

| NDOC | extra | tag1 | ng1 | 2s(m=2) | 2s(m=4) | 2s(m=8) | 2s(m=N) | S1@2 | S1@4 | S1@8 |
|-----:|------:|-----:|----:|--------:|--------:|--------:|--------:|-----:|-----:|-----:|
|   8  | 0 | 200 |  94 |  179 |  135 |   94 |   94 | 200 | 200 | 200 |
|   8  | 1 | 108 |  71 |  160 |  121 |   72 |   72 | 200 | 200 | 200 |
|   8  | 4 |  45 |  91 |   58 |   83 |   91 |   91 |  74 | 154 | 200 |
|   8  | 8 |  23 |  83 |   23 |   51 |   83 |   83 |  41 |  90 | 200 |
|  16  | 0 | 200 |  46 |  166 |  102 |   93 |   46 | 200 | 200 | 200 |
|  16  | 1 | 100 |  41 |  144 |  107 |   85 |   42 | 200 | 200 | 200 |
|  16  | 4 |  32 |  53 |   44 |   78 |   83 |   53 |  60 | 149 | 200 |
|  16  | 8 |  27 |  48 |   41 |   55 |   74 |   48 |  45 | 105 | 183 |
|  32  | 0 | 200 |  40 |  163 |  101 |   62 |   40 | 200 | 200 | 200 |
|  32  | 1 |  94 |  33 |  145 |  100 |   57 |   33 | 200 | 200 | 200 |
|  32  | 4 |  37 |  31 |   63 |   94 |   88 |   31 |  82 | 155 | 200 |
|  32  | 8 |  25 |  35 |   38 |   50 |   65 |   35 |  47 |  96 | 178 |
|  64  | 0 | 200 |  30 |  134 |  107 |   95 |   30 | 200 | 200 | 200 |
|  64  | 1 |  95 |  29 |  134 |  116 |  102 |   29 | 200 | 200 | 200 |
|  64  | 4 |  49 |  25 |   70 |   78 |   86 |   25 |  91 | 162 | 200 |
|  64  | 8 |  22 |  35 |   31 |   47 |   60 |   35 |  37 |  88 | 179 |

主要パターン (NDOC 不問で再現):
- `extra=0`: tag-only=200/200。density=200k で ng-only 単独は崩落
  (NDOC=32: 40, NDOC=64: 30) するが, 二段 m=2 は ~134–179 を維持
  (NDOC=32: **163**, NDOC=8: **179**)。改善率 約 4.1× (NDOC=32)。
- `extra=1`: tag-only も半減 (~95–108)。二段 m=2 はそれでもなお ng-only を
  +30〜+105 押し上げ (NDOC=64: 29→134)。
- `extra=k`: m を `k+1` 以上に取れば S1@m=200 となり Stage 1 を素通り扱い
  にできる。例 NDOC=32, extra=4 → S1@4=155, S1@8=200, 二段 m=8=88
  (Stage 1 制約は外れ Stage 2 の n-gram 識別力で頭打ち)。

### 主要観測
- **タグ完全 (extra=0)**: tag-only=100% (定義)。density 高でも維持。
  ng-only は density≥100kppm で大きく落ちる (Mixture/short, 200kppm → 18–24/200)。
- **タグ汚染 (extra=1)**: tag-only は NDOC 不問で大きく落ちる (50%程度)。
  二段 m=2 がほぼ常に ng-only と同等 〜 上回る。
  Mixture/short, density=200kppm, NDOC=16: tag=101, ng=18, 2s(m=2)=**147**。
  NDOC=64: tag=86, ng=145, 2s(m=2)=**192**。
- **重度タグ汚染 (extra=4)**: ng-only に追いつくには `m ≥ 1+extra` が必要
  (Stage 1 候補に必ず g が含まれる条件)。S1@m 列で確認できる。
  NDOC=64, Mixture/long, extra=4, density=100kppm: S1@4=151, S1@8=200,
  2s(m=8)=195 ≈ ng-only(193)。
- **NDOC が大きいほど n-gram 軸が密 (Mixture: pop=3060→7345 for NDOC 64→16)**
  なので ng-only は強くなり, タグ補助の相対価値は下がる。
  逆に NDOC 小では n-gram 軸が疎 (pop が大), タグ補助が大きく効く。

## 経験則
- 上流タグ分類器の **期待 false タグ数 k_false** に対し, **m = max(2, 1 + k_false)**。
- これで Stage 1 recall@m ≈ 100% が確保され, 二段全体は ng-only と同等 〜 上回る。
- n-gram 軸が十分密 (long window, 大 NDOC) なら ng-only で十分; 二段の真価は
  「短いクエリ × 高ノイズ × タグ分類が概ね正」の領域。

## 再現
```
cd artifacts/bitrag/experiment-176c-two-stage-match
cargo build --release

# フルスイープ (~30s) + CSV 出力
BITRAG_CORPUS=all BITRAG_CSV=results/run-all.csv \
    ./target/release/experiment-176c-two-stage-match > results/run-all.log

# クイック (CI smoke / ~3s, n_trials=20, 固定 seed)
BITRAG_CORPUS=rust BITRAG_TRIALS=20 BITRAG_SEED=42 \
    ./target/release/experiment-176c-two-stage-match
```
環境変数:
- `BITRAG_CORPUS`   : `law` / `rust` / `mixture` / `all`
- `BITRAG_TRIALS`   : 試行数 (default 200)。20 程度に下げると CI smoke 用
- `BITRAG_SEED`     : RNG シード (default `0xc176_c000`)。決定論的再現用
- `BITRAG_CSV`      : 指定パスに CSV 出力
  (列: corpus, ndoc, win_len, extra_tag, density_ppm, n_trials,
       tag_only, ngram_only, m, two_stage, stage1_recall)
- `BITRAG_LAW_DIR`  : 法律テキストのディレクトリ (kenpo, minpo, ... .txt)
- `BITRAG_RUST_DIR` : GitHub Rust リポジトリ corpus のディレクトリ
