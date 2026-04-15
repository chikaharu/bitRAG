fn loop_ending() -> i32 {
    loop {
        if false { break 42; } //~ ERROR mismatched types
        return 42;
    }
}

fn main() {}
