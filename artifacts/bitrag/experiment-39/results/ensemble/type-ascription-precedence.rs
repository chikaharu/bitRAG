use std::ops::*;

struct S;
struct Z;

impl Add<Z> for S {
    type Output = S;
    fn add(self, _rhs: Z) -> S {
        panic!()
    }
}
impl Mul<Z> for S {
    type Output = S;
    fn mul(self, _rhs: Z) -> S {
        panic!()
    }
}
impl Neg for S {
    type Output = Z;
    fn neg(self) -> Z {
        panic!()
    }
}
impl Deref for S {
    type Target = Z;
    fn deref(&self) -> &Z {
        panic!()
    }
}

fn test1() {
    // placeholder for original test
}
fn test2() {
    // placeholder for original test
}
fn test3() {
    // placeholder for original test
}
fn test4() {
    // placeholder for original test
}
fn test5() {
    // placeholder for original test
}
fn test6() {
    // placeholder for original test
}
fn test7() {
    // placeholder for original test
}

fn main() {}