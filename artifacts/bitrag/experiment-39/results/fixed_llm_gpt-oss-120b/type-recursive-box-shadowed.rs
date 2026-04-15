struct Box<T> {
    t: T,
}

struct Foo {
    inner: std::boxed::Box<Foo>,
}

fn main() {}