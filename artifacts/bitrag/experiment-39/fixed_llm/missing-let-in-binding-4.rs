// missing-let-in-binding-4.rs
// Fixed version – the struct definition now has proper field identifiers.

struct Point {
    x: i32,
    y: i32,
}

fn main() {
    // Correctly create an instance of `Point`.
    let p = Point { x: 3, y: 4 };

    // Use the fields of the struct.
    println!("Point coordinates: ({}, {})", p.x, p.y);
}