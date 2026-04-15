use std::fmt::Debug;

/// A simple struct that holds a reference to a string slice.
struct S<'a> {
    value: &'a str,
}

/// Calls the provided function `func` with a string slice and a reference to an `S`.
///
/// The function `func` must be generic over three lifetimes:
/// - `'a` for the first `&str` argument,
/// - `'b` for the reference to `S`,
/// - `'c` for the lifetime inside `S`.
fn apply<F>(func: F)
where
    F: for<'a, 'b, 'c> Fn(&'a str, &'b S<'c>),
{
    // Example data to pass to the function.
    let outer = "outer string";
    let inner = S { value: "inner string" };

    // Call the generic function with the example data.
    func(outer, &inner);
}

fn main() {
    // Pass a closure that works for any lifetimes matching the required signature.
    apply(|outer_str, s_ref| {
        // The closure can safely use the lifetimes because it doesn't capture
        // any references that would restrict them.
        println!("outer: {}, inner: {}", outer_str, s_ref.value);
    });
}