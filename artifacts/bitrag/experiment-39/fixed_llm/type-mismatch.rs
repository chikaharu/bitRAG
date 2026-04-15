#[derive(Debug)]
struct Foo<T, B = ()> {
    value: T,
    extra: B,
}

#[derive(Debug)]
struct Bar;

fn use_foo(f: Foo<usize>) {
    println!("{:?}", f);
}

fn use_foo_bar(f: Foo<usize, Bar>) {
    println!("{:?}", f);
}

fn main() {
    // Correctly construct Foo<usize>
    let f1 = Foo {
        value: 42usize,
        extra: (),
    };
    use_foo(f1);

    // Correctly construct Foo<usize, Bar>
    let f2 = Foo {
        value: 7usize,
        extra: Bar,
    };
    use_foo_bar(f2);
}