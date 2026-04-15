fn main() {
    type X = isize;
    type Y = X;
    if true {
        type X = &'static str;
        // `Y` is still an alias for the outer `X` (i.e., `isize`), so we assign an `isize` value.
        let y: Y = 0;
        // The inner `X` can be used for a string literal if needed.
        let _s: X = "hello";
    }
}