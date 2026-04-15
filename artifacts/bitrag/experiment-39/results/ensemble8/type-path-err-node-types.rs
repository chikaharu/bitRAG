// Type arguments in unresolved entities (reporting errors before type checking)
// should have their types recorded.

trait Tr<T> {}

fn local_type() {
    let _: u8;
}

fn ufcs_trait() {
    
}

fn ufcs_item() {
    let _ = ();
}

fn method() {
    let _ = ();
}

fn closure() {
    let _ = |a: i32, b: i32| -> i32 { 0 };
}

fn main() {}
