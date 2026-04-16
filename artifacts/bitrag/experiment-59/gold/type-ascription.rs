#![allow(dead_code, unused_variables, unused_assignments)]

use std::mem;

const C1: u8 = 10;
const C2: [u8; 1] = [1];

struct S {
    a: u8
}

fn main() {
    assert_eq!(10 as i32, 10);
    assert_eq!(C2[0], 1);

    let s = S { a: 10 };
    let arr = &[1u8, 2, 3];

    let mut v = arr.iter().cloned().collect::<Vec<_>>();
    v.push(4);
    assert_eq!(v, [1, 2, 3, 4]);

    let a = 1;
    let b = a as u16;
    assert_eq!(v[a as usize], 2);
    assert_eq!(mem::size_of_val(&a), 1);
    assert_eq!(mem::size_of_val(&b), 2);
    assert_eq!(b, 1);

    let mut v = Vec::new();
    v = vec![1, 2, 3];
    assert_eq!(v, [1u8, 2, 3]);
}