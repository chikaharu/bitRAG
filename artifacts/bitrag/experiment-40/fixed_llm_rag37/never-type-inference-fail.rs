//! regression test for issue #2151

fn main() {
    let x: () = panic!();
    x.clone();
}