use std::fmt;

struct S;

impl fmt::Display for S {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "S")
    }
}

fn main() {
    let x = {
        println!("foo");
        42
    };
    let y = {
        0
    };
    let z = {
        "hi"
    };
    let s = {
        S
    };
    println!("{}", x);
    println!("{}", y);
    println!("{}", z);
    println!("{}", s);
    let _: i32 = x;
    let _: i32 = y;
    let _: &str = z;
    let _: S = s;
}