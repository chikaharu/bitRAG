struct MyType;

trait U8Ext {
    const B: u8;
}
impl U8Ext for u8 {
    const B: u8 = 0;
}

trait StrExt {
    fn foo();
    fn bar(&self);
}
impl StrExt for &str {
    fn foo() {}
    fn bar(&self) {}
}

trait CharExt {
    const B: u8;
    const C: u8;
    fn foo();
    fn bar(self);
}
impl CharExt for char {
    const B: u8 = 0;
    const C: u8 = 0;
    fn foo() {}
    fn bar(self) {}
}

trait MyTypeRefExt {
    fn for_ref(self);
}
impl MyTypeRefExt for &MyType {
    fn for_ref(self) {}
}

fn main() {}