fn foo<T>(x: T) -> T {
    x
}

fn bar<T>(x: T, y: T) {
    let mut xx = x;
    xx = y;
}

fn main() {}