fn compute(val: i32) -> i32 {
    // `val` is an integer, so we need to compare it to produce a boolean.
    // Here we treat any non‑zero value as `true`.
    if val != 0 {
        // Return an `i32` value when the condition is true.
        1
    } else {
        // Return an `i32` value when the condition is false.
        0
    }
}

fn main() {
    let a: i32 = 5;
    let result = compute(a);
    println!("Result: {}", result);
}