struct Nonexistent<T, U>(T, U);

struct NonExistent;

impl NonExistent {
    pub fn nonexistent_fn() {}
}

trait Tr<T> {
    fn nonexistent() {}
}

impl Tr<u8> for u8 {}

fn local_type() {
    let _: Nonexistent<u8, u16> = Nonexistent(0u8, 0u16);
}

fn ufcs_trait() {
    <u8 as Tr<u8>>::nonexistent();
}

fn ufcs_item() {
    NonExistent::nonexistent_fn();
}

fn method() {
    let nonexistent = 0u8;
    let _ = nonexistent.to_string();
}

fn closure() {
    let _ = |a: i32, b: i32| -> i32 { 0 };
}

fn main() {}