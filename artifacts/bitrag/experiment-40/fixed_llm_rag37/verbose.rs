//@ revisions:verbose normal
//@ [verbose]compile-flags:--verbose
#![crate_type = "lib"]

struct Foo<T, U> { x: T, y: U }

fn bar() {
    let _: Foo<u32, i32> = Foo::<u32, i32> { x: 0, y: 0 };
}