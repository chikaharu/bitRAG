// bitrag-sched: ジョブキューデーモン
//
// プロトコル (Unix domain socket, テキスト行):
//   SUBMIT [--owner <scope>] [--after <id1> <id2>...] <cmd>  → OK <id>
//   STATUS [--owner <scope>]  → <id> <state> <cmd>\n ... \n.\n
//   LOG <id>      → <log content>\n.\n
//   KILL <id>     → OK or ERR <msg>
//   OWNER CREATE <name> [--max-parallel N] → OK
//   OWNER LIST    → <name> [max=N]\n ... \n.\n
//   OWNER DROP <name> → OK or ERR
//   OWNER KILL <name> → OK killed N
//   QUIT          → OK (デーモン停止)

#[path = "../cascade_guard.rs"]
mod cascade_guard;
use cascade_guard::CascadeGuard;

use std::collections::HashMap;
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
    Waiting,
    Pending,
    Running,
    Done(i32),
    Failed(String),
}

impl JobState {
    fn label(&self) -> String {
        match self {
            JobState::Waiting   => "WAITING".into(),
            JobState::Pending   => "PENDING".into(),
            JobState::Running   => "RUNNING".into(),
            JobState::Done(c)   => format!("DONE({})", c),
            JobState::Failed(e) => format!("FAILED({})", e),
        }
    }
    fn is_done(&self) -> bool {
        matches!(self, JobState::Done(_))
    }
}

#[derive(Debug)]
struct Job {
    id:         u64,
    cmd:        String,
    state:      JobState,
    log_path:   String,
    child:      Option<Child>,
    depends_on: Vec<u64>,
    owner:      Option<String>,
}

#[derive(Clone, Debug)]
struct Owner {
    name:         String,
    max_parallel: Option<usize>,
}

type Queue  = Arc<Mutex<Vec<Job>>>;
type Owners = Arc<Mutex<HashMap<String, Owner>>>;

fn main() {
    let _guard = CascadeGuard::new();

    let _ = fs::remove_file(SOCKET_PATH);
    fs::create_dir_all(LOG_DIR).unwrap();

    let queue:  Queue  = Arc::new(Mutex::new(Vec::new()));
    let owners: Owners = Arc::new(Mutex::new(HashMap::new()));
    let counter        = Arc::new(Mutex::new(0u64));

    // ── ワーカースレッド ────────────────────────────────────────────────────
    let q_worker = Arc::clone(&queue);
    let o_worker = Arc::clone(&owners);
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
                let ow = o_worker.lock().unwrap();
                let running_total = q.iter().filter(|j| j.state == JobState::Running).count();
                if running_total >= MAX_PARALLEL {
                    None
                } else {
                    // owner 並列数を考慮して起動可能な最初の Pending ジョブを探す
                    q.iter().find(|j| {
                        if j.state != JobState::Pending { return false; }
                        if let Some(ref owner_name) = j.owner {
                            if let Some(owner) = ow.get(owner_name) {
                                if let Some(max_p) = owner.max_parallel {
                                    let owner_running = q.iter()
                                        .filter(|other| {
                                            other.state == JobState::Running
                                            && other.owner.as_deref() == Some(owner_name)
                                        })
                                        .count();
                                    if owner_running >= max_p {
                                        return false;
                                    }
                                }
                            }
                        }
                        true
                    }).map(|j| j.id)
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
                    let q  = Arc::clone(&queue);
                    let ow = Arc::clone(&owners);
                    let ctr = Arc::clone(&counter);
                    let tx  = quit_tx.clone();
                    thread::spawn(move || handle_client(s, q, ow, ctr, tx));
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

/// SUBMIT [--owner <name>] [--after <id>...] <cmd> をパース（順序非依存）
/// 戻り値: (owner, deps, cmd_string)
fn parse_submit(rest: &str) -> (Option<String>, Vec<u64>, String) {
    let tokens: Vec<&str> = rest.split_whitespace().collect();
    let mut owner: Option<String> = None;
    let mut deps: Vec<u64> = Vec::new();
    let mut cmd_tokens: Vec<&str> = Vec::new();
    let mut i = 0;

    while i < tokens.len() {
        match tokens[i] {
            "--owner" => {
                i += 1;
                if i < tokens.len() {
                    owner = Some(tokens[i].to_string());
                    i += 1;
                }
            }
            "--after" => {
                i += 1;
                while i < tokens.len() {
                    if let Ok(id) = tokens[i].parse::<u64>() {
                        deps.push(id);
                        i += 1;
                    } else {
                        break;
                    }
                }
            }
            _ => {
                // フラグ解釈の終わり: 残りを全てコマンドとして扱う
                cmd_tokens.extend_from_slice(&tokens[i..]);
                break;
            }
        }
    }

    (owner, deps, cmd_tokens.join(" "))
}

fn handle_client(
    stream:  UnixStream,
    queue:   Queue,
    owners:  Owners,
    counter: Arc<Mutex<u64>>,
    quit_tx: mpsc::Sender<()>,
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
            let (owner, deps, cmd) = parse_submit(rest);

            // owner 存在確認
            if let Some(ref ow_name) = owner {
                let ow = owners.lock().unwrap();
                if !ow.contains_key(ow_name) {
                    let _ = writeln!(writer, "ERR owner '{}' not found (use: qowner create {})", ow_name, ow_name);
                    continue;
                }
            }

            let id = {
                let mut c = counter.lock().unwrap();
                *c += 1;
                *c
            };
            let log_path = format!("{LOG_DIR}/job-{id:04}.log");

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
                owner: owner.clone(),
            });
            let _ = writeln!(writer, "OK {id}");
            if deps.is_empty() {
                eprintln!("[bitrag-sched] JOB {id:04} queued{}: {cmd}",
                    owner.as_deref().map(|s| format!(" [owner={}]", s)).unwrap_or_default());
            } else {
                eprintln!("[bitrag-sched] JOB {id:04} queued (after {:?}){}: {cmd}",
                    deps, owner.as_deref().map(|s| format!(" [owner={}]", s)).unwrap_or_default());
            }

        } else if trimmed == "STATUS" || trimmed.starts_with("STATUS ") {
            // STATUS [--owner <name>]
            let owner_filter = if trimmed == "STATUS" {
                None
            } else if let Some(rest) = trimmed.strip_prefix("STATUS --owner ") {
                let name = rest.trim();
                if name.is_empty() {
                    let _ = writeln!(writer, "ERR usage: STATUS --owner <name>");
                    continue;
                }
                Some(name.to_string())
            } else {
                let _ = writeln!(writer, "ERR usage: STATUS [--owner <name>]");
                continue;
            };

            let q = queue.lock().unwrap();
            let jobs: Vec<&Job> = if let Some(ref owner_name) = owner_filter {
                q.iter().filter(|j| j.owner.as_deref() == Some(owner_name)).collect()
            } else {
                q.iter().collect()
            };

            if jobs.is_empty() {
                let _ = writeln!(writer, "(キューが空です)");
            }
            for job in jobs {
                let dep_str = if job.depends_on.is_empty() {
                    String::new()
                } else {
                    format!(" [after:{:?}]", job.depends_on)
                };
                let owner_str = job.owner.as_deref()
                    .map(|s| format!(" [owner:{}]", s))
                    .unwrap_or_default();
                let _ = writeln!(writer, "{:04}  {:22}  {}{}{}",
                    job.id, job.state.label(), job.cmd, dep_str, owner_str);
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

        } else if let Some(rest) = trimmed.strip_prefix("OWNER ") {
            handle_owner(rest, &mut writer, &queue, &owners);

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

fn handle_owner(
    rest:   &str,
    writer: &mut UnixStream,
    queue:  &Queue,
    owners: &Owners,
) {
    if let Some(args) = rest.strip_prefix("CREATE ") {
        // OWNER CREATE <name> [--max-parallel N]
        let mut parts = args.split_whitespace();
        let name = match parts.next() {
            Some(n) => n.to_string(),
            None => { let _ = writeln!(writer, "ERR usage: OWNER CREATE <name> [--max-parallel N]"); return; }
        };
        let mut max_parallel: Option<usize> = None;
        while let Some(tok) = parts.next() {
            if tok == "--max-parallel" {
                if let Some(n) = parts.next() {
                    max_parallel = n.parse().ok();
                }
            }
        }
        let mut ow = owners.lock().unwrap();
        ow.insert(name.clone(), Owner { name: name.clone(), max_parallel });
        let mp_str = max_parallel.map(|n| format!(" max-parallel={}", n)).unwrap_or_default();
        eprintln!("[bitrag-sched] OWNER '{}' 作成{}", name, mp_str);
        let _ = writeln!(writer, "OK");

    } else if rest == "LIST" {
        let ow = owners.lock().unwrap();
        if ow.is_empty() {
            let _ = writeln!(writer, "(ownerなし)");
        } else {
            for (_, owner) in ow.iter() {
                let mp = owner.max_parallel.map(|n| format!(" max={}", n)).unwrap_or_default();
                let _ = writeln!(writer, "{}{}", owner.name, mp);
            }
        }
        let _ = writeln!(writer, ".");

    } else if let Some(name) = rest.strip_prefix("DROP ") {
        // 設計上の決定: DROP はオーナー設定（max-parallel 制約）を削除するが、
        // 既存ジョブの owner ラベルはそのまま残る。以降の job dispatch では
        // 制約がなくなる（detach constraints）。ジョブ自体のキャンセルは KILL で行う。
        let name = name.trim();
        let mut ow = owners.lock().unwrap();
        if ow.remove(name).is_some() {
            eprintln!("[bitrag-sched] OWNER '{}' 削除 (既存ジョブのowner参照は残存)", name);
            let _ = writeln!(writer, "OK");
        } else {
            let _ = writeln!(writer, "ERR owner '{}' not found", name);
        }

    } else if let Some(name) = rest.strip_prefix("KILL ") {
        let name = name.trim();
        {
            let ow = owners.lock().unwrap();
            if !ow.contains_key(name) {
                let _ = writeln!(writer, "ERR owner '{}' not found", name);
                return;
            }
        }
        let mut q = queue.lock().unwrap();
        let mut killed = 0usize;
        for job in q.iter_mut() {
            if job.owner.as_deref() != Some(name) { continue; }
            match job.state {
                JobState::Running => {
                    if let Some(child) = &mut job.child {
                        let _ = child.kill();
                    }
                    job.state = JobState::Failed("killed".into());
                    job.child = None;
                    killed += 1;
                }
                JobState::Pending | JobState::Waiting => {
                    job.state = JobState::Failed("killed".into());
                    killed += 1;
                }
                _ => {}
            }
        }
        eprintln!("[bitrag-sched] OWNER KILL '{}': {} ジョブ", name, killed);
        let _ = writeln!(writer, "OK killed {}", killed);

    } else {
        let _ = writeln!(writer, "ERR unknown OWNER subcommand: {}", rest);
    }
}
