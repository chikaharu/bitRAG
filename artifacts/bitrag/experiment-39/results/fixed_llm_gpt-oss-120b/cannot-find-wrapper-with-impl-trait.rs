pub trait A {
    fn add(&self, b: i32) -> i32;
}

struct Wrapper<T>(T);

struct Impl;

impl A for Impl {
    fn add(&self, b: i32) -> i32 {
        b
    }
}

fn addition() -> Wrapper<impl A> {
    Wrapper(Impl)
}

fn main() {
    let _res = addition();
}