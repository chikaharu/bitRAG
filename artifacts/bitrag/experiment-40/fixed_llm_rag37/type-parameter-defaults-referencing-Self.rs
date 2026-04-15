trait Foo<T = Self> {
    fn method(&self);
}

fn foo(x: &dyn Foo<u8>) {}

fn main() {}