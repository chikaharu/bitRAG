use std::ops::Add;

trait BrokenAdd: Copy + Add<Output = Self> {
    fn broken_add(&self, rhs: Self) -> Self {
        *self + rhs
    }
}

impl<T: Copy + Add<Output = T>> BrokenAdd for T {}

pub fn main() {
    let foo: u8 = 0;
    let x: u8 = foo.broken_add(5);
    println!("{}", x);
}