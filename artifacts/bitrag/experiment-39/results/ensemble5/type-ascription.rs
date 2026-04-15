//@ run-pass

#![allow(dead_code, unused_variables, unused_assignments)]

use std::mem;

const C1: u8 = 10u8;
const C2: [u8; 1] = [1];

struct S {
    a: u8,
}

fn main() {
    assert_eq!(C1 as i32, 10);
    assert_eq!(C2[0], 1);

    let s = S { a: 10u8 };
    let arr = &[1u8, 2, 3];

    let mut v: Vec<_> = arr.iter().cloned().collect();
    v.push(4);
    assert_eq!(v, [1, 2, 3, 4]);

    let a: u8 = 1;
    let b: u16 = a.into();
    assert_eq!(v[a as usize], 2);
    assert_eq!(mem::size_of_val(&a), 1);
    assert_eq!(mem::size_of_val(&b), 2);
    assert_eq!(b, 1u16);

    let mut v: Vec<u8> = Vec::new();
    v = vec![1, 2, 3];
    assert_eq!(v, [1u8, 2, 3]);
}