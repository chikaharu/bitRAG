# 実験No.32-1 実験条件

## パラメータ

| パラメータ | 値 |
|-----------|-----|
| SEEDS | 1 (baseline) vs 4 (multi-hash) |
| BITS | 4096 |
| BUCKET_BITS | BITS / SEEDS = 1024 (SEEDS=4 時) |
| n-gram 範囲 | 2-gram, 3-gram, 4-gram |
| ハッシュ関数 | FNV風 mix + MurmurHash3 finalizer |

## シード値 (SEEDS=4)

```
0x517cc1b727220a95
0x6c62272e07bb0142
0xdeadbeefcafe1234
0xa5a5a5a5f0f0f0f0
```

## 入力コーパス

- ファイル: `artifacts/bitrag/experiment-20/corpus.txt`
- 行数: 210行（芥川龍之介コーパス）
- 文字コード: UTF-8

## 実行コマンド

```bash
cd artifacts/bitrag/experiment-32-1
cargo run --release
```

## 成功条件

1. 衝突率が SEEDS=4 で SEEDS=1 より **50% 以上低下**する
2. Jaccard ベースの Spearman 相関が **+0.01 以上向上**する
3. `result.png` が出力される（衝突率比較グラフ）

## 出力ファイル

- `result.png`: 2パネルPNG（左: 衝突率比較棒グラフ SEEDS=1 vs SEEDS=4 / 右: Spearman散布図）
- stdout: 衝突率・Spearman 相関・Precision@10 の数値

## 衝突率の定義

あるビット位置 b に対し、異なる n-gram g1, g2 が同じビット位置にマップされる場合を衝突とみなす。  
衝突率 = (衝突しているビット位置数) / (立っているビット位置の総数)  
具体的には: コーパス全 n-gram を収集し、各ビット位置に何種類の n-gram がマップされるかを測定し、  
2種類以上マップされているビット位置の割合を衝突率とする。
