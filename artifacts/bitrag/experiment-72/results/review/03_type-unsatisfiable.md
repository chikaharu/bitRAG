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
