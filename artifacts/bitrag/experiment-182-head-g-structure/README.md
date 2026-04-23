# E182 コーパス先頭 doc が ℤ で勝つ理由の構造解析

E178 で観測された「gap>0 の g がほぼ g=0 に集中する」現象の構造的要因を、
4 (corpus, NDOC) ケース全件で測定し切り分ける。

## 実行

```sh
cargo run --release
```

`results/head_g_structure.txt` に全結果を書き出す (stdout にも同内容)。

## 主要結論

1. **wrap 仮説は厳密に反証**: `seg_w = n / NDOC` の整数除算では
   全 g で `end ≤ n` となり、`build_bitmap_wrap` の wrap 分岐は一度も発火しない
   (4/4 ケースで wrap[g] = false)。
2. **真の支配要因は pop(doc[g]) と他 doc に対する独立性**: gap>0 となった全 5 g
   のうち 4 件で `pop(doc[g])` が rank 1、`unique_bits` が rank 1。残り 1 件
   (Mix/32 の g=15) も pop rank 3。
3. **「先頭 g」は結果であって原因ではない**: 法律 / Mixture では先頭セグメント
   がたまたま語彙密度・独立性で 1 位だが、GitHub Rust では先頭ではなく g=8 が
   勝者となる (課題記述の『Rust→g=0』は本実験で訂正)。

詳細な per-g 表 / ASCII 散布図 / 集計は `results/head_g_structure.txt` を参照。
