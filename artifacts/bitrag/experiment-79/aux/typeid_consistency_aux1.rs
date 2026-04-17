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

pub type I32Iterator = std::vec::IntoIter<i32>;
pub type U32Iterator = std::vec::IntoIter<u32>;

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
