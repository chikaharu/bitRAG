fn foo(value: i32) {
    println!("{}", value);
}

fn main() {
    // 正しい型注釈と初期化子を使用
    let x: i32 = -10;
    foo(x);
}