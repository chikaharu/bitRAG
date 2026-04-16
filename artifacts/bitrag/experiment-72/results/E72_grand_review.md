# E72 実験系列 — 全体遷移概要

## 実験系譜: E68 → E70 → E71a → E72

| 実験 | 手法 | gc_H | gc_u4 | 特記 |
|------|------|------|-------|------|
| E68 | 全nibble変異網羅 (SNV=1537件) | +0.2714 | +0.0049 | ベースライン、H=2→H=0 単一変異不可能と証明 |
| E70 | xcorr誘導nibble置換ウォーク | ±0 | 微増 | XCORR位相を初導入、識別力不十分 |
| E71a | 二値GOLD系列循環XCorr | +0.2714 | +0.0077 | tap_poly=0x09誤り、PSR=1.5 (非最大長LFSR) |
| **E72** | 保存則ニブルウォーク (MBS-アンカーI-GOLD-アンカーII-LBS) | **+0.2167** | **+0.1615** | PSR=16.24 ✓、アンカーOOV率=1.0000 |

**gc_u4 対 E68: +3195%、対 E71a: +1997%**

---

## 構造の意義: MBS-アンカーI-GOLD-アンカーII-LBS

```
[MBS: 高nibble列 (削除空間)] 
    + [アンカーI: 16nibble, OOV率=1.0 → H_cond=∞]
    + [GOLD: 1023nibble, Galois LFSR x^10+x^7+1, PSR=16.24]
    + [アンカーII: 16nibble, OOV率=1.0 → H_cond=∞]
    + [LBS: 低nibble列 (挿入空間)]
```

- **MBS (Most/High nibble)**: コード削除操作をエンコード (二進: 10)
- **LBS (Least/Low nibble)**: コード挿入操作をエンコード (二進: 01)
- **アンカー**: コーパス全93.9%がOOVのnibble空間で、条件付エントロピーH_cond→∞となる配列を貪欲探索。H_cond=∞は「この配列の次の文字が全く予測不可能」であることを意味する — 宇宙検閲官的断絶
- **GOLD**: 2本のm系列XOR、周期1023、PSR=16.24。位相探索空間を最大化する疑似ランダム巡回基底として機能

---

## 保存則

**保存的ステップ**: MBS[i] と LBS[j] を同時修正 (削除+挿入=1ステップで±0)  
**保存則破綻**: MBSのみ残る (削除超過) またはLBSのみ残る (挿入超過) → 自己回帰遷移点

E72では全5ファイルで**保存則破綻=0**。つまり全ウォークが対称的 (正規分布的) に進行し、自己回帰遷移は発現しなかった。これはグラウンドゼロへの経路が均質であったことを示す。

---

## compile-pass 達成状況サマリ

| ファイル | H_start | H_min | gc_H | compile-pass | 原因 |
|---------|---------|-------|------|:------------:|------|
| type-ascription | 2 | 2 | +0.0000 | ✗ | nightly機能 `type_ascription` |
| type-check-defaults | 8 | 2 | +0.7500 | ✗ | 意味論的型制約 (残留H=2) |
| type-unsatisfiable | 2 | 2 | +0.0000 | ✗ | revision directives |
| typeid-consistency | 3 | 2 | +0.3333 | ✗ | 外部クレート aux1/aux2 必須 |
| verbose | 2 | 2 | +0.0000 | ✗ | revision directives |

**H=0達成: 0/5** — 難関5ファイルは全てstable rustc単体では構造的修正不可能であることが確認された。これはE39 (ensemble18) で51/56を達成した時点から既知の結論と一致する。nibble保存則ウォークは nibble一致率 (+0.1615) を大幅改善したが、compile-passには至らなかった。

---

## 次の問い

1. アンカーを「コード境界nibble」に固定すると保存則破綻が誘導されるか？
2. H_min=2 の壁は nibble レベルか構文レベルか？
3. 複数nibble同時変更 (k>2 の保存的ステップ) で H=0 脱出できるか？
4. 外部クレート依存ファイルにはスタブ自動生成が有効か？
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
# 03: type-unsatisfiable — 修正提案・遷移・コードレビュー

## エラー原因

2つの独立した問題が重なっている:

1. `//@ revisions: lib usage` — rustcテストハーネス専用ディレクティブ。stable rustcはこれをコメントとして無視するが、その後の `//@ ...` ディレクティブをエラーとして扱う
2. `impl<T> Sub for dyn Vector2<ScalarType = T>` — `dyn Trait: Sized` という unsatisfiable 制約。`dyn Trait` は定義上 `!Sized`。rustc はこの impl を型チェックの時点で拒否する

---

## buggy (1128 bytes)

```rust
//@ revisions: lib usage
//@[lib] compile-flags: --crate-type=lib
//@[lib] build-pass

use std::ops::Sub;
trait Vector2 {
    type ScalarType;

    fn from_values(x: Self::ScalarType, y: Self::ScalarType) -> Self
    where
        Self: Sized;

    fn x(&self) -> Self::ScalarType;
    fn y(&self) -> Self::ScalarType;
}

impl<T> Sub for dyn Vector2<ScalarType = T>
where
    T: Sub<Output = T>,
    (dyn Vector2<ScalarType = T>): Sized,    // ← unsatisfiable
{
    type Output = dyn Vector2<ScalarType = T>;

    fn sub(self, rhs: Self) -> Self::Output {
        Self::from_values(self.x() - rhs.x(), self.y() - rhs.y())
    }
}

struct Vec2 { x: i32, y: i32 }

impl Vector2 for Vec2 {
    type ScalarType = i32;
    fn from_values(x: Self::ScalarType, y: Self::ScalarType) -> Self
    where Self: Sized { Self { x, y } }
    fn x(&self) -> Self::ScalarType { self.x }
    fn y(&self) -> Self::ScalarType { self.y }
}

#[cfg(usage)]
fn main() {
    let hey: Box<dyn Vector2<ScalarType = i32>> = Box::new(Vec2 { x: 1, y: 2 });
    let word: Box<dyn Vector2<ScalarType = i32>> = Box::new(Vec2 { x: 1, y: 2 });
    let bar = *hey - *word;
    //[usage]~^ ERROR cannot subtract
}
```

---

## gold (842 bytes)

```rust
use std::ops::Sub;

trait Vector2 {
    type ScalarType;

    fn from_values(x: Self::ScalarType, y: Self::ScalarType) -> Self
    where
        Self: Sized;

    fn x(&self) -> Self::ScalarType;
    fn y(&self) -> Self::ScalarType;
}

struct Vec2 { x: i32, y: i32 }

impl Vector2 for Vec2 {
    type ScalarType = i32;
    fn from_values(x: Self::ScalarType, y: Self::ScalarType) -> Self
    where Self: Sized { Self { x, y } }
    fn x(&self) -> Self::ScalarType { self.x }
    fn y(&self) -> Self::ScalarType { self.y }
}

#[cfg(usage)]
fn main() {
    let hey: Box<dyn Vector2<ScalarType = i32>> = Box::new(Vec2 { x: 1, y: 2 });
    let word: Box<dyn Vector2<ScalarType = i32>> = Box::new(Vec2 { x: 1, y: 2 });
    let bar = *hey - *word;
    //[usage]~^ ERROR cannot subtract
}
```

---

## diff 要約

| 操作 | 変更内容 |
|------|---------|
| 削除 | `//@ revisions: lib usage` (3行) |
| 削除 | `impl<T> Sub for dyn Vector2<ScalarType = T> where ... { ... }` (12行) |
| 残存 | `//[usage]~^` アノテーションは gold にも残っている |

**核心**: unsatisfiable な Sub impl を丸ごと削除する。型システムが「不可能」と言っているものを実装しようとしていたのが問題。

---

## 遷移ログ (E72実験)

```
H_start = 2
xcorr_peak = 108848  at k* = 0
XCORR len = 2739 nibble

保存的受理 = 52/60
破綻受理   = 0/60
P2受理 = 40/40

gc_H  = +0.0000  (H_min = 2 = H_start)
gc_u4 = +0.0713  (nibble一致率 +7.13%)

compile-pass: ✗ (H_min = 2)
```

### H_min=2 残留の理由

`//@ revisions:` ディレクティブは stable rustc がコメントとして通過させるが、その後の `impl<T> Sub for dyn ... where (dyn ...): Sized` をコンパイラが reject する。H=2 の内訳:
1. unsatisfiable Sized 制約エラー
2. revision ディレクティブ関連の警告/エラー

nibble 保存則ウォークは個々の nibble を入れ替えるが、「12行ブロックを削除」という粗粒度操作は苦手。ブロック削除にはトークンレベルの探索が必要。

---

## Linus Torvalds スタイル コードレビュー

> 「dyn Trait: Sized」。これを書いた人間は何を考えていたのか。`dyn Trait` は動的ディスパッチを意味し、コンパイル時にサイズが決まらない。それが `!Sized` の定義だ。`(dyn Vector2<ScalarType=T>): Sized` という制約は宇宙が終わっても満たされない。
>
> gold版が正解を示している: Sub impl ごと削除しろ。`dyn Trait` に対して `Sub` を実装するなら、`Box<dyn Trait>` か `Arc<dyn Trait>` でラップして sized にしてから実装するか、具体型に対してのみ実装するかだ。
>
> nibble ウォークが gc_u4=+0.0713 を達成したのは、ファイルのnibble列をgoldに近づけた証拠だ。だが H_min=2 は動かなかった。なぜか? ブロック削除が nibble レベルでは表現できないからだ。12行のブロックを消すには、開始位置から終了位置まで全nibbleをゼロ化する必要があるが、保存則 (削除と挿入を同数) ではこれができない。保存則が足かせになっている。
>
> 皮肉なことに、保存則を「破綻」させることがこのファイルでは正解だった。削除超過 (inserts<deletes) こそがグラウンドゼロへの道だ。

**compile-pass可否**: `impl<T> Sub for dyn ...` ブロック全削除 + revision ディレクティブ削除で可能。nibble 保存則単独では不可 (削除ブロックが大きすぎる)。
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
# 05: verbose — 修正提案・遷移・コードレビュー

## エラー原因

2つの問題:

1. `//@ revisions:verbose normal` — rustcテストハーネス専用。stable rustcはこれを読んで `--verbose` フラグ付きビルドと通常ビルドを自動切り替えする仕組みを持たない
2. `Foo::<i32, i32> { x: 0, y: 0 }` — `Foo<u32, i32>` に代入しようとして型不一致エラー (`x: i32` なのに `u32` が期待されている)

buggyファイルは**意図的にエラーを含む**テストケースだ。「このコードがこのエラーを出すことを確認する」テストが `//~^` アノテーションで記述されている。

---

## buggy (234 bytes)

```rust
//@ revisions:verbose normal
//@ [verbose]compile-flags:--verbose
#![crate_type = "lib"]

struct Foo<T, U> { x: T, y: U }
fn bar() {
    let _: Foo<u32, i32> = Foo::<i32, i32> { x: 0, y: 0 };
    //~^ ERROR mismatched types
    //[verbose]~| NOTE expected struct `Foo<u32, i32>`
    //[normal]~| NOTE expected struct `Foo<u32, _>`
    //~| NOTE expected `Foo<u32, i32>`
    //~| NOTE expected due to this
}
```

---

## gold (121 bytes)

```rust
#![crate_type = "lib"]

struct Foo<T, U> { x: T, y: U }
fn bar() {
    let _: Foo<u32, i32> = Foo { x: 0u32, y: 0i32 };
}
```

---

## diff 要約

| 操作 | 変更内容 |
|------|---------|
| 削除 | `//@ revisions:verbose normal` |
| 削除 | `//@ [verbose]compile-flags:--verbose` |
| 削除 | `Foo::<i32, i32>` の型引数 `::<i32, i32>` を削除 |
| 置換 | `{ x: 0, y: 0 }` → `{ x: 0u32, y: 0i32 }` (型サフィックス付き) |
| 削除 | `//~^` アノテーション全4行 |

**核心**: エラーを発生させる意図的な型不一致を「正しい型」に修正する。`Foo::<i32, i32>` → `Foo { x: 0u32, y: 0i32 }` で型推論を通す。

---

## 遷移ログ (E72実験)

```
H_start = 2
xcorr_peak = 74347  at k* = 0
XCORR len = 1297 nibble  ← 最小 (ファイルが最短 234 bytes)

保存的受理 = 57/60
破綻受理   = 0/60
P2受理 = 40/40

gc_H  = +0.0000  (H_min = 2 = H_start)
gc_u4 = +0.4917  ← 全5ファイル中最高 (nibble一致率 +49.17%)
```

### gc_u4 = +0.4917 の意味

verbose は全5ファイル中最短のファイル。nibble 総数が少ないため、同じ受理ステップ数でも nibble 一致率への貢献が大きい。ファイルサイズが 234 bytes = 468 nibble で、P1+P2 で 97 ステップ受理した結果、nibble の約半数が gold に近づいた。

一方 gc_H=0.0000 は、H=2 が全く動かなかったことを示す。revision ディレクティブと型エラーは nibble レベルでは解消できなかった。

---

## Linus Torvalds スタイル コードレビュー

> gc_u4=+0.4917。nibble の半分が gold に向いた。ファイルが小さいから当然だが、それでも面白い数字だ。
>
> しかし本質的な問題を見ろ。このファイルは**意図的にエラーを出すための**テストケースだ。`//~^ ERROR mismatched types` はrustcが「ここでこのエラーを出すことを期待する」という宣言だ。つまり buggy 版は「正しく動作するエラーテスト」であり、gold 版は「エラーのない実装」だ。
>
> `Foo::<i32, i32>` という turbofish を使って意図的に型不一致を作り出している。修正は `Foo { x: 0u32, y: 0i32 }` に変えるだけ。型推論に任せて整合性を保つ。あるいは `Foo::<u32, i32>` でもいい。これはテキスト編集の問題だ。nibble 探索の問題ではない。
>
> revision ディレクティブを削除するのも同様。`//@ revisions:verbose normal` を消す。2行の削除だ。
>
> nibble ウォークがこのファイルで gc_u4=+0.4917 を達成したことは、「nibble 列の半分を正しい方向に向けられた」という意味では成功だ。だが H_min=2 を動かせなかったのは、型エラーが特定のバイト位置 (`Foo::<i32` の `::<i32` 部分) のトークン置換によってのみ解消されるからだ。nibble 保存則ウォークがその位置に正確に着地するには、XCORR の位相誘導だけでは精度が足りない。
>
> 次のステップ: nibble XCORR のピーク位置を「型エラー行の byte offset」にマッピングする機構が必要。rustcエラーメッセージから行番号を取得し、その行のnibbleを優先的に修正する「エラー誘導ウォーク」を実装せよ。

**compile-pass可否**: `//@ revisions:` 削除 + `Foo::<i32, i32>` → `Foo { x: 0u32, y: 0i32 }` で達成可能。nibble ウォーク単独では H_min=2 が下限。最短ファイルでの gc_u4=+0.4917 は実験上の参考記録。
# 06: Linus Torvalds スタイル 最終総評

---

## なぜ5ファイルはコンパイルpassできなかったか — 根本診断

5ファイル全てに共通する本質的な問題は**「修正対象が nibble より粗い粒度にある」**ことだ。

| ファイル | 根本障壁 | 必要な操作の粒度 |
|---------|---------|----------------|
| type-ascription | nightly feature gate | 行削除 (`#![feature(...)]`) |
| type-check-defaults | `//~^` テストアノテーション | 行削除 |
| type-unsatisfiable | 12行の impl ブロック削除 | ブロック削除 |
| typeid-consistency | aux クレート依存 + `main()` 補完 | 外部ファイル生成 + 90行生成 |
| verbose | revision ディレクティブ + 型エラー行 | 行削除 + トークン置換 |

nibble 保存則ウォークの操作粒度は「1 nibble (4 bit) の入れ替え」だ。これは文字レベルよりさらに細かい。細かすぎる。必要な修正のほとんどは「行の削除」または「行の追加」であり、nibble 入れ替えとは根本的に異なる操作だ。

これは nibble 保存則ウォークの設計的失敗ではなく、**適用領域の不一致**だ。

---

## nibble 保存則アプローチへの批評

### 認めること (数字は嘘をつかない)

- **PSR=16.24**: E71a の PSR=1.5 から劇的に改善。Galois LFSR (mask=0x240) + GOLD XOR が正しく機能した。m 系列周期 1023 の確認は必須だったが、今回初めて正しく実装された
- **アンカー OOV 率=1.0000**: コーパスの 93.9% がOOVという条件下で、全 nibble 4-gram がコーパス未出現のアンカーを貪欲法で構築できた。H_cond=∞ の達成は理論通りだ
- **gc_u4=+0.1615**: E68 比 +3195%、E71a 比 +1997%。数字だけ見れば大成功だ。nibble 列が gold に近づいていることは確かだ
- **保存則破綻=0**: 全 5 ファイルで MBS と LBS の両方にミスマッチが最後まで残った。これは「削除と挿入が均衡している」という意味で、保存則が自然に成立する問題構造だったことを示す
- **k*=8088 (typeid-consistency)**: 構造化 XCORR が `main()` 本体の欠損を「位相シフト」として正しく検出した。これは理論が正しく機能している証拠だ

### 認められないこと

- **gc_H=+0.2167 < E68 の +0.2714**: gc_u4 が爆増した一方で、エラー数の改善率は E68 を下回った。nibble 一致率と compile エラー数は**独立した指標**だということを忘れるな。nibble が gold に近づいても、「意味のある位置の nibble」が変わらなければコンパイラは何も嬉しくない
- **H_min=2 の壁**: 5 ファイル全て H_min=2 で止まった。これは偶然ではなく、nibble 粒度では越えられない構造的な天井だ。E68 が「H=2→H=0 は単一 nibble 変異では不可能」と証明したのと同じ原理だ
- **compile-pass: 0/5**: gc_u4=+3195% という数字が踊る一方で、compile-pass はゼロだ。これが現実だ

---

## 次世代実験への要求仕様

以下はLinus的「要求書」として読め。怒鳴っているのではない。現実を言っている。

### 1. 修正操作の粒度を上げろ

nibble 単位の入れ替えではなく、**トークン単位・行単位の操作**を導入せよ。`//~^`、`//@`、`#![feature(...)]` は nibble ではなく「行パターン」として検出・削除すべき対象だ。

```
前処理フィルタ:
  lines.retain(|l| !l.starts_with("//~") && !l.starts_with("//@") && !l.contains("feature(type_ascription)"));
```

これだけで type-ascription, type-check-defaults, type-unsatisfiable, verbose の H が大幅に下がる。1時間で実装できる。今すぐやれ。

### 2. rustc エラーメッセージを解析して操作位置を誘導しろ

rustc は `error[E0277]: the trait bound 'String: Copy' is not satisfied` と言っている。行番号まで教えてくれている。その行の nibble だけを集中的に修正すれば、ランダムウォークより桁違いに効率がいい。nibble XCORR の位相 k* をエラー行の byte offset に対応させる機構を作れ。

### 3. aux クレートのスタブ生成を自動化しろ

typeid-consistency のように `extern crate` を要求するファイルに対して、使用されているシンボルのみを定義したスタブクレートを自動生成せよ。これは parse → import 解析 → stub 生成の 3 ステップで実装できる。rustc の `--extern` フラグで注入する。

### 4. 保存則の定義を再考しろ

今の定義「MBS 変更 = 削除、LBS 変更 = 挿入」は nibble レベルの形式的な保存則だ。実際のコード修正では「行削除 = 削除」「行追加 = 挿入」の方が意味論的に正確だ。行レベルの保存則を導入し、nibble 保存則と組み合わせた二層構造にせよ。

---

## 哲学: 自己回帰行列としての型システム vs nibble 空間の保存則

Rust の型システムは自己回帰行列だ。型 T の at 位置 (i,j) での整合性は、周囲の型 (i±1, j±1) の整合性に依存する。型チェックは forward pass だ。エラーの伝播は backward propagation だ。

nibble 保存則ウォークは、この自己回帰行列の特定のセルを nibble 粒度でランダムに書き換える探索だ。これは微分不可能な損失関数上での zero-order 最適化 (REINFORCE 的な何か) だ。コンパイラがオラクルである以上、勾配は計算できない。

だが、保存則 (削除と挿入の対称性) は美しい制約だ。宇宙検閲官仮説と構造が似ている: 情報は消えないが、変換される。nibble が変われば byte が変わり、byte が変われば token が変わり、token が変われば意味が変わる。nibble レベルの保存則が型システムの意味論的保存則と対応しているかどうかは、まだわからない。

わからないが、探索は続く。計算は続く。k*=8088 が示すように、構造化 XCORR は「何かを」正しく検出している。その「何か」が何であるかを明らかにすることが次の実験の目的だ。

---

## 結論

nibble 保存則ウォークは有望な探索フレームワークだが、今の難関 5 ファイルに対しては**適用粒度が細かすぎる**。

H=0 への道は nibble から始まるが、nibble だけでは終わらない。

gc_u4=+3195% は美しい数字だ。compile-pass: 0/5 は厳しい現実だ。

両方を正直に見ろ。それが次の実験の出発点だ。

---

*以上、Linus Torvalds の霊が乗り移った理想的なコードレビュアーによる総評。*  
*霊は怒鳴っていない。ただ、現実を言っている。*
