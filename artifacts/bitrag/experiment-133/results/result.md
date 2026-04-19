=== E133-OUT-START ===
# E133: 修復文字列生成 + 文法通過率 (Phase 2)

コーパス: rust-lang/cargo .rs (E132 と同一)
修復方法: B0 で top-1 検索 → 候補内で left+right context 一致 → 中間抽出
評価: syn::parse_file (rustc parser) 通過率

コーパス: 943 files, 平均 10248 bytes/file

指紋計算: 183 ms
top-1 検索: 3 ms
top-1 正解率 (検索): 0.933 (880/943)

## 修復実行 (K=context 長を 3 種試行)

| K | 修復試行成功 | byte-exact | 長さ一致 | rustc parse↑ |
|--:|---:|---:|---:|---:|

> baseline parse:
> - original  syn::parse_file 通過: 0.981 (925/943) ← cargo file 単体 parse 率
> - corrupted syn::parse_file 通過: 0.516 (487/943) ← deletion で破壊された残り
> - 「破壊された file」= original parse OK かつ corrupted parse NG: 438 files
> baseline 計測時間: 2114 ms

## Part A: 修復精度 (K=context 文脈長別)

| K | 修復提案 | byte-exact | 長一致 | repair で parse 復活 / 438 broken |
|--:|---:|---:|---:|---:|
| 12 | 0.952 (898) | 0.918 | 0.926 | 0.916 (401) [262 ms] |
| 20 | 0.951 (897) | 0.942 | 0.944 | 0.916 (401) [245 ms] |
| 32 | 0.949 (895) | 0.944 | 0.945 | 0.911 (399) [249 ms] |

## Part B: K=20 詳細 (top-1 正解 vs 失敗 別)

| グループ | 数 | 修復試行 | byte-exact | 長一致 | 修復後 parse OK |
|----------|---:|---:|---:|---:|---:|
| top-1 正解 file | 880 | 1.000 | 0.990 | 0.992 | 0.980 |
| top-1 失敗 file | 63 | 0.270 | 0.270 | 0.270 | 0.270 |

## Part C: Oracle 修復 (deletion を元の文字列で埋め戻し)

- Oracle 修復後 parse 率: 0.981 (925/943) ← 上限値
  (= original parse 率と等しいべき)

=== E133-OUT-END ===
