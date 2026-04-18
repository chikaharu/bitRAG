use std::iter::FromIterator;
use std::vec::IntoIter;
use std::ops::Add;

struct Foo<T, U: FromIterator<T>>(T, U);
struct WellFormed<Z = Foo<i32, Vec<i32>>>(Z);

struct WellFormedNoBounds<Z:?Sized = Foo<i32, Vec<i32>>>(Z);

struct Bounds<T:Copy=i32>(T);

struct WhereClause<T=i32>(T) where T: Copy;

trait TraitBound<T:Copy=i32> {}

trait Super<T> { }
trait Base<T = i32>: Super<T> { }

trait ProjectionPred<T:Iterator<Item=u8> + Add<u8>> {}

fn main() { }