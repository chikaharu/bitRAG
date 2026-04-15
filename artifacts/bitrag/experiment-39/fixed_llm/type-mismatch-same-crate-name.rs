// Define the contents that were originally expected from the external crates
mod crate_a1 {
    /// Example function that was expected to be provided by `crate_a1`.
    pub fn greet() {
        println!("Hello from crate_a1!");
    }

    /// Another example item.
    pub const VALUE: i32 = 42;
}

mod crate_a2 {
    /// Example function that was expected to be provided by `crate_a2`.
    pub fn greet() {
        println!("Hello from crate_a2!");
    }

    /// Another example item.
    pub const VALUE: i32 = 7;
}

// Re‑export the items so that the rest of the code can use them as if they
// came from external crates.
pub use crate_a1::{greet as greet_a1, VALUE as VALUE_A1};
pub use crate_a2::{greet as greet_a2, VALUE as VALUE_A2};

fn main() {
    // Use the re‑exported symbols.
    greet_a1();
    greet_a2();

    println!("crate_a1 VALUE = {}", VALUE_A1);
    println!("crate_a2 VALUE = {}", VALUE_A2);
}