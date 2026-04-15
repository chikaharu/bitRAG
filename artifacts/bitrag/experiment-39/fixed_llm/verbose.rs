#[derive(Debug)]
struct Foo<T, U> {
    x: T,
    y: U,
}

fn make_foo() -> Foo<u32, i32> {
    Foo { x: 0u32, y: 0 }
}

fn main() {
    let f = make_foo();
    println!("{:?}", f);
}