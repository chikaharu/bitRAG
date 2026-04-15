fn foo<T: Into<String>>(x: i32) {}

fn main() {
    foo::<String>(42);
}