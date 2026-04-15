macro_rules! x {
    ($fmt:expr, $arg:expr) => {
        // The macro does nothing useful here; it just evaluates the format expression.
        let _ = format!($fmt, $arg);
    };
}

fn main() {
    let x_str = {
        // Use the macro (now correctly invoked with `!`) and then provide a value for the block.
        x!("{}" , "x");
        "result"
    };
    println!("{}", x_str);
}