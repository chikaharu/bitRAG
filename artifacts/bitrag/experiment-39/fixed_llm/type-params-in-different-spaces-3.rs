// type-params-in-different-spaces-3.rs

/// A simple trait that returns `Self` from a method.
trait Foo<X> {
    fn foo(&self) -> Self;
}

/// Implement the trait for any type `X` that implements `Copy`.
impl<X> Foo<X> for X
where
    X: Copy,
{
    fn foo(&self) -> Self {
        *self
    }
}

fn main() {
    let value: i32 = 42;
    let cloned = value.foo();
    println!("{}", cloned);
}