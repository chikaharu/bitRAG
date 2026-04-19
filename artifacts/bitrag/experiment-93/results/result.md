# E93: インクリメンタルトークナイザ + IDF²/XCORR 結果

## 概要
E78/E80/E82 のバッチ IDF²・XCORR 計算を 1 ファイルずつ取り込めるストリーミング型に書き換え、バッチ版とビット完全一致することを assert_eq! で検証。さらに E78 fix-oracle 5 ファイル全件を rustc oracle 込みで完全再走し、batch IDF² と incremental IDF² で得られるエラー軌跡が完全一致することも実証。

## Step 3 同値テスト

| 量 | 検証件数 | 結果 |
|----|---------|------|
| IDF² | 14132 トークン (vocab) | bit 完全一致 |
| XCORR | 64 シフト | bit 完全一致 |
| OR-prototype | 1 値 | bit 完全一致 |

## Step 4 スループット (μs)

| N | batch (μs) | incremental (μs) | inc per-file (μs) |
|---|-----------|------------------|-------------------|
| 50 | 15779 | 18407 | 368 |
| 100 | 30876 | 30824 | 308 |
| 200 | 62386 | 62442 | 312 |
| 400 | 121809 | 128068 | 320 |

vocab 規模: 14132 unique 3-gram tokens

## Step 5 rustc 通過率 (全 400 件 並列実測)

- 全件 rustc 起動: 400/400 (4 ワーカー並列)
- manifest 一致: 400/400
- pass-class 実測: ok=187/200 (93.5%)
- fail-class 実測: fail=196/200 (98.0%)

## Step 6 E78 fix-oracle 完全再走 (5 ファイル)

各ファイルで line-LCS diff → チャンク化 → rustc oracle (3 戦略) を batch IDF² と incremental IDF² の両方で実行。
戦略: A=IDF²降順, B=挿入行数降順, C=diff出現順

| file | n_chunks | err_init | A 末尾 | B 末尾 | C 末尾 | inc≡bat |
|------|----------|----------|--------|--------|--------|--------|
| type-ascription | 9 | 1 | 0 | 0 | 0 | ✓ |
| type-check-defaults | 6 | 7 | 0 | 0 | 0 | ✓ |
| type-unsatisfiable | 3 | 1 | 1 | 1 | 1 | ✓ |
| typeid-consistency | 13 | 2 | 2 | 2 | 2 | ✓ |
| verbose | 2 | 1 | 0 | 0 | 0 | ✓ |

### エラー軌跡 (incremental IDF², 各戦略)

**type-ascription** (n_chunks=9, err_init=1, score_source=inc)

| step | A (IDF² desc) | B (size desc) | C (sequence) |
|------|---------------|---------------|--------------|
| 0 | 1 | 1 | 1 |
| 1 | 1 | 1 | 1 |
| 2 | 1 | 1 | 10 |
| 3 | 1 | 1 | 8 |
| 4 | 1 | 1 | 7 |
| 5 | 1 | 1 | 6 |
| 6 | 1 | 1 | 5 |
| 7 | 1 | 1 | 2 |
| 8 | 1 | 1 | 1 |
| 9 | 0 | 0 | 0 |

**type-check-defaults** (n_chunks=6, err_init=7, score_source=inc)

| step | A (IDF² desc) | B (size desc) | C (sequence) |
|------|---------------|---------------|--------------|
| 0 | 7 | 7 | 7 |
| 1 | 6 | 5 | 5 |
| 2 | 4 | 4 | 4 |
| 3 | 3 | 3 | 3 |
| 4 | 2 | 2 | 2 |
| 5 | 1 | 1 | 1 |
| 6 | 0 | 0 | 0 |

**type-unsatisfiable** (n_chunks=3, err_init=1, score_source=inc)

| step | A (IDF² desc) | B (size desc) | C (sequence) |
|------|---------------|---------------|--------------|
| 0 | 1 | 1 | 1 |
| 1 | 2 | 2 | 2 |
| 2 | 1 | 1 | 1 |
| 3 | 1 | 1 | 1 |

**typeid-consistency** (n_chunks=13, err_init=2, score_source=inc)

| step | A (IDF² desc) | B (size desc) | C (sequence) |
|------|---------------|---------------|--------------|
| 0 | 2 | 2 | 2 |
| 1 | 2 | 2 | 2 |
| 2 | 2 | 2 | 2 |
| 3 | 2 | 2 | 4 |
| 4 | 4 | 2 | 4 |
| 5 | 4 | 4 | 4 |
| 6 | 4 | 4 | 4 |
| 7 | 4 | 4 | 4 |
| 8 | 4 | 4 | 4 |
| 9 | 4 | 4 | 3 |
| 10 | 3 | 3 | 2 |
| 11 | 2 | 2 | 2 |
| 12 | 2 | 2 | 2 |
| 13 | 2 | 2 | 2 |

**verbose** (n_chunks=2, err_init=1, score_source=inc)

| step | A (IDF² desc) | B (size desc) | C (sequence) |
|------|---------------|---------------|--------------|
| 0 | 1 | 1 | 1 |
| 1 | 0 | 0 | 1 |
| 2 | 0 | 0 | 0 |

## 出力ファイル
- `diff.patch` — baseline (batch) vs src/main.rs (incremental) の unified diff
- `REVIEW.md` — 4 章自己レビュー (正当性 / 性能 / 保守性 / 制約遵守)
- `compile_pass_rate.tsv` — 全 400 行 rustc 全件実測 (rustc-full)
- `result.md` — 本ファイル

## 設計上の核心
- IDF² の incremental 化は df の HashMap 加算のみ → 完全加法的 (O(|tokens|) per file)
- XCORR の incremental 化は bit_count[64] + total_pop の加法的更新 → finalize() で xcorr[k] = total_pop + N·popcount(rotl(proto,k)) − 2·Σ_{b∈P_k} bit_count[b] を一発計算 (O(64) per file)
- 全演算が整数 → batch と incremental が浮動小数誤差なしで bit 一致 (証明: assert_eq! + E78 fix-oracle トラジェクトリ完全一致)
