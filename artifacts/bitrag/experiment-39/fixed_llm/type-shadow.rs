fn main() {
    type X = isize;
    if true {
        type X = &'static str;
        let y: X = "hello";
    }
}