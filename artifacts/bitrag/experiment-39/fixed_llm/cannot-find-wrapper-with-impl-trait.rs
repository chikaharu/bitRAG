pub trait A {
    fn add(&self, b: i32) -> i32;
}

impl A for i32 {
    fn add(&self, b: i32) -> i32 {
        self + b
    }
}

struct Wrapper<T>(T);

fn addition() -> Wrapper<impl A> {
    Wrapper(1i32)
}

fn main() {
    let _res = addition();
}