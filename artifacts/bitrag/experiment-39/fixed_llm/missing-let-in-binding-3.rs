struct S {
    x: i32,
    y: i32,
}

fn main() {
    // 正しく `let` を付けて構造体のデストラクチャリングを行う
    let S { x, y } = S { x: 1, y: 2 };
    println!("x = {}, y = {}", x, y);
}