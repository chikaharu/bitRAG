use std::fmt::Debug;

/// A simple trait that adds two values of the same type and returns the result.
///
/// The trait is deliberately kept object‑unsafe (it returns `Self`) because we
/// only need it in generic contexts, not as a trait object.
trait MyAdd<Rhs> {
    fn add(self, rhs: Rhs) -> Self;
}

/// Implement `MyAdd` for `i32`.
impl MyAdd<i32> for i32 {
    fn add(self, rhs: i32) -> i32 {
        self + rhs
    }
}

/// Generic helper that works for any type implementing `MyAdd`.
fn add_generic<T>(a: T, b: T) -> T
where
    T: MyAdd<T>,
{
    a.add(b)
}

fn main() {
    let x: i32 = 5;
    let y: i32 = 10;

    let result = add_generic(x, y);
    println!("{x} + {y} = {result}");
}