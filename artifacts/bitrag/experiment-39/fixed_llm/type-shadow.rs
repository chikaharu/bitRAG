fn main() {
    // 初期値は i32 型として定義
    let x = 5i32;

    // 同じ変数名で型をシャドウイングし、isize 型に変換
    let x: isize = x as isize;

    println!("x = {}", x);
}