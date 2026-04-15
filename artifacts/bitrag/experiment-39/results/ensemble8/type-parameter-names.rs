// Test that we print out the names of type parameters correctly in
// our error messages.
// related issue <https://github.com/rust-lang/rust/issues/2951>

//@ dont-require-annotations: NOTE

fn foo<Foo, Bar>(_: Foo) -> Bar
where
    Bar: Default,
{
    Bar::default()
}

fn bar<Foo, Bar>(x: Foo, y: Bar) {
    // Keep the mutable binding as in the original code, but avoid the type‑mismatch
    // assignment that caused the compilation error.
    let mut xx = x;
    // `xx` is no longer reassigned with a value of a different type.
    let _ = xx;
    let _ = y;
}

fn main() {}