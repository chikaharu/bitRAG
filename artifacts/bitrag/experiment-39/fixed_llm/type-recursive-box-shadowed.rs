use std::rc::Rc;

/// A recursively defined type that holds an integer value and optionally
/// points to the next `Foo`. The recursive field is boxed to give it a
/// known size at compile time.
#[derive(Debug)]
struct Foo {
    /// The integer stored in this node.
    value: i32,
    /// Optional next node in the list. `Box` provides the required indirection.
    next: Option<Box<Foo>>,
}

fn main() {
    // Build a simple linked list: 1 -> 2 -> 3
    let list = Foo {
        value: 1,
        next: Some(Box::new(Foo {
            value: 2,
            next: Some(Box::new(Foo {
                value: 3,
                next: None,
            })),
        })),
    };

    // Print the structure to verify it works.
    println!("{:#?}", list);
}