extern crate typeid_consistency_aux1;
use typeid_consistency_aux1 as _aux1;
use std::any::TypeId;

pub struct A;
pub struct B;
pub struct C;
pub struct D;
pub struct E;

// F/G/H/I は aux1 の型を再エクスポート → クロスcrate TypeId 一致保証
pub use _aux1::F;
pub use _aux1::G;
pub use _aux1::H;
pub use _aux1::I;

// Iterator 型も aux1 と同一
pub type I32Iterator = _aux1::I32Iterator;
pub type U32Iterator = _aux1::U32Iterator;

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
