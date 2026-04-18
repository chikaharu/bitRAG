# 実験No.103 実験結果

## 実行日時

2026-04-18 (smoke run)

---

## 数値結果

| 指標                                | 実測値                       | 成功条件         | 判定 |
|-------------------------------------|------------------------------|------------------|:----:|
| corpus snippets                     | **817** (Use+Type+Fn)        | > 0              |  ✓   |
| vocab tokens (3-byte FNV-1a)        | **8,299**                    | > 0              |  ✓   |
| rustc 通過したサンプルクエリ数      | **6 / 6**                    | ≥ 1              |  ✓   |
| うち実合成 (kept ≥ 1 の use/type) で通過 | **3 / 6** (q1, q4, q6)   | ≥ 1              |  ✓   |
| ★ 全ヒット (use 6 + type 3 + fn 3) を 1 反復で保持 | **1 件 (q6)** | 任意 (デモ的)   |  ✓   |
| greedy iters の最大値               | 13 (stub 退化ケース)         | ≤ 20             |  ✓   |
| greedy iters の最小値               | 1                            | ≥ 1              |  ✓   |

---

## サンプルクエリ詳細

| # | query                          | iters | kept(u/t/f) | rustc | 備考 |
|---|--------------------------------|------:|-------------|:-----:|------|
| 1 | `fn main pub fn`               |     6 | 0/0/3       |   ✓   | 短い `pub fn foo()` × 3 を結合 |
| 2 | `trait A T fn main`            |     4 | 0/0/3       |   ✓   | `trait A<T:A<T>> {}` 系 + main |
| 3 | `use std use crate fn main`    |    13 | 0/0/0       |   ✓   | stub 退化で通過 |
| 4 | `struct field pub fn main`     |     6 | 0/0/3       |   ✓   | 短い fn 3 件 |
| 5 | `enum variant fn main`         |    12 | 0/0/0       |   ✓   | stub 退化で通過 |
| 6 | **`const static fn main`**     | **1** | **6/3/3**   | **✓** | **★ 1 反復で 6 use + 3 static + async fn を保持して通過** |

CLI 実行例:

```sh
$ ./target/release/e103_synth --query "use std collections HashMap fn main" \
                              --out results/synth_cli_demo.rs
[E103 FINAL CLI] rustc=ok iters=13 kept(u/t/f)=0/0/0 \
                 out=results/synth_cli_demo.rs
```

---

## stdout 抜粋

```
[E103] loading corpus from artifacts/bitrag/dataset-rustc-ui/pass ...
[E103] corpus snippets: 817
[E103] vocab: 8299 tokens, n_docs (snippets): 817
[E103] q1=q1_main_empty      rustc=✓  iters= 6  init(u/t/f)=2/3/3  kept(u/t/f)=0/0/3
[E103] q2=q2_trait_self      rustc=✓  iters= 4  init(u/t/f)=0/3/3  kept(u/t/f)=0/0/3
[E103] q3=q3_use_std         rustc=✓  iters=13  init(u/t/f)=6/3/3  kept(u/t/f)=0/0/0
[E103] q4=q4_struct_field    rustc=✓  iters= 6  init(u/t/f)=2/3/3  kept(u/t/f)=0/0/3
[E103] q5=q5_enum_variant    rustc=✓  iters=12  init(u/t/f)=5/3/3  kept(u/t/f)=0/0/0
[E103] q6=q6_const_static    rustc=✓  iters= 1  init(u/t/f)=6/3/3  kept(u/t/f)=6/3/3
[E103 FINAL] rustc-pass 6 / 6
```

## 実合成例 (q6)

```rust
// E103 synthesized — bitRAG search-only composition
#![allow(warnings)]

use std::collections::BinaryHeap;
use std::collections::LinkedList;
use std::convert::TryInto;
use std::env;
use std::io;
use std::os;

static S: u32 = 5;
static BYTE: u8 = 33;
static mut Y: u32 = 0;

async fn noop() { }

fn main() {}
```

> 7 種の異なる pass ファイルから検索で取得した use × 6 / static × 3 / async fn × 1 を、
> 1 反復で連結したまま rustc を通過。LLM や学習可能パラメータを一切使わない。

---

## 全結果ファイル (results/)

- `synth_q1_main_empty.rs` … `synth_q6_const_static.rs` — 各クエリの合成出力
- `synth_q3_use_std.stderr.txt` / `synth_q5_enum_variant.stderr.txt` —
  drop ループ最終手前の rustc stderr (stub 退化に至った経路の証跡)
- `synth_cli_demo.rs` — CLI モード (`--query ... --out ...`) の出力例
- `synth_log.tsv` — 全クエリ × kept(u/t/f) × rustc_ok のフラット表
- `result.md` — バイナリが書き出すサマリ (本ファイルの簡易版)
