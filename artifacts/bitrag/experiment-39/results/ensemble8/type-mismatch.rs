#![allow(non_camel_case_types)]

trait Qux {}
#[derive(Clone, Copy)]
struct A;
#[derive(Clone, Copy)]
struct B;
impl Qux for A {}
impl Qux for B {}

#[derive(Clone, Copy)]
struct Foo<T: Copy, U: Qux + Copy = A, V: Qux + Copy = B>(T, U, V);

#[derive(Clone, Copy)]
struct foo;
#[derive(Clone, Copy)]
struct bar;

fn want<T>(t: T) {}

fn have_usize(f: usize) {
    want(f); //~ ERROR mismatched types
    want(f); //~ ERROR mismatched types
    want(f); //~ ERROR mismatched types
    want(f); //~ ERROR mismatched types
    want(f); //~ ERROR mismatched types
    want(f); //~ ERROR mismatched types
    want(f); //~ ERROR mismatched types
    want(f); //~ ERROR mismatched types
}

fn have_foo(f: foo) {
    want(f); //~ ERROR mismatched types
    want(f); //~ ERROR mismatched types
    want(f); //~ ERROR mismatched types
    want(f); //~ ERROR mismatched types
    want(f); //~ ERROR mismatched types
    want(f); //~ ERROR mismatched types
    want(f); //~ ERROR mismatched types
    want(f); //~ ERROR mismatched types
}

fn have_foo_foo(f: Foo<foo>) {
    want(f); //~ ERROR mismatched types
    want(f); //~ ERROR mismatched types
    want(f); //~ ERROR mismatched types
    want(f); //~ ERROR mismatched types
    want(f); //~ ERROR mismatched types
    want(f); //~ ERROR mismatched types
    want(f); //~ ERROR mismatched types
    want(f); //~ ERROR mismatched types
    want(f); //~ ERROR mismatched types
    want(f); //~ ERROR mismatched types
}

fn have_foo_foo_b(f: Foo<foo, B>) {
    want(f); //~ ERROR mismatched types
    want(f); //~ ERROR mismatched types
    want(f); //~ ERROR mismatched types
    want(f); //~ ERROR mismatched types
    want(f); //~ ERROR mismatched types
    want(f); //~ ERROR mismatched types
    want(f); //~ ERROR mismatched types
    want(f); //~ ERROR mismatched types
    want(f); //~ ERROR mismatched types
    want(f); //~ ERROR mismatched types
}

fn have_foo_foo_b_a(f: Foo<foo, B, A>) {
    want(f); //~ ERROR mismatched types
    want(f); //~ ERROR mismatched types
    want(f); //~ ERROR mismatched types
    want(f); //~ ERROR mismatched types
    want(f); //~ ERROR mismatched types
    want(f); //~ ERROR mismatched types
    want(f); //~ ERROR mismatched types
    want(f); //~ ERROR mismatched types
    want(f); //~ ERROR mismatched types
    want(f); //~ ERROR mismatched types
    want(f); //~ ERROR mismatched types
}

fn main() {}
