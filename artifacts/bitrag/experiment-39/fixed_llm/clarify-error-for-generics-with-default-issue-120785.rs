struct What<W = usize, X = Vec<W>>(W, X);

fn main() {
    let mut b: What<usize> = What(5, vec![1, 2, 3]);
    let c: What<usize, Vec<usize>> = What(1, vec![1]);
    b = c;

    let mut f: What<usize, Vec<String>> = What(1, vec![String::from("meow")]);
    let e: What<usize, Vec<usize>> = What(5, vec![1, 2, 3]);
    f = What(5, vec![String::from("meow")]);
}