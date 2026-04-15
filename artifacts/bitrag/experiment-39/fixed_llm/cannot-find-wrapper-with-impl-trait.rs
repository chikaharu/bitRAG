use std::fmt::Debug;

pub struct Wrapper<T> {
    pub inner: T,
}

impl<T> Wrapper<T> {
    pub fn new(inner: T) -> Self {
        Self { inner }
    }
}

fn use_wrapper() {
    let w = Wrapper::new(5);
    println!("Wrapper contains: {:?}", w.inner);
}

fn main() {
    use_wrapper();
}