// qwait: 指定ジョブの完了まで 300ms ポーリングで待機
//
// 使い方:
//   qwait <id1> [id2 ...]          ← 全ジョブ完了で exit 0
//   qwait --any <id1> [id2 ...]   ← いずれか1つ完了で exit 0
//
// SCHED_SOCKET 環境変数で接続先ソケットを上書き可能

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::thread;
use std::time::{Duration, Instant};

const DEFAULT_SOCKET_PATH: &str =
    "/home/runner/workspace/artifacts/bitrag/scheduler/scheduler.sock";
const POLL_MS: u64 = 300;

fn effective_socket_path() -> String {
    std::env::var("SCHED_SOCKET").unwrap_or_else(|_| DEFAULT_SOCKET_PATH.to_string())
}

fn fetch_status() -> Vec<(u64, String)> {
    let mut stream = match UnixStream::connect(effective_socket_path()) {
        Ok(s) => s,
        Err(_) => return vec![],
    };
    let _ = writeln!(stream, "STATUS");
    let reader = BufReader::new(stream);
    let mut jobs = Vec::new();
    for line in reader.lines() {
        let l = match line { Ok(l) => l, Err(_) => break };
        let t = l.trim();
        if t == "." || t.starts_with('(') { break; }
        let mut parts = t.splitn(3, "  ").filter(|s| !s.trim().is_empty());
        let id_s  = parts.next().unwrap_or("").trim().to_string();
        let state = parts.next().unwrap_or("").trim().to_string();
        if let Ok(id) = id_s.parse::<u64>() {
            jobs.push((id, state));
        }
    }
    jobs
}

fn is_finished(state: &str) -> bool {
    state.starts_with("DONE") || state.starts_with("FAILED")
}

/// DONE(0) 以外は失敗とみなす（DONE(N>0) / FAILED(...)）
fn is_failed_state(state: &str) -> bool {
    state.starts_with("FAILED") || (state.starts_with("DONE(") && state != "DONE(0)")
}

fn main() {
    let raw: Vec<String> = std::env::args().skip(1).collect();
    if raw.is_empty() {
        eprintln!("使い方: qwait [--any] <id1> [id2 ...]");
        eprintln!("  実験スクリプトでは qwait-mark の利用を推奨:");
        eprintln!("    qwait-mark <id1> [id2 ...] [marker_path]   (./processed に 1/-1 を追記)");
        std::process::exit(1);
    }

    let any_mode = raw[0] == "--any";
    let id_strs: Vec<&str> = if any_mode { raw[1..].iter().map(|s| s.as_str()).collect() }
                             else         { raw.iter().map(|s| s.as_str()).collect() };

    let target_ids: Vec<u64> = id_strs.iter()
        .filter_map(|s| s.parse().ok())
        .collect();

    if target_ids.is_empty() {
        eprintln!("エラー: 有効な JOB ID がありません");
        std::process::exit(1);
    }

    let mode_str = if any_mode { "--any" } else { "--all" };
    println!("[qwait] 待機中 {} {:?}  ({}ms ポーリング)", mode_str, target_ids, POLL_MS);

    let start = Instant::now();
    loop {
        let jobs = fetch_status();
        let mut done_count = 0;
        let mut any_failed = false;

        for &tid in &target_ids {
            if let Some((_, state)) = jobs.iter().find(|(id, _)| *id == tid) {
                if is_finished(state) {
                    done_count += 1;
                    if is_failed_state(state) { any_failed = true; }
                    print!("  JOB {:04}: {}", tid, state);
                } else {
                    print!("  JOB {:04}: {}", tid, state);
                }
            } else {
                print!("  JOB {:04}: (not found)", tid);
            }
        }
        let elapsed = start.elapsed().as_secs();
        println!("  [{:>4}s]", elapsed);

        let done = if any_mode { done_count >= 1 } else { done_count == target_ids.len() };
        if done {
            let status = if any_failed { 1 } else { 0 };
            println!("[qwait] 完了 ({}s)  exit={}", elapsed, status);
            std::process::exit(status);
        }

        thread::sleep(Duration::from_millis(POLL_MS));
    }
}
