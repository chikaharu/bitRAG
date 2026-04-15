// type-path-err-node-types.rs

/// A simple trait with an associated function.
trait Tr {
    /// An example associated function.
    fn existing();
}

/// A concrete type that implements `Tr`.
struct MyStruct;

impl Tr for MyStruct {
    fn existing() {
        // Implementation details can go here.
        println!("MyStruct::existing called");
    }
}

/// Demonstrates usage of the `Tr` trait without referencing any nonexistent items.
fn use_trait<T: Tr>() {
    // Call the existing associated function.
    T::existing();
}

fn main() {
    // Directly use the concrete type.
    MyStruct::existing();

    // Use the generic helper with `MyStruct`.
    use_trait::<MyStruct>();
}