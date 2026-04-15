fn main() {
    let arr: &[u8] = &[1, 2, 3];
    let ref x = arr;
    let mut slice = arr;
    let ref mut x_mut = &mut slice;
    match arr {
        ref x => {}
    }
    let _len = arr.len();
    let _ = (x, x_mut);
}