struct S;
fn main() {
    let x = {
        println!("foo");
        42
    };
    let y = { 0 };
    let z = {
        "hi";
        1
    };
    let s = {
        let _ = S;
        2
    };
    println!("{}", x);
    println!("{}", y);
    println!("{}", z);
    println!("{}", s);
    let _: i32 = x;
    let _: i32 = y;
    let _: i32 = z;
    let _: i32 = s;
}