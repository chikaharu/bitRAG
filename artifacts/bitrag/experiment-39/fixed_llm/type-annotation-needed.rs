fn foo(s: impl Into<String>) {
    // Convert the argument into a `String`.
    let _s: String = s.into();
    // (ここに必要な処理を追加できます)
}

fn main() {
    // `&str` から `String` への変換は `Into<String>` が実装されているので問題なく呼び出せます。
    foo("hello");

    // 直接 `String` を渡すこともできます。
    foo(String::from("world"));
}