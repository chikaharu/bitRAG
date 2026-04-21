//! Integration tests for `qrun --parallel --per-block-marker`.
//!
//! These tests stand up:
//!   * a mock scheduler daemon listening on a Unix socket (responding to
//!     SUBMIT and STATUS requests), and
//!   * a mock `qwait` binary (a tiny shell script with a configurable exit code).
//!
//! Then they invoke the real `qrun` binary (built by Cargo) and assert that the
//! per-block marker files (`processed.0`, `processed.1`, ...) are written with
//! the expected `1\n` / `-1\n` payload depending on whether each mock job's
//! status was `DONE` or `FAILED`.

use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

static SEQ: AtomicUsize = AtomicUsize::new(0);

fn unique_tmpdir(prefix: &str) -> PathBuf {
    let n = SEQ.fetch_add(1, Ordering::SeqCst);
    let nanos = Instant::now().elapsed().as_nanos();
    let p = std::env::temp_dir().join(format!(
        "qrun-it-{}-{}-{}-{}",
        prefix,
        std::process::id(),
        n,
        nanos
    ));
    std::fs::create_dir_all(&p).unwrap();
    p
}

fn write_mock_qwait(dir: &Path, exit_code: i32) -> PathBuf {
    let p = dir.join("qwait");
    std::fs::write(&p, format!("#!/bin/sh\nexit {}\n", exit_code)).unwrap();
    let mut perms = std::fs::metadata(&p).unwrap().permissions();
    perms.set_mode(0o755);
    std::fs::set_permissions(&p, perms).unwrap();
    p
}

/// Spawns a tiny mock scheduler daemon that:
///   * answers `SUBMIT ...` with `OK <id>` (ids start at 1)
///   * answers `STATUS` with one line per submitted job (`<id>  <state>  cmd`)
///     followed by a single `.` terminator line.
///
/// The state for the N-th SUBMIT is taken from `statuses[N]` (or "DONE" if
/// out of range).
fn spawn_mock_daemon(socket_path: &Path, statuses: Vec<String>) {
    let listener = UnixListener::bind(socket_path).expect("bind unix socket");
    let next_id = Arc::new(Mutex::new(1u64));
    let jobs: Arc<Mutex<Vec<(u64, String)>>> = Arc::new(Mutex::new(Vec::new()));
    let assigned = Arc::new(Mutex::new(0usize));
    let statuses = Arc::new(statuses);

    thread::spawn(move || {
        for stream in listener.incoming() {
            let stream = match stream {
                Ok(s) => s,
                Err(_) => continue,
            };
            let next_id = Arc::clone(&next_id);
            let jobs = Arc::clone(&jobs);
            let assigned = Arc::clone(&assigned);
            let statuses = Arc::clone(&statuses);
            thread::spawn(move || {
                let read_stream = match stream.try_clone() {
                    Ok(s) => s,
                    Err(_) => return,
                };
                let mut writer = stream;
                let mut reader = BufReader::new(read_stream);
                let mut line = String::new();
                if reader.read_line(&mut line).is_err() {
                    return;
                }
                let trimmed = line.trim();
                if trimmed.starts_with("SUBMIT") {
                    let id = {
                        let mut id_lock = next_id.lock().unwrap();
                        let id = *id_lock;
                        *id_lock += 1;
                        id
                    };
                    let state = {
                        let mut a = assigned.lock().unwrap();
                        let idx = *a;
                        *a += 1;
                        statuses
                            .get(idx)
                            .cloned()
                            .unwrap_or_else(|| "DONE".to_string())
                    };
                    jobs.lock().unwrap().push((id, state));
                    let _ = writeln!(writer, "OK {}", id);
                } else if trimmed == "STATUS" {
                    let snapshot = jobs.lock().unwrap().clone();
                    for (id, state) in snapshot.iter() {
                        let _ = writeln!(writer, "{}  {}  cmd", id, state);
                    }
                    let _ = writeln!(writer, ".");
                }
            });
        }
    });
}

fn wait_for_socket(socket: &Path) {
    for _ in 0..100 {
        if socket.exists() {
            return;
        }
        thread::sleep(Duration::from_millis(20));
    }
    panic!("mock daemon socket never appeared at {}", socket.display());
}

fn run_qrun_parallel_two(socket: &Path, qwait: &Path, marker: &Path) -> std::process::Output {
    let qrun = env!("CARGO_BIN_EXE_qrun");
    Command::new(qrun)
        .env("SCHED_SOCKET", socket)
        .env("QRUN_QWAIT_BIN", qwait)
        .args([
            "--parallel",
            "--per-block-marker",
            "--marker",
            marker.to_str().unwrap(),
            "true",
            ":::",
            "true",
        ])
        .output()
        .expect("failed to spawn qrun")
}

#[test]
fn per_block_marker_records_success_for_each_job() {
    let tmp = unique_tmpdir("ok");
    let socket = tmp.join("sched.sock");
    let qwait = write_mock_qwait(&tmp, 0);
    let marker = tmp.join("processed");

    spawn_mock_daemon(&socket, vec!["DONE".into(), "DONE".into()]);
    wait_for_socket(&socket);

    let out = run_qrun_parallel_two(&socket, &qwait, &marker);
    assert!(
        out.status.success(),
        "qrun should succeed when all jobs DONE; stderr=\n{}",
        String::from_utf8_lossy(&out.stderr)
    );

    let p0 = std::fs::read_to_string(marker.with_extension("0"))
        .expect("processed.0 should exist");
    let p1 = std::fs::read_to_string(marker.with_extension("1"))
        .expect("processed.1 should exist");
    assert_eq!(p0, "1\n", "processed.0 should record success");
    assert_eq!(p1, "1\n", "processed.1 should record success");
}

#[test]
fn per_block_marker_records_failure_for_failed_job() {
    let tmp = unique_tmpdir("fail");
    let socket = tmp.join("sched.sock");
    // qwait still exits 0 (the scheduler considers all jobs "finished") --
    // per-job success/failure is derived from the daemon's STATUS reply.
    let qwait = write_mock_qwait(&tmp, 0);
    let marker = tmp.join("processed");

    spawn_mock_daemon(&socket, vec!["FAILED".into(), "DONE".into()]);
    wait_for_socket(&socket);

    let out = run_qrun_parallel_two(&socket, &qwait, &marker);
    // qrun exits non-zero when any job FAILED; that is expected here. We only
    // care about the per-block marker contents.
    assert!(
        !out.status.success(),
        "qrun should report non-zero exit when a job FAILED; stderr=\n{}",
        String::from_utf8_lossy(&out.stderr)
    );

    let p0 = std::fs::read_to_string(marker.with_extension("0"))
        .expect("processed.0 should exist");
    let p1 = std::fs::read_to_string(marker.with_extension("1"))
        .expect("processed.1 should exist");
    assert_eq!(p0, "-1\n", "processed.0 should record failure");
    assert_eq!(p1, "1\n", "processed.1 should record success");
}

/// Running `qrun --parallel --per-block-marker` twice against the same marker
/// path must *append* a second line to each per-block file rather than
/// overwriting it. The per-block files are opened with `OpenOptions::append`
/// (see qrun.rs around the `per_block_marker` write logic), so a second
/// invocation that processes the same two blocks should leave processed.0 and
/// processed.1 each containing two `1\n` lines.
///
/// This guards against an accidental switch to truncating-write semantics,
/// which would silently lose history of prior runs and break downstream tools
/// that aggregate per-block markers across multiple qrun invocations.
#[test]
fn per_block_marker_appends_across_repeated_runs() {
    let tmp = unique_tmpdir("append");
    let socket = tmp.join("sched.sock");
    let qwait = write_mock_qwait(&tmp, 0);
    let marker = tmp.join("processed");

    // Provide enough DONE statuses for both runs (2 blocks × 2 runs = 4).
    spawn_mock_daemon(
        &socket,
        vec!["DONE".into(), "DONE".into(), "DONE".into(), "DONE".into()],
    );
    wait_for_socket(&socket);

    // First run.
    let out1 = run_qrun_parallel_two(&socket, &qwait, &marker);
    assert!(
        out1.status.success(),
        "first qrun run should succeed; stderr=\n{}",
        String::from_utf8_lossy(&out1.stderr)
    );

    // Second run against the same marker path.
    let out2 = run_qrun_parallel_two(&socket, &qwait, &marker);
    assert!(
        out2.status.success(),
        "second qrun run should succeed; stderr=\n{}",
        String::from_utf8_lossy(&out2.stderr)
    );

    let p0 = std::fs::read_to_string(marker.with_extension("0"))
        .expect("processed.0 should exist");
    let p1 = std::fs::read_to_string(marker.with_extension("1"))
        .expect("processed.1 should exist");
    // Append semantics: second run adds a second "1\n" line to each per-block
    // file rather than truncating the first run's result.
    assert_eq!(
        p0, "1\n1\n",
        "processed.0 should contain one line per run (append semantics)"
    );
    assert_eq!(
        p1, "1\n1\n",
        "processed.1 should contain one line per run (append semantics)"
    );
}

#[test]
fn per_block_marker_reports_missing_marker_directory() {
    let tmp = unique_tmpdir("missing-dir");
    let socket = tmp.join("sched.sock");
    let qwait = write_mock_qwait(&tmp, 0);
    // marker points into a subdirectory that intentionally does NOT exist.
    let missing_dir = tmp.join("does-not-exist");
    let marker = missing_dir.join("processed");
    assert!(
        !missing_dir.exists(),
        "precondition: marker parent dir must not exist"
    );

    spawn_mock_daemon(&socket, vec!["DONE".into(), "DONE".into()]);
    wait_for_socket(&socket);

    let out = run_qrun_parallel_two(&socket, &qwait, &marker);

    // 1) qrun must exit non-zero when the marker directory does not exist.
    assert!(
        !out.status.success(),
        "qrun should fail when marker parent dir is missing; stderr=\n{}",
        String::from_utf8_lossy(&out.stderr)
    );

    // 2) stderr must clearly identify which marker file path failed to open.
    //    The error message includes the marker path so the user can see
    //    which directory is missing.
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("マーカーファイル") || stderr.contains("ブロックマーカーファイル"),
        "stderr should mention the marker file in the error; got:\n{}",
        stderr
    );
    assert!(
        stderr.contains(marker.to_str().unwrap()),
        "stderr should include the marker path '{}'; got:\n{}",
        marker.display(),
        stderr
    );
    // Lock in that the underlying OS error class is surfaced so the user
    // can tell the failure was caused by the missing directory.
    let stderr_lower = stderr.to_lowercase();
    assert!(
        stderr_lower.contains("no such file or directory")
            || stderr_lower.contains("not found"),
        "stderr should surface the underlying OS error (missing directory); got:\n{}",
        stderr
    );
<<<<<<< HEAD
=======
    // Note: today qrun opens the aggregate marker file before any per-block
    // file, so the failing path reported here is the aggregate marker
    // (`processed`), not a concrete per-block path (`processed.0`). If qrun
    // is later changed to skip the aggregate open under --per-block-marker,
    // the assertion above will still hold (the per-block path also starts
    // with the marker base path).
>>>>>>> 8f9e4e6e (Add test for missing marker directory error reporting)

    // 3) No partial marker files should be left behind. Since the parent dir
    //    does not exist, neither the aggregate marker nor any per-block file
    //    (processed.0, processed.1) should exist.
    assert!(
        !missing_dir.exists(),
        "missing marker parent dir should not have been created by qrun: {}",
        missing_dir.display()
    );
    assert!(
        !marker.exists(),
        "aggregate marker file should not exist: {}",
        marker.display()
    );
    assert!(
        !marker.with_extension("0").exists(),
        "per-block marker file processed.0 should not exist"
    );
    assert!(
        !marker.with_extension("1").exists(),
        "per-block marker file processed.1 should not exist"
    );
}
