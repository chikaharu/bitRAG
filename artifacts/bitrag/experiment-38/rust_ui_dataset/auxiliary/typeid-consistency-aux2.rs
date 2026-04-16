#![crate_name = "typeid_consistency_aux2"]

extern crate typeid_consistency_aux1;

use std::any::TypeId;

pub struct A;
pub struct B;
pub struct C;
pub struct D;
pub struct E;

// aux1 と同じ型を共有するために re-export（TypeId が一致する）
pub use typeid_consistency_aux1::{F, G, H, I, I32Iterator, U32Iterator};

pub fn id_A() -> TypeId { TypeId::of::<A>() }
pub fn id_B() -> TypeId { TypeId::of::<B>() }
pub fn id_C() -> TypeId { TypeId::of::<C>() }
pub fn id_D() -> TypeId { TypeId::of::<D>() }
pub fn id_E() -> TypeId { TypeId::of::<E>() }
pub fn id_F() -> TypeId { TypeId::of::<F>() }
pub fn id_G() -> TypeId { TypeId::of::<G>() }
pub fn id_H() -> TypeId { TypeId::of::<H>() }
pub fn id_I() -> TypeId { TypeId::of::<I>() }
pub fn id_i32_iterator() -> TypeId { TypeId::of::<I32Iterator>() }
pub fn id_u32_iterator() -> TypeId { TypeId::of::<U32Iterator>() }
pub fn foo<T: 'static>() -> TypeId { TypeId::of::<T>() }
