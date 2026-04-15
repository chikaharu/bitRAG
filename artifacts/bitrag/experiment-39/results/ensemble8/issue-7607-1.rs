struct Foo {
    x: isize
}

impl Foo { //~ ERROR cannot find type `Fo` in this scope
    fn foo() {}
}

fn main() {}
