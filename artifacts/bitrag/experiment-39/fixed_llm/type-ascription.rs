fn main() {
    // Type ascription (`let x = 5: i32;`) is not available on stable Rust.
    // Use a regular type annotation instead.
    let x: i32 = 5;
    println!("{}", x);
}