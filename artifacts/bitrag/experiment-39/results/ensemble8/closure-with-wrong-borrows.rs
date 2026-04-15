struct S<'a>(&'a str);

type InnerFn = for<'a, 'b, 'c> fn(&'a str, &'b S<'c>);

fn f(inner: InnerFn) {}

fn inner_impl<'a, 'b, 'c>(_: &'a str, _: &'b S<'c>) {}

#[allow(unreachable_code)]
fn main() {
    let inner: InnerFn = inner_impl;
    f(inner);
}