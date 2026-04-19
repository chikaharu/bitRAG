# E70-XCORR 結果: xcorr_idf 誘導 nibble 置換ウォーク K=10/20/50 比較

- **シード**: 0x00700000cafebabe
- **MAX_K**: 4  **DECAY**: 0.5  **試行数**: 100/ウォーク
- **xcorr_idf delta スコア**: `xcorr_weight[i] = idf^2(i) * sum_k decay^|k| * gold_bits[i-k]`
- **Gold コーパス**: experiment-36/github_corpus/ 全 .rs ファイルの DocBits union

## K × ファイル サマリ

| K | ファイル | H_start | H_final | xcorr受理/K | random受理/(T-K) | gc_H | gc_u4 |
|---|---------|---------|---------|------------|-----------------|------|-------|
| 10 | type-ascription | 1 | 1 | 0/10 | 0/90 | +0.0000 | +0.0000 |
| 10 | type-check-defaults | 7 | 1 | 1/10 | 1/90 | +0.8571 | +0.0304 |
| 10 | type-unsatisfiable | 1 | 1 | 0/10 | 0/90 | +0.0000 | +0.0000 |
| 10 | typeid-consistency | 2 | 1 | 0/10 | 1/90 | +0.5000 | -0.0002 |
| 10 | verbose | 1 | 1 | 0/10 | 0/90 | +0.0000 | +0.0000 |
| 10 | **平均** | — | — | — | — | **+0.2714** | **+0.0060** |
| 20 | type-ascription | 1 | 1 | 0/20 | 0/80 | +0.0000 | +0.0000 |
| 20 | type-check-defaults | 7 | 1 | 2/20 | 0/80 | +0.8571 | +0.0054 |
| 20 | type-unsatisfiable | 1 | 1 | 0/20 | 0/80 | +0.0000 | +0.0000 |
| 20 | typeid-consistency | 2 | 1 | 0/20 | 1/80 | +0.5000 | -0.0007 |
| 20 | verbose | 1 | 1 | 0/20 | 0/80 | +0.0000 | +0.0000 |
| 20 | **平均** | — | — | — | — | **+0.2714** | **+0.0010** |
| 50 | type-ascription | 1 | 1 | 0/50 | 0/50 | +0.0000 | +0.0000 |
| 50 | type-check-defaults | 7 | 1 | 2/50 | 0/50 | +0.8571 | +0.0054 |
| 50 | type-unsatisfiable | 1 | 1 | 0/50 | 0/50 | +0.0000 | +0.0000 |
| 50 | typeid-consistency | 2 | 1 | 0/50 | 1/50 | +0.5000 | -0.0002 |
| 50 | verbose | 1 | 1 | 0/50 | 0/50 | +0.0000 | +0.0000 |
| 50 | **平均** | — | — | — | — | **+0.2714** | **+0.0011** |

## K 比較テーブル: xcorr 誘導受理率 vs random 受理率

| K | xcorr受理 | xcorr受理率 | xcorr平均受理trial | random受理 | random受理率 | random平均受理trial | 総受理率 | 平均gc_H |
|---|----------|------------|------------------|----------|------------|------------------|--------|--------|
| 10 | 1/50 | 2.00% | 7.0 | 2/450 | 0.44% | 14.0 | 0.60% | +0.2714 |
| 20 | 2/100 | 2.00% | 12.5 | 1/400 | 0.25% | 21.0 | 0.60% | +0.2714 |
| 50 | 2/250 | 0.80% | 12.5 | 1/250 | 0.40% | 57.0 | 0.60% | +0.2714 |
| E68-rand | 0/500 | 0.00% | — | 3/500 | 0.60% | — | 0.60% |

## ファイル別詳細

### type-ascription

#### K=10  H: 1->1  xcorr受理=0/10  random受理=0/90

*受理なし*

#### K=20  H: 1->1  xcorr受理=0/20  random受理=0/80

*受理なし*

#### K=50  H: 1->1  xcorr受理=0/50  random受理=0/50

*受理なし*

### type-check-defaults

#### K=10  H: 7->1  xcorr受理=1/10  random受理=1/90

- **trial=7 (xcorr)** H 7->6  xcorr-rank=6 score=+178.8753  
  diff: `L1: "use std::iter::FromIterator;" -> "use Std::iter::FromIterator;"  [byte[4]: 's'->'S']`
  err_before: `/tmp/e70_xcorr.rs:6:23: error[E0277]: a value of type `i32` cannot be built from an iterator over elements of type `i32``
  err_after:  `/tmp/e70_xcorr.rs:1:5: error[E0433]: failed to resolve: use of undeclared type `Std`: use of undeclared type `Std` | /tm`
- **trial=11 (random)** H 6->1  
  diff: `L7: "struct WellFormedNoBounds<Z:?Sized = Foo<i32, i32>>(Z);" -> "struct WellFormedNoBounds<Z:?Sized = F�o<i32, i32>>(Z);"  [byte[193]: 'o'->'ÿ']`
  err_before: `/tmp/e70_xcorr.rs:1:5: error[E0433]: failed to resolve: use of undeclared type `Std`: use of undeclared type `Std` | /tm`
  err_after:  ``

#### K=20  H: 7->1  xcorr受理=2/20  random受理=0/80

- **trial=7 (xcorr)** H 7->6  xcorr-rank=6 score=+178.8753  
  diff: `L1: "use std::iter::FromIterator;" -> "use Std::iter::FromIterator;"  [byte[4]: 's'->'S']`
  err_before: `/tmp/e70_xcorr.rs:6:23: error[E0277]: a value of type `i32` cannot be built from an iterator over elements of type `i32``
  err_after:  `/tmp/e70_xcorr.rs:1:5: error[E0433]: failed to resolve: use of undeclared type `Std`: use of undeclared type `Std` | /tm`
- **trial=18 (xcorr)** H 6->1  xcorr-rank=17 score=+146.3180  
  diff: `L9: "struct Bounds<T:Copy=String>(T);" -> "strunt Bounds<T:Copy=String>(T);"  [byte[216]: 'c'->'n']`
  err_before: `/tmp/e70_xcorr.rs:1:5: error[E0433]: failed to resolve: use of undeclared type `Std`: use of undeclared type `Std` | /tm`
  err_after:  ``

#### K=50  H: 7->1  xcorr受理=2/50  random受理=0/50

- **trial=7 (xcorr)** H 7->6  xcorr-rank=6 score=+178.8753  
  diff: `L1: "use std::iter::FromIterator;" -> "use Std::iter::FromIterator;"  [byte[4]: 's'->'S']`
  err_before: `/tmp/e70_xcorr.rs:6:23: error[E0277]: a value of type `i32` cannot be built from an iterator over elements of type `i32``
  err_after:  `/tmp/e70_xcorr.rs:1:5: error[E0433]: failed to resolve: use of undeclared type `Std`: use of undeclared type `Std` | /tm`
- **trial=18 (xcorr)** H 6->1  xcorr-rank=17 score=+146.3180  
  diff: `L9: "struct Bounds<T:Copy=String>(T);" -> "strunt Bounds<T:Copy=String>(T);"  [byte[216]: 'c'->'n']`
  err_before: `/tmp/e70_xcorr.rs:1:5: error[E0433]: failed to resolve: use of undeclared type `Std`: use of undeclared type `Std` | /tm`
  err_after:  ``

### type-unsatisfiable

#### K=10  H: 1->1  xcorr受理=0/10  random受理=0/90

*受理なし*

#### K=20  H: 1->1  xcorr受理=0/20  random受理=0/80

*受理なし*

#### K=50  H: 1->1  xcorr受理=0/50  random受理=0/50

*受理なし*

### typeid-consistency

#### K=10  H: 2->1  xcorr受理=0/10  random受理=1/90

- **trial=17 (random)** H 2->1  
  diff: `L44: "    assert_eq!(other2::foo::<isize>(), other1::foo::<isize>());" -> "    assert_eq!(other2::foo�:<isize>(), other1::foo::<isize>());"  [byte[1707]: ':'->'ú']`
  err_before: `/tmp/e70_xcorr.rs:7:1: error[E0463]: can't find crate for `typeid_consistency_aux1`: can't find crate | /tmp/e70_xcorr.r`
  err_after:  ``

#### K=20  H: 2->1  xcorr受理=0/20  random受理=1/80

- **trial=21 (random)** H 2->1  
  diff: `L71: "    // Check projections" -> "    // Check projection�"  [byte[2539]: 's'->'Ó']`
  err_before: `/tmp/e70_xcorr.rs:7:1: error[E0463]: can't find crate for `typeid_consistency_aux1`: can't find crate | /tmp/e70_xcorr.r`
  err_after:  ``

#### K=50  H: 2->1  xcorr受理=0/50  random受理=1/50

- **trial=57 (random)** H 2->1  
  diff: `L17: "    assert_eq!(TypeId::of::<other1::A>(), other1::id_A());" -> "    assert_eq!(TypeId�:of::<other1::A>(), other1::id_A());"  [byte[319]: ':'->'ú']`
  err_before: `/tmp/e70_xcorr.rs:7:1: error[E0463]: can't find crate for `typeid_consistency_aux1`: can't find crate | /tmp/e70_xcorr.r`
  err_after:  ``

### verbose

#### K=10  H: 1->1  xcorr受理=0/10  random受理=0/90

*受理なし*

#### K=20  H: 1->1  xcorr受理=0/20  random受理=0/80

*受理なし*

#### K=50  H: 1->1  xcorr受理=0/50  random受理=0/50

*受理なし*

## E68 比較

| 手法 | 誘導/ランダム | 平均 gc_H | 平均 gc_u4 |
|------|------------|----------|----------|
| E68 (ランダム100) | 0+100 | +0.2714 | +0.0049 |
| E70 K=10 | 10+90 | +0.2714 | +0.0060 |
| E70 K=20 | 20+80 | +0.2714 | +0.0010 |
| E70 K=50 | 50+50 | +0.2714 | +0.0011 |

## 考察

### xcorr_idf delta スコアの計算

xcorr_weight[i] = idf^2(i) * Σ_{k=-MAX_K}^{MAX_K} decay^|k| * gold_bits[i-k]

を語彙全体で事前計算し、各変異の gram delta (window +-3 bytes) から
delta_score = Σ_{g in added} xcorr_weight[idx(g)] - Σ_{g in removed} xcorr_weight[idx(g)]
を O(|delta|) で計算する。これは xcorr_idf の全 shift 項を含む exact delta である。

### K=10/20/50 比較

xcorr 誘導受理率が random 受理率を上回れば xcorr_idf スコアが有効。
K が大きいほど誘導候補を多く試行するが、その分ランダム探索が減る。
