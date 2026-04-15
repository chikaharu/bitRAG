pub trait A {
    fn add(&self, b: i32) -> i32;
}

struct Wrapper<T>(T);

impl<T: A> A for Wrapper<T> {
    fn add(&self, b: i32) -> i32 {
        self.0.add(b)
    }
}

fn addition() -> Wrapper<impl A> {
    Wrapper(ConcreteA)
}

struct ConcreteA;

impl A for ConcreteA {
    fn add(&self, b: i32) -> i32 {
        0 + b
    }
}

fn main() {
    let res = addition();
}