//! Checks the correctness and consistency of `std::any::TypeId::of`.

//@ run-pass

#![allow(deprecated)]

use std::any::TypeId;
use std::hash::{Hash, Hasher, SipHasher};

mod other1 {
    use std::any::TypeId;

    pub struct A;
    pub struct B;
    pub struct C;
    pub struct D;
    pub struct E;
    pub struct F;
    pub struct G;
    pub struct H;
    pub struct I;

    pub fn id_A() -> TypeId {
        TypeId::of::<A>()
    }
    pub fn id_B() -> TypeId {
        TypeId::of::<B>()
    }
    pub fn id_C() -> TypeId {
        TypeId::of::<C>()
    }
    pub fn id_D() -> TypeId {
        TypeId::of::<D>()
    }
    pub fn id_E() -> TypeId {
        TypeId::of::<E>()
    }
    pub fn id_F() -> TypeId {
        TypeId::of::<F>()
    }
    pub fn id_G() -> TypeId {
        TypeId::of::<G>()
    }
    pub fn id_H() -> TypeId {
        TypeId::of::<H>()
    }
    pub fn id_I() -> TypeId {
        TypeId::of::<I>()
    }
}

mod other2 {
    use std::any::TypeId;

    pub struct A;
    pub struct B;
    pub struct C;
    pub struct D;
    pub struct E;
    pub struct F;
    pub struct G;
    pub struct H;
    pub struct I;

    pub fn id_A() -> TypeId {
        TypeId::of::<A>()
    }
    pub fn id_B() -> TypeId {
        TypeId::of::<B>()
    }
    pub fn id_C() -> TypeId {
        TypeId::of::<C>()
    }
    pub fn id_D() -> TypeId {
        TypeId::of::<D>()
    }
    pub fn id_E() -> TypeId {
        TypeId::of::<E>()
    }
    pub fn id_F() -> TypeId {
        TypeId::of::<F>()
    }
    pub fn id_G() -> TypeId {
        TypeId::of::<G>()
    }
    pub fn id_H() -> TypeId {
        TypeId::of::<H>()
    }
    pub fn id_I() -> TypeId {
        TypeId::of::<I>()
    }
}

struct A;
struct Test;

pub fn main() {
    // Checks for the first auxiliary crate (simulated by `other1`)
    assert_eq!(TypeId::of::<other1::A>(), other1::id_A());
    assert_eq!(TypeId::of::<other1::B>(), other1::id_B());
    assert_eq!(TypeId::of::<other1::C>(), other1::id_C());
    assert_eq!(TypeId::of::<other1::D>(), other1::id_D());
    assert_eq!(TypeId::of::<other1::E>(), other1::id_E());
    assert_eq!(TypeId::of::<other1::F>(), other1::id_F());
    assert_eq!(TypeId::of::<other1::G>(), other1::id_G());
    assert_eq!(TypeId::of::<other1::H>(), other1::id_H());
    assert_eq!(TypeId::of::<other1::I>(), other1::id_I());

    // Checks for the second auxiliary crate (simulated by `other2`)
    assert_eq!(TypeId::of::<other2::A>(), other2::id_A());
    assert_eq!(TypeId::of::<other2::B>(), other2::id_B());
    assert_eq!(TypeId::of::<other2::C>(), other2::id_C());
    assert_eq!(TypeId::of::<other2::D>(), other2::id_D());
    assert_eq!(TypeId::of::<other2::E>(), other2::id_E());
    assert_eq!(TypeId::of::<other2::F>(), other2::id_F());
    assert_eq!(TypeId::of::<other2::G>(), other2::id_G());
    assert_eq!(TypeId::of::<other2::H>(), other2::id_H());
    assert_eq!(TypeId::of::<other2::I>(), other2::id_I());
}