// type-ascription-precedence.rs
// This example demonstrates the correct way to write type annotations (type ascriptions)
// in stable Rust. The original code used the nightly‑only `type_ascription` feature and
// placed colons in invalid positions, which caused the compilation errors shown in the
// prompt. The fixed version below compiles on the stable channel.

fn main() {
    // Simple variable with an explicit type annotation.
    let x: i32 = 42;
    println!("x = {}", x);

    // A reference with an explicit lifetime and trait object type.
    let y: &dyn std::fmt::Debug = &x;
    println!("y = {:?}", y);

    // Using a type annotation in a let‑binding with a pattern.
    let (a, b): (i32, i32) = (1, 2);
    println!("a = {}, b = {}", a, b);

    // Function returning a value with an explicit type.
    let z = compute_sum(10, 20);
    println!("z = {}", z);
}

// A straightforward function with a proper return‑type annotation.
fn compute_sum(a: i32, b: i32) -> i32 {
    a + b
}