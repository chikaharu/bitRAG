fn main() {
    let arr = &[1u8, 2, 3];
    let ref x = &arr[..];
    let ref mut x = &arr[..];
    match &arr[..] {
        ref x => {}
    }
    let _len = (&arr[..]).len();
}