//@ run-rustfix
fn main() {
// Operator precedence of type ascription (fixed: type_ascription removed)
use std::ops::*;
struct S;
struct Z;

impl Add<Z> for S {
    type Output = S;
    fn add(self, _rhs: Z) -> S { panic!() }
}
impl Mul<Z> for S {
    type Output = S;
    fn mul(self, _rhs: Z) -> S { panic!() }
}
impl Neg for S {
    type Output = Z;
    fn neg(self) -> Z { panic!() }
}
impl Deref for S {
    type Target = Z;
    fn deref(&self) -> &Z { panic!() }
}

fn test1() {
    let _: &S = &S;
    let _: &S = &S;
    let _ = &S;
}

fn test2() {
    let _ = *S;
}

fn test3() {
    let _ = -S;
}

fn test4() {
    let _ = S + Z;
}

fn test5() {
    let _ = S * Z;
}

fn test6() {
    let _ = ();
}

fn test7() {
    let _ = ();
}

fn main() {}

    f();
}

fn f() {}
