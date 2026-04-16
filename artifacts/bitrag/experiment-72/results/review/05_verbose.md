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
