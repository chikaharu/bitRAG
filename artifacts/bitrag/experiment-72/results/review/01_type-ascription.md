# 01: type-ascription — 修正提案・遷移・コードレビュー

## エラー原因

`#![feature(type_ascription)]` は nightly-only の不安定機能。  
stable rustc (1.xx) では `type_ascribe!(expr, Type)` マクロ自体が存在しない。  
コンパイラオラクルは常に「この機能は安定版では使えない」と言い続ける。

---

## buggy (943 bytes)

```rust
//@ run-pass

#![allow(dead_code, unused_variables, unused_assignments)]

// Type ascription doesn't lead to unsoundness
#![feature(type_ascription)]

use std::mem;

const C1: u8 = type_ascribe!(10, u8);
const C2: [u8; type_ascribe!(1, usize)] = [1];

struct S { a: u8 }

fn main() {
    assert_eq!(type_ascribe!(C1.into(), i32), 10);
    assert_eq!(C2[0], 1);

    let s = S { a: type_ascribe!(10, u8) };
    let arr = &[1u8, 2, 3];

    let mut v = type_ascribe!(arr.iter().cloned().collect(), Vec<_>);
    v.push(4);
    assert_eq!(v, [1, 2, 3, 4]);

    let a = type_ascribe!(1, u8);
    let b = type_ascribe!(a.into(), u16);
    assert_eq!(v[type_ascribe!(a.into(), usize)], 2);
    assert_eq!(mem::size_of_val(&a), 1);
    assert_eq!(mem::size_of_val(&b), 2);
    assert_eq!(b, type_ascribe!(1, u16));

    let mut v = Vec::new();
    type_ascribe!(v, Vec<u8>) = vec![1, 2, 3]; // Place expression type ascription
    assert_eq!(v, [1u8, 2, 3]);
}
```

---

## gold (634 bytes)

```rust
#![allow(dead_code, unused_variables, unused_assignments)]

use std::mem;

const C1: u8 = 10;
const C2: [u8; 1] = [1];

struct S { a: u8 }

fn main() {
    assert_eq!(10 as i32, 10);
    assert_eq!(C2[0], 1);

    let s = S { a: 10 };
    let arr = &[1u8, 2, 3];

    let mut v = arr.iter().cloned().collect::<Vec<_>>();
    v.push(4);
    assert_eq!(v, [1, 2, 3, 4]);

    let a = 1;
    let b = a as u16;
    assert_eq!(v[a as usize], 2);
    assert_eq!(mem::size_of_val(&a), 1);
    assert_eq!(mem::size_of_val(&b), 2);
    assert_eq!(b, 1);

    let mut v = Vec::new();
    v = vec![1, 2, 3];
    assert_eq!(v, [1u8, 2, 3]);
}
```

---

## diff 要約

| 操作 | 変更内容 |
|------|---------|
| 削除 | `//@ run-pass` ディレクティブ |
| 削除 | コメント "Type ascription doesn't lead to unsoundness" |
| 削除 | `#![feature(type_ascription)]` |
| 置換 | `type_ascribe!(10, u8)` → `10` (×2) |
| 置換 | `type_ascribe!(1, usize)` → `1` |
| 置換 | `type_ascribe!(C1.into(), i32)` → `10 as i32` |
| 置換 | `type_ascribe!(arr.iter()..., Vec<_>)` → `arr.iter()....collect::<Vec<_>>()` |
| 置換 | `type_ascribe!(a.into(), u16)` → `a as u16` |
| 置換 | `type_ascribe!(a.into(), usize)` → `a as usize` |
| 置換 | `type_ascribe!(1, u16)` → `1` |
| 置換 | `type_ascribe!(v, Vec<u8>) = vec![...]` → `v = vec![...]` |

---

## 遷移ログ (E72実験)

```
H_start = 2  (stable rustc でfeature gateエラー×2相当)
xcorr_peak = 98735  at k* = 0  (buggyとgoldの位相ずれなし)
XCORR len = 2323 nibble

保存的受理 = 47/60  P1受理率 78%
破綻受理   = 0/60   → 保存則破綻なし
P2受理 = 29/40

gc_H  = +0.0000  (H_min = 2 = H_start、誤り数変化なし)
gc_u4 = +0.0844  (nibble一致率 +8.44%)

compile-pass: ✗ (H_min = 2)
```

nibble一致率は +8.44% 改善したにもかかわらず、H_min が H_start と同値に留まった。  
これは `#![feature(type_ascription)]` の削除という構文レベルの変更が必要であり、  
nibble保存則ウォークでは「行を丸ごと削除する」操作が苦手であることを示す。

---

## Linus Torvalds スタイル コードレビュー

> このファイルに対してnibble保存則ウォークを走らせて「nibble一致率が改善した」などと言っているが、H=0にすら到達していない。何が「保存的ステップ」だ。コンパイラが嫌がっているのは `#![feature(type_ascription)]` の一行だ。これを消すだけでいい。nibbleがどう並ぼうが、feature gateは feature gate だ。
>
> 「宇宙検閲官的断絶」とかいうポエムをアンカー配列に持たせる前に、まずコンパイラが何と言っているかを読め。stable rustcは type_ascription を知らない。永遠に知らない。nibble空間で何回ウォークしようが、stable rustcは nightly featureを有効にしない。
>
> type_ascribe! の全置換は:
> - `type_ascribe!(expr, T)` → `expr as T`  (プリミティブ変換)
> - `type_ascribe!(iter.collect(), Vec<_>)` → `iter.collect::<Vec<_>>()`  (ターボフィッシュ)
> - `type_ascribe!(v, Vec<u8>) = rhs` → `v = rhs` (place expression → 単純代入)
>
> 合計15行の置換。これはnibble探索で解ける問題ではない。これは**テキスト置換**の問題だ。nibble保存則は誤った抽象化レベルで戦っている。
>
> 評価: ウォークの設計思想は面白い。だが、このファイルに対してはそもそも適用すべきではなかった。適用領域の判断が間違っている。

**compile-pass可否**: stable rustcでは原理的に不可。nightly + `#![feature(type_ascription)]` でのみ通る。
