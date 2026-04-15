struct S<'a>(&'a str);

fn f(inner: for<'a, 'b, 'c> fn(&'a str, &'b S<'c>)) {}

#[allow(unreachable_code)]
fn main() {
    let inner: for<'a, 'b, 'c> fn(&'a str, &'b S<'c>) = unimplemented!();
    f(inner);
}