trait Foo<T = Self> {
    fn method(&self);
}

fn foo<T>(x: &dyn Foo<T>) { }

fn main() { }