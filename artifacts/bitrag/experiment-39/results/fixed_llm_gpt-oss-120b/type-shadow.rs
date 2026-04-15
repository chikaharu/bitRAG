fn main() {
    type X = isize;
    type Y = X;
    if true {
        type X = &'static str;
        let y: X = "hello";
    }
}