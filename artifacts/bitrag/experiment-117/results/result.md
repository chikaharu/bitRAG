=== E117-LEAF-OUT-START ===
# E117: Leaf 単位の 1024 bit fingerprint (Brace/Paren/Bracket/Stmt × 4 帯)

コーパス: 200 files from artifacts/bitrag/dataset-rustc-ui/pass

## Leaf 件数・平均長 (per kind)

| Kind | count | avg_len | max_len | avg_depth |
|------|-------|---------|---------|-----------|
| Brace | 344 | 28 | 463 | 0.99 |
| Paren | 1075 | 9 | 49 | 1.60 |
| Bracket | 112 | 8 | 62 | 1.24 |
| Stmt | 247 | 26 | 497 | 1.02 |

## Round-trip top-1 検索 (file-out, leaf-out 自分自身除く)

計測: 各 leaf について、同じファイル由来の leaf を除外した top-1 を検索

- サンプル数: 1778
- **kind 一致率**: 1692/1778 = **0.952**
- **直接親 kind 一致率**: 1599/1778 = **0.899**
- **完全 path 一致率**: 1512/1778 = **0.850**
- **平均 depth 差**: 0.171

### kind 別 top-1 一致率

| Kind | sampled | kind-hits | rate |
|------|---------|-----------|------|
| Brace | 344 | 319 | 0.927 |
| Paren | 1075 | 1063 | 0.989 |
| Bracket | 112 | 103 | 0.920 |
| Stmt | 247 | 207 | 0.838 |

## 帯ごとの ablation (各帯1つだけで top-1 検索)

| 帯 | 用途 | kind-hits | rate |
|----|------|-----------|------|
| 0 | content (bits 0..256) | 1406 | 0.791 |
| 1 | child (256..512) | 1075 | 0.605 |
| 2 | path (512..768) | 1614 | 0.908 |
| 3 | ops/struct (768..1024) | 1729 | 0.972 |

## Part 2: kind 固定検索 (同 kind に絞った top-1)

評価軸: 完全 path 一致率 / 平均 depth 差 (kind は固定なので 1.0 自明)

| 帯 (kind 固定) | path-hits | path-rate | avg depth diff |
|----------------|-----------|-----------|----------------|
| all 4 帯 | 1513 | 0.851 | 0.181 |
| 0:content | 797 | 0.448 | 0.790 |
| 1:child | 371 | 0.209 | 0.906 |
| 2:path | 1732 | 0.974 | 0.042 |
| 3:ops/struct | 1211 | 0.681 | 0.156 |

## Part 3: NGRAM スイープ × leaf (kind 固定、全 4 帯使用)

band 0 (content bloom) の NGRAM を変えて再計算、他帯はそのまま

| NGRAM | path-hits | path-rate | avg depth diff |
|-------|-----------|-----------|----------------|
| 2 | 1407 | 0.791 | 0.256 |
| 4 | 1513 | 0.851 | 0.181 |
| 8 | 1625 | 0.914 | 0.112 |
| 16 | 1659 | 0.933 | 0.080 |

=== E117-LEAF-OUT-END ===
