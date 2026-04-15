use std::ops::Add;

trait BrokenAdd: Copy {
    fn broken_add<U>(self, rhs: U) -> Self
    where
        Self: Add<U, Output = Self>,
    {
        self + rhs
    }
}

impl<T: Copy> BrokenAdd for T {}

fn main() {
    let foo: u8 = 0;
    let x = foo.broken_add(5u8);
    println!("{}", x);
}