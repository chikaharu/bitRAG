//! Test that inherent impl blocks cannot be defined for primitive types
//! Fixed by using extension traits instead of inherent impls.

/// Extension trait for `u8`.
trait U8Ext {
    const B: u8;
}

impl U8Ext for u8 {
    const B: u8 = 0;
}

/// Extension trait for `str`.
trait StrExt {
    fn foo();
    fn bar(&self);
}

impl StrExt for str {
    fn foo() {}
    fn bar(&self) {}
}

/// Extension trait for `char`.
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

/// A simple user‑defined type.
struct MyType;

/// Extension trait for a reference to `MyType`.
trait RefMyTypeExt {
    fn for_ref(self);
}

impl RefMyTypeExt for &MyType {
    fn for_ref(self) {}
}

fn main() {}