fn main() {
    // Explicitly specify the element type for the empty iterator
    let mut iter = std::iter::empty::<i32>();
    println!("{:?}", iter.next());
}