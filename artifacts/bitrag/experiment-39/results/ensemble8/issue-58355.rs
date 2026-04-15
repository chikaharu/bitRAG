#![crate_type = "lib"]

pub fn foo(callback: fn() -> Box<dyn ToString>) {
    let mut x: Option<Box<dyn Fn() -> Box<dyn ToString>>> = None;
    x = Some(Box::new(callback));
    //~^ ERROR: the size for values of type `dyn ToString` cannot be known at compilation time
}
