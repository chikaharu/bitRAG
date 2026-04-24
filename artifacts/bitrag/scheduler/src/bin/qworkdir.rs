//! qworkdir — print the on-disk directory for a node (or for the wrapper).
//!
//! Usage:
//!   qworkdir              # print wrapper workdir (.tren-<uuid>/)
//!   qworkdir <bit_addr>   # print tree/<bit_addr>/

use std::path::PathBuf;
use tren::{find_workdir, node_dir};

fn main() {
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("/tmp"));
    let workdir = find_workdir(&cwd).unwrap_or_else(|| {
        eprintln!("qworkdir: no .tren-<uuid>/ found"); std::process::exit(1);
    });
    match std::env::args().nth(1) {
        Some(a) => println!("{}", node_dir(&workdir, &a).display()),
        None    => println!("{}", workdir.display()),
    }
}
