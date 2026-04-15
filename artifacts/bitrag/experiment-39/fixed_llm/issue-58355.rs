use std::fmt::Display;

/// Returns a boxed trait object that implements `ToString`.
fn make_string() -> Box<dyn ToString> {
    Box::new(String::from("hello, world"))
}

fn main() {
    // Store a closure that returns a `Box<dyn ToString>`.
    let f: Box<dyn Fn() -> Box<dyn ToString>> = Box::new(make_string);

    // Call the closure and use the returned value.
    let s = f();
    println!("{}", s.to_string());
}