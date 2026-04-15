fn main() {
    type X = isize;
    type Y = X;
    if true {
        type Z = &'static str;
        let y: Z = "hello";
    }
    let y: Y = 10;
}