#[derive(Debug)]
struct S;

fn main() {
    let x = {
        println!("foo");
        42
    };
    let y = {};
    let z = {
        "hi"
    };
    let s = {
        S
    };
    println!("{}", x);
    println!("{:?}", y);
    println!("{:?}", z);
    println!("{:?}", s);
    let _: i32 = x;
    let _: () = y;
    let _: &str = z;
    let _: S = s;
}