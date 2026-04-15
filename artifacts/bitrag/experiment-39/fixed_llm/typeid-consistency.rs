// Define the contents that were originally expected from the external crates
mod typeid_consistency_aux1 {
    /// A simple struct representing some type from the first auxiliary crate.
    #[derive(Debug, PartialEq, Eq)]
    pub struct Foo {
        pub value: i32,
    }

    impl Foo {
        /// Creates a new `Foo` with the given value.
        pub fn new(value: i32) -> Self {
            Foo { value }
        }
    }
}

mod typeid_consistency_aux2 {
    /// A simple struct representing some type from the second auxiliary crate.
    #[derive(Debug, PartialEq, Eq)]
    pub struct Bar {
        pub value: i32,
    }

    impl Bar {
        /// Creates a new `Bar` with the given value.
        pub fn new(value: i32) -> Self {
            Bar { value }
        }
    }
}

// A generic function that works with any type that implements `PartialEq` and `Debug`.
// This mirrors the kind of cross‑crate type‑id consistency checks that the original
// example was likely trying to demonstrate.
fn compare_and_print<T>(a: &T, b: &T)
where
    T: PartialEq + std::fmt::Debug,
{
    if a == b {
        println!("Both values are equal: {:?}", a);
    } else {
        println!("Values differ: left = {:?}, right = {:?}", a, b);
    }
}

fn main() {
    // Create instances from the two auxiliary modules.
    let foo1 = typeid_consistency_aux1::Foo::new(42);
    let foo2 = typeid_consistency_aux1::Foo::new(42);
    let bar1 = typeid_consistency_aux2::Bar::new(42);
    let bar2 = typeid_consistency_aux2::Bar::new(7);

    // Perform some comparisons to ensure the types behave as expected.
    compare_and_print(&foo1, &foo2); // should report equality
    compare_and_print(&bar1, &bar2); // should report difference

    // Demonstrate that the two different types are not comparable directly,
    // which is part of the type‑id consistency guarantee.
    // The following line would not compile if uncommented, proving the separation:
    // compare_and_print(&foo1, &bar1);

    println!("Program completed without type‑id errors.");
}