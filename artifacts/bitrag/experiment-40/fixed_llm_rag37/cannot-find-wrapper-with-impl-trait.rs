pub trait A {
    fn add(&self, b: i32) -> i32;
}

pub struct MyA;

impl A for MyA {
    fn add(&self, b: i32) -> i32 {
        b
    }
}

pub struct Wrapper<T>(pub T);

fn addition() -> Wrapper<impl A> {
    Wrapper(MyA)
}

fn main() {
    let _res = addition();
}