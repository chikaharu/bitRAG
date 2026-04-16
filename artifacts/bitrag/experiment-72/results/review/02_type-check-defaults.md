# 02: type-check-defaults — 修正提案・遷移・コードレビュー

## エラー原因

型パラメータのデフォルト値が制約を満たしていない。

| エラー箇所 | 原因 |
|-----------|------|
| `Foo<i32, i32>` をデフォルトに | `i32: FromIterator<i32>` が不成立 |
| `T:Copy=String` | `String: Copy` が不成立 |
| `T=String where T: Copy` | 同上 |
| `T:Copy=String` (trait) | 同上 |
| `Base<T=String>: Super<T>` | `T: Copy` が Base 定義では保証されていない |
| `T:Iterator=IntoIter<i32>` where `T::Item: Add<u8>` | `i32 + u8` が不成立 |

合計**8エラー** → これが H_start=8 の根拠。

---

## buggy (483 bytes)

```rust
use std::iter::FromIterator;
use std::vec::IntoIter;
use std::ops::Add;

struct Foo<T, U: FromIterator<T>>(T, U);
struct WellFormed<Z = Foo<i32, i32>>(Z);
//~^ ERROR a value of type `i32` cannot be built from an iterator over elements of type `i32`
struct WellFormedNoBounds<Z:?Sized = Foo<i32, i32>>(Z);
//~^ ERROR a value of type `i32` cannot be built from an iterator over elements of type `i32`

struct Bounds<T:Copy=String>(T);
//~^ ERROR the trait bound `String: Copy` is not satisfied [E0277]

struct WhereClause<T=String>(T) where T: Copy;
//~^ ERROR the trait bound `String: Copy` is not satisfied [E0277]

trait TraitBound<T:Copy=String> {}
//~^ ERROR the trait bound `String: Copy` is not satisfied [E0277]

trait Super<T: Copy> { }
trait Base<T = String>: Super<T> { }
//~^ ERROR the trait bound `T: Copy` is not satisfied [E0277]

trait ProjectionPred<T:Iterator = IntoIter<i32>> where T::Item : Add<u8> {}
//~^ ERROR cannot add `u8` to `i32` [E0277]

fn main() { }
```

---

## gold (455 bytes)

```rust
use std::iter::FromIterator;
use std::vec::IntoIter;
use std::ops::Add;

struct Foo<T, U: FromIterator<T>>(T, U);
struct WellFormed<Z = Foo<i32, Vec<i32>>>(Z);

struct WellFormedNoBounds<Z:?Sized = Foo<i32, Vec<i32>>>(Z);

struct Bounds<T:Copy=i32>(T);

struct WhereClause<T=i32>(T) where T: Copy;

trait TraitBound<T:Copy=i32> {}

trait Super<T> { }
trait Base<T = i32>: Super<T> { }

trait ProjectionPred<T:Iterator<Item=u8> + Add<u8>> {}

fn main() { }
```

---

## diff 要約

| 操作 | 変更内容 |
|------|---------|
| 置換 | `Foo<i32, i32>` → `Foo<i32, Vec<i32>>` (×2) |
| 削除 | `//~^` エラーコメント全行 (7行) |
| 置換 | `T:Copy=String` → `T:Copy=i32` (×3箇所) |
| 置換 | `T=String where T: Copy` → `T=i32 where T: Copy` |
| 置換 | `Super<T: Copy>` → `Super<T>` (Copy制約を外す) |
| 置換 | `Base<T=String>: Super<T>` → `Base<T=i32>: Super<T>` |
| 置換 | `T:Iterator = IntoIter<i32>` where `T::Item: Add<u8>` → `T:Iterator<Item=u8> + Add<u8>` |

**核心**: デフォルト型引数を「制約を満たすもの」に置き換える。`String→i32`、`Foo<i32,i32>→Foo<i32,Vec<i32>>`。

---

## 遷移ログ (E72実験)

```
H_start = 8  (8つのエラー: 型制約違反 ×7 + FromIterator ×1)
xcorr_peak = 100264  at k* = 0  (位相ずれなし)
XCORR len = 1965 nibble

保存的受理 = 59/60  P1受理率 98% ← 全5ファイル中最高
破綻受理   = 0/60
P2受理 = 40/40  ← P2完全受理

gc_H  = +0.7500  ← 全5ファイル中最高 (H=8→H_min=2、6エラー解消)
gc_u4 = +0.1407  ← 全5ファイル中2位

compile-pass: ✗ (H_min = 2 残留)
```

### H_min=2 残留の理由

8エラーのうち6つを nibble ウォークが解消。残る2エラーは:
1. `//~^` アノテーション構文をコンパイラがエラーコメントとして扱う
2. `trait ProjectionPred` のデフォルト型引数変更が nibble 粒度では到達困難

`//~^` は rustc テストハーネス専用の構文で、stable rustc は理解しない。
これを削除するには「行全体を削除」という操作が必要。nibble 保存則では行削除は表現できない。

---

## Linus Torvalds スタイル コードレビュー

> gc_H=+0.7500 は確かに良い。H=8→H_min=2 というのは、nibble ウォークがデフォルト型引数の修正をある程度正しく誘導したことを意味する。P1受理率98%も悪くない。数字だけ見ると「おっ」と思う。
>
> だが、H_min=2 で止まった理由を正確に理解しているか? `//~^` アノテーションだ。これはrustcテストスイート専用のコメントで、stable rustcが「エラー」として扱う。このコメントを消すだけで恐らくH=0になる。それをnibble保存則で解こうとしている。コメント行の削除をnibble保存則でモデル化するのは、ハンマーで蚊を叩くようなものだ。
>
> gold版を見ろ。`//~^` が全部消えている。7行の削除だ。それだけだ。
>
> nibble ウォークが6エラーを解消した事実は評価する。デフォルト型引数の空間を nibble レベルで探索して、`String→i32` の変更方向を見つけたのは興味深い。だが「見つけた」のか「偶然そちらに向いた」のかが不明瞭だ。nibble 保存則が型制約の意味論を理解しているわけではない。
>
> 次に実装すべきは「コメント行フィルタ」: `//~^` を含む行を前処理で削除してからオラクルに渡す。これで恐らく H=0 に到達できる。nibble探索よりこちらが先だ。

**compile-pass可否**: 前処理で `//~^` アノテーション全削除後ならば可能性あり。nibbleウォーク単独では H_min=2 が下限。
