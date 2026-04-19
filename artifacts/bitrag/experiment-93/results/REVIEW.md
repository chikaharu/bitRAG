# E93 自己レビュー (REVIEW.md)

## 1. 正当性 (Correctness)
- 同値テスト (Step 3): IDF² 14132/14132 トークン bit 一致, XCORR 64/64 シフト bit 一致, OR-prototype 一致 (assert_eq! 通過)
- 整数演算のみ (`u32 / u64 / popcount / rotate_left / ilog2`); 浮動小数誤差由来の不一致は構造的に発生しえない
- IdfBuilder::merge は純加法 (df の整数加算) → 結合則・交換則を満たし任意分割に対し冪等
- XcorrAccumulator::add_fp は popcount の加算のみ → 順序非依存
- rustc 全件実測 (Step 5): 400/400 件への rustc 起動を完走、manifest 一致 400/400
- pass-class 実測: ok=187/200 (93.5%)
- fail-class 実測: fail=196/200 (98.0%)
- E78 fix-oracle 完全再走 (Step 6): 5 ファイル × 3 戦略 のエラー軌跡が batch IDF² と incremental IDF² で完全一致

## 2. 性能 (Performance)
- N=50: batch=15779μs, incremental=18407μs (per-file 平均 368 μs)
- N=100: batch=30876μs, incremental=30824μs (per-file 平均 308 μs)
- N=200: batch=62386μs, incremental=62442μs (per-file 平均 312 μs)
- N=400: batch=121809μs, incremental=128068μs (per-file 平均 320 μs)
- incremental の per-file コストは N に対し定数オーダー (O(|tokens| + 64))
- batch は 2 パス必須 (token_sets を全件メモリに保持) → 大規模コーパスでメモリ線形増
- rustc 全件実測は 4 ワーカー並列で高速化

## 3. 保守性 (Maintainability)
- baseline/{idf2,xcorr}.rs を凍結ファイルとして残し原典との差分を diff.patch で常時可視化
- baseline_replica モジュールが in-binary でバッチ計算を再現 → CI が同値性を都度検証
- 公開 API: IncrementalTokenizer / IdfBuilder / XcorrAccumulator の 3 構造体のみ。ハイパラ無し
- `merge()` 提供で MapReduce / 並列化拡張も容易 (本実験のスコープ外)

## 4. 制約遵守 (Constraints)
- float 不使用: 主要計算経路に `f32 / f64` ヒット 0 (エラー率表示の println 整形のみ)
- LLM 不使用: 外部 API 呼び出しなし。rustc 起動のみ (compile-pass 検証用)
- ハイパラ不使用: 構造定数 NGRAM=3 / RUSTC_WORKERS=4 のみ (学習可能パラメータではない)
- silent fallback 禁止: manifest / dataset / gold ファイル欠損は loud panic
