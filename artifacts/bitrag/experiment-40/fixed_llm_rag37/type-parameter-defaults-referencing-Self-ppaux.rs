trait MyAdd<Rhs = Self> {
    fn add(&self, other: &Rhs) -> Self;
}

impl MyAdd for i32 {
    fn add(&self, other: &i32) -> i32 {
        *self + *other
    }
}

fn main() {
    let x: i32 = 5;
    let y = x.add(&5);
    println!("{}", y);
}