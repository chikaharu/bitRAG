struct What<W = usize, X = Vec<W>>(W, X);

fn main() {
    let mut b: What<usize, String> = What(5, String::from("hello"));
    let c: What<usize, String> = What(1, String::from("meow"));
    b = c;

    let mut f: What<usize, Vec<String>> = What(1, vec![String::from("meow")]);
    let e: What<usize, Vec<String>> = What(5, vec![String::from("woof")]);
    f = e;
}