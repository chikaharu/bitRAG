# 04: typeid-consistency — 修正提案・遷移・コードレビュー

## エラー原因

3重の問題が積み重なっている:

1. `//@ aux-build: typeid-consistency-aux1.rs` — 外部クレート aux1/aux2 が必要。stable rustc 単体実行では extern crate が解決できない
2. `use std::hash::SipHasher` — SipHasher は Rust 1.13 で deprecated、現在は `std::collections::hash_map::DefaultHasher` を使う
3. buggy版の `main()` 関数は `...` (省略形) を含む不完全なコード

---

## buggy (3438 bytes, 抜粋)

```rust
//! Checks the correctness and consistency of `std::any::TypeId::of`.
//@ run-pass
#![allow(deprecated)]
//@ aux-build:typeid-consistency-aux1.rs
//@ aux-build:typeid-consistency-aux2.rs

extern crate typeid_consistency_aux1 as other1;
extern crate typeid_consistency_aux2 as other2;

use std::any::TypeId;
use std::hash::{Hash, Hasher, SipHasher};   // ← SipHasher は deprecated

struct A;
struct Test;

pub fn main() {
...                           // ← 省略形: main 本体が不完全

    assert_eq!(a, d);
    assert_eq!(b, e);
    assert_eq!(c, f);

    let (a, b) = (TypeId::of::<usize>(), TypeId::of::<usize>());

    let mut s1 = SipHasher::new();   // ← deprecated
    a.hash(&mut s1);
    let mut s2 = SipHasher::new();
    b.hash(&mut s2);
    assert_eq!(s1.finish(), s2.finish());

    // Check projections
    assert_eq!(TypeId::of::<other1::I32Iterator>(), other1::id_i32_iterator());
    ...
    assert_ne!(TypeId::of::<fn(fn(A) -> A) -> A>(), TypeId::of::<fn(fn() -> A, A) -> A>());
    ...
}
```

---

## gold (3982 bytes, 主要変更箇所)

```rust
//! Checks the correctness and consistency of `std::any::TypeId::of`.
#![allow(deprecated)]

extern crate typeid_consistency_aux1 as other1;
extern crate typeid_consistency_aux2 as other2;

use std::any::TypeId;
use std::hash::{Hash, Hasher};
use std::collections::hash_map::DefaultHasher;   // ← SipHasher → DefaultHasher

struct A;
struct Test;

pub fn main() {
    // main 本体が完全に展開されている
    assert_eq!(TypeId::of::<other1::A>(), other1::id_A());
    // ... (完全なアサーション群)

    let mut s1 = DefaultHasher::new();   // ← SipHasher → DefaultHasher
    a.hash(&mut s1);
    let mut s2 = DefaultHasher::new();
    b.hash(&mut s2);
    assert_eq!(s1.finish(), s2.finish());
    // ...
}
```

---

## diff 要約

| 操作 | 変更内容 |
|------|---------|
| 削除 | `//@ run-pass` |
| 削除 | `//@ aux-build:` (2行) |
| 削除 | `use std::hash::..., SipHasher` から SipHasher を除去 |
| 追加 | `use std::collections::hash_map::DefaultHasher` |
| 置換 | `SipHasher::new()` → `DefaultHasher::new()` (×2) |
| 展開 | `main()` 内の `...` を完全なアサーション群に展開 (+90行程度) |
| 整形 | 長い `assert_ne!` の1行形式 → 複数行形式 |

---

## 遷移ログ (E72実験)

```
H_start = 3
xcorr_peak = 290108  at k* = 8088  ← 非ゼロ: 唯一の位相シフト検出
XCORR len = 8123 nibble

保存的受理 = 52/60
破綻受理   = 0/60
P2受理 = 39/40

gc_H  = +0.3333  (H=3→H_min=2、1エラー解消)
gc_u4 = +0.0192

compile-pass: ✗ (H_min = 2、外部クレート問題は解消不能)
```

### k* = 8088 の意味

typeid-consistency は他の4ファイルと異なり `k* ≠ 0` を示した。これは buggy と gold の nibble 列に有意な位相ずれ (8088 nibble = 約4044バイト) があることを意味する。gold 版は main() 本体が大幅に展開されており、サイズが大きい (3982 vs 3438 bytes)。XCORR がこの挿入を「位相シフト」として検出した結果が k*=8088 だ。

---

## Linus Torvalds スタイル コードレビュー

> k*=8088 が出た。これだけ眺めていても楽しい。nibble構造化XCORRが「buggyとgoldのサイズ差 = 位相シフト」を正しく検出している。テストを書く価値のある観測だ。
>
> しかし SipHasher の問題について言わせてほしい。SipHasher は Rust 1.13 (2016年) で deprecated になった。今は2026年だ。10年前の deprecated APIを使っているコードを「難関ファイル」として実験対象にするのは、骨董品を修理しているようなものだ。`DefaultHasher` への置換は一行だ。
>
> 本当の問題は `aux-build` だ。`typeid-consistency-aux1.rs` と `typeid-consistency-aux2.rs` が存在しないと `extern crate` が解決できない。nibble ウォークで何をしても、ファイルシステムに aux クレートが存在しなければリンクできない。これは nibble レベルの問題ではなく、ビルドシステムの問題だ。
>
> 解決策: aux クレートをスタブとして生成し、`--extern typeid_consistency_aux1=...` を rustc に渡す。それか、`extern crate` の行を削除して、使われている関数 (`other1::id_A()` 等) を直接定義に置き換える。どちらも nibble 保存則の守備範囲外だ。
>
> `main()` の `...` 展開 (+90行) も nibble 保存則では無理がある。nibble ウォークは既存の nibble を入れ替えるが、「存在しない行を生成する」ことはできない。生成モデルが必要だ。nibble 空間の保存則ウォークは「修正」には向いているが「補完」には向いていない。

**compile-pass可否**: aux クレートのスタブ自動生成が必要。nibble ウォーク単独では不可 (外部クレート依存の解消が必要)。k*=8088 の位相シフト検出は実験上の成果として記録すべき。
