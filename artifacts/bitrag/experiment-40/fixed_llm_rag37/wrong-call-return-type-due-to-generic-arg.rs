fn function<T>(x: T, y: bool) -> T {
    x
}

struct S {}

impl S {
    fn method<T>(&self, x: T) -> T {
        x
    }
}

fn wrong_arg_type(x: u32) -> u32 {
    x
}

fn main() {
    // Should not trigger.
    let x = wrong_arg_type(0u32);
    let x: u16 = function(0u16, true);

    // Should trigger exactly once for the first argument.
    let x: u32 = function(0u32, true);

    // Should trigger.
    let x: u32 = function(0u32, true);
    let x: u32 = (S {}).method(0u32);
    function(0u32, true);
}