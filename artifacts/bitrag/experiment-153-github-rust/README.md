# E153-GitHubRust: Dyadic Ensemble — Rust コーパス

## 概要

Rust 5 リポジトリ (bore / git-absorb / htmlq / starship / xh) を連結したコーパス
(164,133 chars) に対して、2 の冪スケール境界シフト (dyadic offsets) を用いた
OR-tree / AND-tree アンサンブルのセグメント命中率を検証する。

関連実験: E153-GitHubMixture (混合コーパス), E153-法律 (法律コーパス),
E152-GitHubRust (線形オフセット比較)

## 実験設定

| パラメータ | 値 |
|-----------|-----|
| コーパス | Rust 5 リポジトリ (bore / git-absorb / htmlq / starship / xh) |
| 総文字数 | 164,133 chars |
| セグメント数 K | 8 |
| seg_w | 20,516 chars |
| n-gram N | 4 |
| ビットマップ幅 | 65,536 bits (1024 × u64) |
| オフセット種類 | dyadic: [0, sw/2^7, sw/2^6, sw/2^5, sw/2^4, sw/2^3, sw/2^2, sw/2^1] |
| ルーティング | greedy (OR-tree) / best-leaf (AND-tree) |
| クエリ数 | 16 (各セグメント代表点 × 2) |

## 結果

### per-offset 一致率 (OR / AND)

| offset k | スケール | OR一致率 | AND一致率 |
|----------|----------|----------|-----------|
| k=0 | 0 | 16/16 (100.0%) | 16/16 (100.0%) |
| k=1 | sw/2^7 | 16/16 (100.0%) | 16/16 (100.0%) |
| k=2 | sw/2^6 | 16/16 (100.0%) | 16/16 (100.0%) |
| k=3 | sw/2^5 | 16/16 (100.0%) | 16/16 (100.0%) |
| k=4 | sw/2^4 | 16/16 (100.0%) | 16/16 (100.0%) |
| k=5 | sw/2^3 | 16/16 (100.0%) | 16/16 (100.0%) |
| k=6 | sw/2^2 | 16/16 (100.0%) | 16/16 (100.0%) |
| k=7 | sw/2^1 | 16/16 (100.0%) | 16/16 (100.0%) |
| **平均** | | **100.0%** | **100.0%** |

### 多数決 (≧5/8) 一致率

| 指標 | 正解数 | 正解率 |
|------|--------|--------|
| OR-tree (多数決) | 16/16 | **100.0%** |
| AND-tree (多数決) | 16/16 | **100.0%** |

## 考察

Rust 単体コーパスでは全オフセット・全クエリで完全一致 (100.0%) を達成。
法律コーパス (E153-法律) では k=7 付近で OR が 87.5% に低下するが、
Rust コーパスでは k=7 の対蹠点でも劣化なし。

## ビルドと実行

```bash
cd artifacts/bitrag/experiment-153-github-rust
cargo build --release
mkdir -p results
./target/release/experiment-153-github-rust > results/result.txt 2>&1
```

結果は `results/result.txt` に出力される。
