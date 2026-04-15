struct Foo {
    a: i32,
}

fn create_foo() -> Foo {
    // Return a proper instance of `Foo` instead of the struct constructor itself.
    Foo { a: 0 }
}

fn main() {
    let foo = create_foo();
    println!("{}", foo.a);
}