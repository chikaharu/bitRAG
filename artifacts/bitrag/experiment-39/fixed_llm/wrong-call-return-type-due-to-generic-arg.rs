fn combine(a: u16, b: u32) -> bool {
    a as u32 == b
}

fn compute(flag: bool, val: u8) -> u16 {
    if flag { val as u16 } else { 0 }
}

fn main() {
    let a: u16 = 42;
    let b: u32 = 42;
    let flag = combine(a, b);
    let result = compute(flag, 7);
    println!("Result: {}", result);
}