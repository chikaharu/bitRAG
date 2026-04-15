#![crate_type = "lib"]

pub trait ToString {
    fn to_string(&self) -> String;
}

pub fn foo(callback: impl Fn() -> String) {
    let mut x: Option<Box<dyn Fn() -> String>> = None;
    x = Some(Box::new(callback));
}

impl ToString for String {
    fn to_string(&self) -> String {
        self.clone()
    }
}