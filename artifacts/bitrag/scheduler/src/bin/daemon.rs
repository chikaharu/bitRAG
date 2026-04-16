// bitrag-sched: ジョブキューデーモン
//
// プロトコル (Unix domain socket, テキスト行):
//   SUBMIT [--after <id1> <id2>...] <cmd>  → OK <id>
//   STATUS        → <id> <state> <cmd>\n ... \n.\n
//   LOG <id>      → <log content>\n.\n
//   KILL <id>     → OK or ERR <msg>
//   QUIT          → OK (デーモン停止)

#[path = "../cascade_guard.rs"]
mod cascade_guard;
use cascade_guard::CascadeGuard;

use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::process::{Child, Command, Stdio};
use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use std::time::Duration;

const SOCKET_PATH: &str = "/home/runner/workspace/artifacts/bitrag/scheduler/scheduler.sock";
const LOG_DIR: &str = "/home/runner/workspace/artifacts/bitrag/scheduler/logs";
const MAX_PARALLEL: usize = 5;

#[derive(Clone, Debug, PartialEq)]
enum JobState {
    Waiting,   // 依存ジョブ未完了
    Pending,   // 実行待ち
    Running,
    Done(i32),
    Failed(String),
}

impl JobState {
    fn label(&self) -> String {
        match self {
            JobState::Waiting     => "WAITING".into(),
            JobState::Pending     => "PENDING".into(),
            JobState::Running     => "RUNNING".into(),
            JobState::Done(c)     => format!("DONE({})", c),
            JobState::Failed(e)   => format!("FAILED({})", e),
        }
    }
    fn is_done(&self) -> bool {
        matches!(self, JobState::Done(_))
    }
    fn is_finished(&self) -> bool {
        matches!(self, JobState::Done(_) | JobState::Failed(_))
    }
}

#[derive(Debug)]
struct Job {
    id:          u64,
    cmd:         String,
    state:       JobState,
    log_path:    String,
    child:       Option<Child>,
    depends_on:  Vec<u64>,
}

type Queue = Arc<Mutex<Vec<Job>>>;

fn main() {
    let _guard = CascadeGuard::new();

    let _ = fs::remove_file(SOCKET_PATH);
    fs::create_dir_all(LOG_DIR).unwrap();

    let queue: Queue = Arc::new(Mutex::new(Vec::new()));
    let counter       = Arc::new(Mutex::new(0u64));

    // ── ワーカースレッド ────────────────────────────────────────────────────
    let q_worker = Arc::clone(&queue);
    thread::spawn(move || loop {
        // ① 依存解決: Waiting → Pending への昇格
        {
            let mut q = q_worker.lock().unwrap();
            let done_ids: Vec<u64> = q.iter()
                .filter(|j| j.state.is_done())
                .map(|j| j.id)
                .collect();
            for job in q.iter_mut() {
                if job.state == JobState::Waiting {
                    let all_done = job.depends_on.iter().all(|dep| done_ids.contains(dep));
                    if all_done {
                        job.state = JobState::Pending;
                        eprintln!("[bitrag-sched] JOB {:04} 依存解決 → PENDING", job.id);
                    }
                }
            }
        }

        // ② スロット空きがあれば Pending ジョブを起動
        loop {
            let next_id = {
                let q = q_worker.lock().unwrap();
                let running = q.iter().filter(|j| j.state == JobState::Running).count();
                if running >= MAX_PARALLEL {
                    None
                } else {
                    q.iter().find(|j| j.state == JobState::Pending).map(|j| j.id)
                }
            };

            match next_id {
                None => break,
                Some(id) => {
                    let (cmd, log_path) = {
                        let q = q_worker.lock().unwrap();
                        let j = q.iter().find(|j| j.id == id).unwrap();
                        (j.cmd.clone(), j.log_path.clone())
                    };

                    let log_file = fs::File::create(&log_path).unwrap();
                    let child = Command::new("sh")
                        .args(["-c", &cmd])
                        .stdout(Stdio::from(log_file.try_clone().unwrap()))
                        .stderr(Stdio::from(log_file))
                        .spawn();

                    let mut q = q_worker.lock().unwrap();
                    let job = q.iter_mut().find(|j| j.id == id).unwrap();
                    match child {
                        Ok(c) => {
                            job.state = JobState::Running;
                            job.child = Some(c);
                            eprintln!("[bitrag-sched] JOB {:04} 起動: {}", id, job.cmd);
                        }
                        Err(e) => {
                            job.state = JobState::Failed(e.to_string());
                        }
                    }
                }
            }
        }

        // ③ 実行中ジョブの完了チェック
        {
            let mut q = q_worker.lock().unwrap();
            for job in q.iter_mut() {
                if job.state == JobState::Running {
                    if let Some(child) = &mut job.child {
                        if let Ok(Some(status)) = child.try_wait() {
                            let code = status.code().unwrap_or(-1);
                            eprintln!("[bitrag-sched] JOB {:04} 完了: exit={}", job.id, code);
                            job.state = JobState::Done(code);
                            job.child = None;
                        }
                    }
                }
            }
        }

        thread::sleep(Duration::from_millis(200));
    });

    // ── QUIT シグナル用チャネル ─────────────────────────────────────────────
    let (quit_tx, quit_rx) = mpsc::channel::<()>();

    // ── ソケット受付（別スレッドで待機） ────────────────────────────────────
    let listener = UnixListener::bind(SOCKET_PATH).expect("socket bind 失敗");
    println!("[bitrag-sched] 起動 socket={SOCKET_PATH}  logs={LOG_DIR}");
    println!("[bitrag-sched] 並列数={MAX_PARALLEL}  qsub / qstat / qlog で操作");

    thread::spawn(move || {
        for stream in listener.incoming() {
            match stream {
                Ok(s) => {
                    let q   = Arc::clone(&queue);
                    let ctr = Arc::clone(&counter);
                    let tx  = quit_tx.clone();
                    thread::spawn(move || handle_client(s, q, ctr, tx));
                }
                Err(e) => eprintln!("[bitrag-sched] accept error: {e}"),
            }
        }
    });

    // ── QUIT 受信まで待機 → guard を drop して正常終了 ──────────────────────
    quit_rx.recv().ok();
    drop(_guard);
    std::process::exit(0);
}

/// SUBMIT [--after <id>...] <cmd> をパース
/// 戻り値: (deps, cmd_string)
fn parse_submit(rest: &str) -> (Vec<u64>, String) {
    let mut parts = rest.split_whitespace().peekable();
    let mut deps: Vec<u64> = Vec::new();

    if parts.peek().map_or(false, |s| *s == "--after") {
        parts.next(); // "--after" を消費
        while let Some(tok) = parts.peek() {
            match tok.parse::<u64>() {
                Ok(id) => { deps.push(id); parts.next(); }
                Err(_) => break,
            }
        }
    }

    let cmd: Vec<&str> = parts.collect();
    (deps, cmd.join(" "))
}

fn handle_client(
    stream:   UnixStream,
    queue:    Queue,
    counter:  Arc<Mutex<u64>>,
    quit_tx:  mpsc::Sender<()>,
) {
    let mut reader = BufReader::new(stream.try_clone().unwrap());
    let mut writer = stream;
    let mut line   = String::new();

    loop {
        line.clear();
        match reader.read_line(&mut line) {
            Ok(0) | Err(_) => break,
            _ => {}
        }
        let trimmed = line.trim();

        if let Some(rest) = trimmed.strip_prefix("SUBMIT ") {
            let (deps, cmd) = parse_submit(rest);
            let id = {
                let mut c = counter.lock().unwrap();
                *c += 1;
                *c
            };
            let log_path = format!("{LOG_DIR}/job-{id:04}.log");

            // 依存が全て完了済みなら即 Pending
            let init_state = {
                let q = queue.lock().unwrap();
                let all_done = deps.iter().all(|dep| {
                    q.iter().find(|j| j.id == *dep).map_or(true, |j| j.state.is_done())
                });
                if deps.is_empty() || all_done { JobState::Pending } else { JobState::Waiting }
            };

            queue.lock().unwrap().push(Job {
                id,
                cmd: cmd.clone(),
                state: init_state,
                log_path,
                child: None,
                depends_on: deps.clone(),
            });
            let _ = writeln!(writer, "OK {id}");
            if deps.is_empty() {
                eprintln!("[bitrag-sched] JOB {id:04} queued: {cmd}");
            } else {
                eprintln!("[bitrag-sched] JOB {id:04} queued (after {:?}): {cmd}", deps);
            }

        } else if trimmed == "STATUS" {
            let q = queue.lock().unwrap();
            if q.is_empty() {
                let _ = writeln!(writer, "(キューが空です)");
            }
            for job in q.iter() {
                let dep_str = if job.depends_on.is_empty() {
                    String::new()
                } else {
                    format!(" [after:{:?}]", job.depends_on)
                };
                let _ = writeln!(writer, "{:04}  {:22}  {}{}",
                    job.id, job.state.label(), job.cmd, dep_str);
            }
            let _ = writeln!(writer, ".");

        } else if let Some(rest) = trimmed.strip_prefix("LOG ") {
            let id: u64 = rest.trim().parse().unwrap_or(0);
            let log_path = queue.lock().unwrap()
                .iter()
                .find(|j| j.id == id)
                .map(|j| j.log_path.clone());
            match log_path {
                Some(p) => {
                    let content = fs::read_to_string(&p).unwrap_or_else(|_| "(ログなし)\n".into());
                    let _ = writer.write_all(content.as_bytes());
                }
                None => { let _ = writeln!(writer, "ERR job {id} not found"); }
            }
            let _ = writeln!(writer, ".");

        } else if let Some(rest) = trimmed.strip_prefix("KILL ") {
            let id: u64 = rest.trim().parse().unwrap_or(0);
            let mut q = queue.lock().unwrap();
            match q.iter_mut().find(|j| j.id == id) {
                Some(job) if job.state == JobState::Running => {
                    if let Some(child) = &mut job.child {
                        let _ = child.kill();
                    }
                    job.state = JobState::Failed("killed".into());
                    job.child = None;
                    let _ = writeln!(writer, "OK killed {id}");
                }
                Some(_) => { let _ = writeln!(writer, "ERR job {id} not running"); }
                None    => { let _ = writeln!(writer, "ERR job {id} not found"); }
            }

        } else if trimmed == "QUIT" {
            let _ = writeln!(writer, "OK");
            eprintln!("[bitrag-sched] 停止します");
            let _ = fs::remove_file(SOCKET_PATH);
            let _ = quit_tx.send(());
            break;

        } else if !trimmed.is_empty() {
            let _ = writeln!(writer, "ERR unknown command: {trimmed}");
        }
    }
}
