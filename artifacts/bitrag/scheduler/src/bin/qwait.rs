//! qwait — wait until specified node(s) finish, via UDP subscription
//! (with file-poll fallback).
//!
//! Usage:
//!   qwait <addr> [<addr>...]
//!   qwait --any <addr> [<addr>...]
//!
//! Exit codes:
//!   0 — all (or any, with --any) target nodes ended in DONE(0)
//!   1 — at least one target ended in DONE(N>0) or FAILED

use std::collections::HashSet;
use std::net::UdpSocket;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use tren::{find_workdir, read_port, read_state, NodeState};

fn main() {
    let raw: Vec<String> = std::env::args().skip(1).collect();
    if raw.is_empty() {
        eprintln!("usage: qwait [--any] <addr> [<addr>...]");
        std::process::exit(2);
    }
    let any_mode = raw[0] == "--any";
    let targets: Vec<String> = if any_mode { raw[1..].to_vec() } else { raw.clone() };
    if targets.is_empty() { eprintln!("qwait: no targets"); std::process::exit(2); }

    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("/tmp"));
    let workdir = match find_workdir(&cwd) {
        Some(p) => p,
        None    => { eprintln!("qwait: no .tren-<uuid>/ found"); std::process::exit(1); }
    };
    let port = match read_port(&workdir) {
        Ok(p)  => p,
        Err(e) => { eprintln!("qwait: read port: {}", e); std::process::exit(1); }
    };

    // Bind our own UDP port and subscribe.
    let sock = match UdpSocket::bind("127.0.0.1:0") {
        Ok(s)  => s,
        Err(e) => { eprintln!("qwait: bind: {}", e); std::process::exit(1); }
    };
    sock.set_read_timeout(Some(Duration::from_millis(500))).ok();
    let my_port = sock.local_addr().unwrap().port();
    for t in &targets {
        let req = format!("SUB {} {}\n", t, my_port);
        let _ = sock.send_to(req.as_bytes(), ("127.0.0.1", port));
    }

    let start = Instant::now();
    let mut done: HashSet<String> = HashSet::new();
    let mut failed_any = false;

    // Initial state poll (covers nodes that already finished).
    for t in &targets {
        let s = read_state(&workdir, t);
        if s.is_finished() {
            done.insert(t.clone());
            if !s.is_success() { failed_any = true; }
        }
    }

    let mut buf = vec![0u8; 8 * 1024];
    let condition_met = |done: &HashSet<String>| {
        if any_mode { !done.is_empty() } else { done.len() == targets.len() }
    };

    while !condition_met(&done) {
        match sock.recv_from(&mut buf) {
            Ok((n, _)) => {
                let msg = String::from_utf8_lossy(&buf[..n]).into_owned();
                for line in msg.lines() {
                    if let Some(rest) = line.strip_prefix("STATE ") {
                        let mut it = rest.splitn(2, ' ');
                        let addr  = it.next().unwrap_or("").to_string();
                        let state_s = it.next().unwrap_or("");
                        if !targets.contains(&addr) { continue; }
                        let s = NodeState::parse(state_s);
                        if s.is_finished() {
                            done.insert(addr);
                            if !s.is_success() { failed_any = true; }
                        }
                    }
                }
            }
            Err(_) => {
                // Timeout — re-poll filesystem in case we missed events.
                for t in &targets {
                    if done.contains(t) { continue; }
                    let s = read_state(&workdir, t);
                    if s.is_finished() {
                        done.insert(t.clone());
                        if !s.is_success() { failed_any = true; }
                    }
                }
            }
        }
        // Periodic progress line.
        let elapsed = start.elapsed().as_secs();
        if elapsed > 0 && elapsed % 10 == 0 {
            eprintln!("[qwait] {}/{} done at {}s", done.len(), targets.len(), elapsed);
        }
    }

    let _ = sock.send_to(format!("UNSUB {}\n", my_port).as_bytes(),
                         ("127.0.0.1", port));

    let exit = if failed_any { 1 } else { 0 };
    eprintln!("[qwait] complete in {}s  exit={}", start.elapsed().as_secs(), exit);
    std::process::exit(exit);
}
