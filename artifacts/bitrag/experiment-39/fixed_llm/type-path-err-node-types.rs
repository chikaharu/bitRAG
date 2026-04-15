trait Tr<T> {}

fn local_type() {
    let _: ();
}

fn ufcs_trait() {
    let _ = 0;
}

fn ufcs_item() {
    let _ = 0;
}

fn method() {
    let _ = 0;
}

fn closure() {
    let _ = |a: u8, b: u8| -> u8 { 0 };
}

fn main() {}