trait MyAdd<Rhs = Self> {
    fn add(&self, other: &Rhs) -> Self
    where
        Self: Sized;
}

impl MyAdd for i32 {
    fn add(&self, other: &i32) -> i32 {
        *self + *other
    }
}

fn main() {
    let x: i32 = 5;
    let _y: &dyn MyAdd<i32> = &x;
}