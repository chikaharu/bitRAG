#![allow(non_camel_case_types)]

trait Qux {}
struct A;
struct B;
impl Qux for A {}
impl Qux for B {}

struct Foo<T, U: Qux = A, V: Qux = B>(T, U, V);

struct foo;
struct bar;

fn want<T>(t: T) {}

fn have_usize(f: usize) {
    want::<usize>(f);
}

fn have_foo(f: foo) {
    want::<foo>(f);
}

fn have_foo_foo(f: Foo<foo>) {
    want::<Foo<foo>>(f);
}