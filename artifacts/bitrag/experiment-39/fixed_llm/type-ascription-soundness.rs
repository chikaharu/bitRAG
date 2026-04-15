fn main() {
    // Three example byte arrays
    let a = [0u8, 1, 2];
    let b = [3u8, 4, 5];
    let c = [6u8, 7, 8];

    // Explicit slice conversions (no type‑ascription feature needed)
    let a_slice: &[u8] = &a;
    let b_slice: &[u8] = &b;
    let c_slice: &[u8] = &c;

    // Call a function that expects slices
    foo(a_slice, b_slice, c_slice);
}

// A simple function that works with byte slices
fn foo(x: &[u8], y: &[u8], z: &[u8]) {
    println!("x: {:?}, y: {:?}, z: {:?}", x, y, z);
}