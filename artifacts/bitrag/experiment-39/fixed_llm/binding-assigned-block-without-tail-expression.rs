fn main() {
    // Compute a value inside a block and return it.
    let value = {
        println!("Computing value...");
        // The last expression of the block is the value to return.
        42
    };

    // Print the computed value.
    println!("The computed value is {}", value);
}