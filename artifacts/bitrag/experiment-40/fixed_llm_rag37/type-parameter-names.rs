// Test that we print out the names of type parameters correctly in
// our error messages.
// related issue <https://github.com/rust-lang/rust/issues/2951>

fn foo<T>(x: T) -> T {
    x
}

fn bar<T>(x: T, y: T) {
    let mut xx = x;
    xx = y;
}

fn main() {}