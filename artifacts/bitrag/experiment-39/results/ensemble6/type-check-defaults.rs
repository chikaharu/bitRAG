use std::iter::FromIterator;
use std::vec::IntoIter;
use std::ops::Add;

struct Foo<T, U: FromIterator<T>>(T, U);

struct WellFormed<Z = Foo<i32, Vec<i32>>>(Z);
struct WellFormedNoBounds<Z: ?Sized = Foo<i32, Vec<i32>>>(Z);

struct Bounds<T: Copy = u8>(T);

struct WhereClause<T = u8>(T)
where
    T: Copy;

trait TraitBound<T: Copy = u8> {}

trait Super<T: Copy> {}
trait Base<T = u8>: Super<T>
where
    T: Copy,
{
}

trait ProjectionPred<T: Iterator = IntoIter<u8>>
where
    T::Item: Add<u8>,
{
}

fn main() {}