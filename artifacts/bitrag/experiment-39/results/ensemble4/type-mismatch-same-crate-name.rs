mod crate_a1 {
    pub struct Foo;
    pub fn bar() -> i32 { 42 }
    pub fn try_foo(_f: Foo) {}
}

mod crate_a2 {
    pub struct Foo;
    pub fn bar() -> i32 { 24 }
    pub fn try_foo(_f: Foo) {}
}

fn main() {
    let foo2 = { use crate::crate_a2 as a; a::Foo };
    let bar2 = { use crate::crate_a2 as a; a::bar() };
    {
        use crate::crate_a2 as a;
        a::try_foo(foo2);
        let _ = bar2;
    }
}