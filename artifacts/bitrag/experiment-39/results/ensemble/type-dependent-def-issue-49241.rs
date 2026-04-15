fn main() {
    let v = vec![0];
    let l: usize = v.len();
    let s: Vec<u32> = v.into_iter().collect();
    let _ = (l, s);
}