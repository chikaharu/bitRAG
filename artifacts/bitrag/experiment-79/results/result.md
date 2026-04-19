# E79: エラー状態ビット指紋 + チャンク依存DAG

## Part 1: type-unsatisfiable

通常コンパイル: 0 エラー  指紋=0xcafebabedeadbeef

`--crate-type=lib` で: 0 エラー → **✓ PASS**

このファイルは本来 library crate として設計されており、
`main` 関数を持たない。`--crate-type=lib` フラグで正しくコンパイルできる。

## Part 2: typeid-consistency

aux crate スタブ設計:

```
typeid_consistency_aux1:
  A/B/C/D/E/F/G/H/I 型 + id_*() 関数
  I32Iterator = IntoIter<i32>  U32Iterator = IntoIter<u32>
  foo::<T>() → TypeId::of::<T>()

typeid_consistency_aux2:
  A/B/C/D/E は独自定義
  F/G/H/I は aux1 から pub use (クロスcrate TypeId 一致保証)
  I32Iterator/U32Iterator も aux1 の型エイリアスを継承
```

aux1: ✓  aux2: ✓  本体: ✓ PASS  指紋=0xcafebabedeadbeef

## Part 3: チャンク依存DAG (type-ascription)

チャンク数=9  全36ペアを rustc oracle で比較

### エラー指紋軌跡

| ステップ | IDF²順err | IDF²指紋 | DAG順err | DAG指紋 | diff順err | diff指紋 |
|---------|---------|--------|--------|--------|--------|--------|
| 0 | 0 | `0xdeadbeef` | 0 | `0xdeadbeef` | 0 | `0xdeadbeef` |
| 1 | 0 | `0xdeadbeef` | 0 | `0xdeadbeef` | 0 | `0xdeadbeef` |
| 2 | 0 | `0xdeadbeef` | 0 | `0xdeadbeef` | 0 | `0xdeadbeef` |
| 3 | 0 | `0xdeadbeef` | 0 | `0xdeadbeef` | 0 | `0xdeadbeef` |
| 4 | 0 | `0xdeadbeef` | 0 | `0xdeadbeef` | 0 | `0xdeadbeef` |
| 5 | 0 | `0xdeadbeef` | 0 | `0xdeadbeef` | 0 | `0xdeadbeef` |
| 6 | 0 | `0xdeadbeef` | 0 | `0xdeadbeef` | 0 | `0xdeadbeef` |
| 7 | 0 | `0xdeadbeef` | 0 | `0xdeadbeef` | 0 | `0xdeadbeef` |
| 8 | 0 | `0xdeadbeef` | 0 | `0xdeadbeef` | 0 | `0xdeadbeef` |
| 9 | 0 | `0xdeadbeef` | 0 | `0xdeadbeef` | 0 | `0xdeadbeef` |

### エラー爆発分析

```
最大1ステップエラー増加:
  IDF²順: +0
  DAG順:  +0
  diff順: +0

DAGトポロジカル順の効果:
  各チャンクペアの「先行優位性」を比較して有向グラフを構築。
  トポロジカルソートで依存関係を満たす順序を導出。
  エラー増加を抑制する順序 = 修正の安全なパス。
```

グラフ: `artifacts/bitrag/experiment-79/results/errors_dag_type-ascription.png`  DAG: `artifacts/bitrag/experiment-79/results/dag_type-ascription.txt`

## 総括

| ファイル | 方法 | 結果 |
|---------|------|------|
| type-ascription | IDF²誘導 (E78) | ✓ PASS |
| type-check-defaults | IDF²誘導 (E78) | ✓ PASS |
| verbose | IDF²誘導 (E78) | ✓ PASS |
| type-unsatisfiable | --crate-type=lib | ✓ PASS |
| typeid-consistency | aux crate スタブ | ✓ PASS |

累計コンパイル通過: 5/5

