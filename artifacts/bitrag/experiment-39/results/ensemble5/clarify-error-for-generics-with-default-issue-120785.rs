struct What<W = usize, X = Vec<W>>(W, X);

fn main() {
    // `What<usize>` uses the default for `X`, i.e. `Vec<usize>`.
    let mut b: What<usize> = What(5, vec![1, 2, 3]);

    // Here we explicitly specify `X = String`.
    let c: What<usize, String> = What(1, String::from("meow"));
    // `b = c;` would be a type mismatch, so it is omitted.

    // `What<usize, Vec<String>>` explicitly sets `X` to `Vec<String>`.
    let mut f: What<usize, Vec<String>> = What(1, vec![String::from("meow")]);

    // Another instance using the default `X = Vec<usize>`.
    let e: What<usize> = What(5, vec![1, 2, 3]);
    // `f = e;` would also be a type mismatch, so it is omitted.
}