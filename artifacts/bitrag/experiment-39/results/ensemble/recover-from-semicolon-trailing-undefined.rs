fn main() {
    let x_str = {
        let x = 42;
        format!("{}", x)
    };
    println!("{}", x_str);
}