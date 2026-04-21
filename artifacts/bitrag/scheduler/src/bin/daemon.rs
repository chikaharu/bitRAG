// bitrag-sched: ジョブキューデーモン
//
// プロトコル (Unix domain socket, テキスト行):
//   SUBMIT [--owner <scope>] [--after <id1> <id2>...] <cmd>  → OK <id>
//   STATUS [--owner <scope>]  → <id> <state> <cmd> <workdir>\n ... \n.\n
//   LOG <id>      → <log content>\n.\n
//   KILL <id>     → OK or ERR <msg>
//   WORKDIR <id>  → <workdir_path> or ERR <msg>
//   OWNER CREATE <name> [--max-parallel N] → OK
//   OWNER LIST    → <name> [max=N]\n ... \n.\n
//   OWNER DROP <name> → OK or ERR
//   OWNER KILL <name> → OK killed N
//   QUIT          → OK (デーモン停止)
//
// バッチモード (--batch / -b):
//   全ジョブ完了時に自動終了する。
//   いずれかのジョブがエラー (exit != 0) で終了した場合、
//   自プロセスを SIGTSTP でサスペンドし、fg で再開後に exit(1)。

#[path = "../cascade_guard.rs"]
mod cascade_guard;
use cascade_guard::CascadeGuard;

use std::collections::HashMap;
use std::env;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::process::{Child, Command, Stdio};
use std::sync::{mpsc, Arc, Mutex, OnceLock};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

/// バッチモード完了通知
/// Some(true) = 全ジョブ成功 / Some(false) = いずれかエラー
type BatchTx = mpsc::Sender<bool>;

const DEFAULT_SOCKET_PATH: &str  = "/home/runner/workspace/artifacts/bitrag/scheduler/scheduler.sock";
const DEFAULT_LOG_DIR:     &str  = "/home/runner/workspace/artifacts/bitrag/scheduler/logs";
const DEFAULT_WORKDIR_BASE: &str = "/home/runner/workspace/artifacts/bitrag/scheduler";
const DEFAULT_SERIAL_PATH: &str  = "/home/runner/workspace/artifacts/bitrag/scheduler/scheduler.serial";
const MAX_PARALLEL: usize = 5;

static SOCKET_PATH:   OnceLock<String> = OnceLock::new();
static LOG_DIR:       OnceLock<String> = OnceLock::new();
static WORKDIR_BASE:  OnceLock<String> = OnceLock::new();
static SERIAL_PATH:   OnceLock<String> = OnceLock::new();

fn socket_path()   -> &'static str { SOCKET_PATH.get().map(|s| s.as_str()).unwrap_or(DEFAULT_SOCKET_PATH) }
fn log_dir()       -> &'static str { LOG_DIR.get().map(|s| s.as_str()).unwrap_or(DEFAULT_LOG_DIR) }
fn workdir_base()  -> &'static str { WORKDIR_BASE.get().map(|s| s.as_str()).unwrap_or(DEFAULT_WORKDIR_BASE) }
fn serial_path()   -> &'static str { SERIAL_PATH.get().map(|s| s.as_str()).unwrap_or(DEFAULT_SERIAL_PATH) }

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
    /// 終了済み（成否問わず）かどうか。依存解決ループで使用。
    fn is_done(&self) -> bool {
        matches!(self, JobState::Done(_) | JobState::Failed(_))
    }
    /// 正常終了（exit 0）かどうか。依存成功チェックで使用。
    fn is_success(&self) -> bool {
        matches!(self, JobState::Done(0))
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
    work_dir:   String,
}

#[derive(Clone, Debug)]
struct Owner {
    name:         String,
    max_parallel: Option<usize>,
}

type Queue  = Arc<Mutex<Vec<Job>>>;
type Owners = Arc<Mutex<HashMap<String, Owner>>>;

/// scheduler.serial を読み込んでインクリメント（u8 wrapping）し保存、新しい値を返す
fn load_and_increment_serial() -> u8 {
    let current: u8 = fs::read_to_string(serial_path())
        .ok()
        .and_then(|s| s.trim().parse::<u8>().ok())
        .unwrap_or(0);
    let next = current.wrapping_add(1);
    let _ = fs::write(serial_path(), format!("{}", next));
    next
}

/// オーナー名がパス安全かどうか検証する
/// 許可: [A-Za-z0-9._-]+ (空文字・'@'始まり・'/'・'\'・'..'を拒否)
fn is_valid_owner_name(name: &str) -> bool {
    if name.is_empty() { return false; }
    if name.starts_with('@') { return false; }
    if name.contains('/') || name.contains('\\') { return false; }
    if name == ".." || name.starts_with("../") || name.ends_with("/..") || name.contains("/../") {
        return false;
    }
    name.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '_' || c == '-')
}

/// ジョブIDと所有者からワークディレクトリ名を生成し、衝突を解決して作成する
/// base_dir: workdir を作成するベースディレクトリ（通常はクライアントのCWD）
/// 返り値: Ok(フルパス) または Err(エラーメッセージ)
fn create_work_dir(serial: u8, owner: Option<&str>, job_id: u64, base_dir: &str) -> Result<String, String> {
    let owner_part = match owner {
        Some(o) => o.to_string(),
        None    => {
            let hex16 = format!("{:016x}", job_id);
            format!("@{}", &hex16[..8])
        }
    };
    let base_name = format!("._qsched{:03}-{}-{:016x}", serial, owner_part, job_id);

    let mut collision = 1usize;
    loop {
        let dir_name = format!("{}-{}", base_name, collision);
        let full_path = format!("{}/{}", base_dir, dir_name);
        if !std::path::Path::new(&full_path).exists() {
            fs::create_dir_all(&full_path)
                .map_err(|e| format!("workdir 作成失敗 {}: {}", full_path, e))?;
            let execute_path = format!("{}/execute", full_path);
            fs::write(&execute_path, "")
                .map_err(|e| format!("execute ファイル初期化失敗 {}: {}", execute_path, e))?;
            return Ok(full_path);
        }
        collision += 1;
    }
}

/// execute ファイルを完了状態に応じて更新する
fn update_execute_file(work_dir: &str, exit_code: Option<i32>, failed: bool) {
    let execute_path = format!("{}/execute", work_dir);
    if failed {
        let _ = fs::write(&execute_path, "-1");
        return;
    }
    match exit_code {
        Some(0) => {
            let current: i32 = fs::read_to_string(&execute_path)
                .ok()
                .and_then(|s| s.trim().parse::<i32>().ok())
                .unwrap_or(0);
            let next = if current > 0 { current + 1 } else { 1 };
            let _ = fs::write(&execute_path, format!("{}", next));
        }
        Some(n) => {
            let _ = fs::write(&execute_path, format!("{}", -n));
        }
        None => {
            let _ = fs::write(&execute_path, "-1");
        }
    }
}

fn main() {
    if let Ok(v) = env::var("SCHED_SOCKET")  { let _ = SOCKET_PATH.set(v); }
    if let Ok(v) = env::var("SCHED_LOG_DIR") { let _ = LOG_DIR.set(v); }
    if let Ok(v) = env::var("SCHED_SERIAL")  { let _ = SERIAL_PATH.set(v); }
    if let Ok(v) = env::var("SCHED_WORKDIR_BASE") { let _ = WORKDIR_BASE.set(v); }

    let _guard = CascadeGuard::new();

    let _ = fs::remove_file(socket_path());
    fs::create_dir_all(log_dir()).unwrap();

    let serial = load_and_increment_serial();
    eprintln!("[bitrag-sched] セッションシリアル: {:03}", serial);

    let queue:   Queue  = Arc::new(Mutex::new(Vec::new()));
    let owners:  Owners = Arc::new(Mutex::new(HashMap::new()));
    let counter         = Arc::new(Mutex::new(0u64));
    let serial_arc      = Arc::new(serial);

    // ── ワーカースレッド ────────────────────────────────────────────────────
    let q_worker = Arc::clone(&queue);
    let o_worker = Arc::clone(&owners);
    thread::spawn(move || loop {
        // ① 依存解決: Waiting → Pending への昇格（失敗依存があれば FAILED に遷移）
        {
            let mut q = q_worker.lock().unwrap();
            // 正常終了した JOB ID セット（exit 0）
            let success_ids: Vec<u64> = q.iter()
                .filter(|j| j.state.is_success())
                .map(|j| j.id)
                .collect();
            // 失敗・強制終了済み JOB ID セット（Done(≠0) or Failed）
            let failed_ids: Vec<u64> = q.iter()
                .filter(|j| j.state.is_done() && !j.state.is_success())
                .map(|j| j.id)
                .collect();
            for job in q.iter_mut() {
                if job.state == JobState::Waiting {
                    // いずれかの依存ジョブが失敗 → このジョブも失敗としてスキップ
                    let any_failed = job.depends_on.iter().any(|dep| failed_ids.contains(dep));
                    if any_failed {
                        let failed_deps: Vec<String> = job.depends_on.iter()
                            .filter(|dep| failed_ids.contains(dep))
                            .map(|dep| dep.to_string())
                            .collect();
                        let reason = format!("依存ジョブが失敗: [{}]", failed_deps.join(", "));
                        eprintln!("[bitrag-sched] JOB {:04} 依存失敗でスキップ → FAILED ({})", job.id, reason);
                        job.state = JobState::Failed(reason);
                    } else {
                        // 全依存ジョブが正常終了 → PENDING に昇格
                        let all_success = job.depends_on.iter().all(|dep| success_ids.contains(dep));
                        if all_success {
                            job.state = JobState::Pending;
                            eprintln!("[bitrag-sched] JOB {:04} 依存解決 → PENDING", job.id);
                        }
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
                    let (cmd, log_path, work_dir) = {
                        let q = q_worker.lock().unwrap();
                        let j = q.iter().find(|j| j.id == id).unwrap();
                        (j.cmd.clone(), j.log_path.clone(), j.work_dir.clone())
                    };

                    let log_file = fs::File::create(&log_path).unwrap();
                    let child = Command::new("sh")
                        .args(["-c", &cmd])
                        .env("QSCHED_WORKDIR", &work_dir)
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
                            update_execute_file(&work_dir, None, true);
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
                            let code_opt = status.code(); // None if killed by signal
                            let display_code = code_opt.unwrap_or(-1);
                            eprintln!("[bitrag-sched] JOB {:04} 完了: exit={}", job.id, display_code);
                            // signal termination (code_opt=None) is treated as failure
                            update_execute_file(&job.work_dir, code_opt, code_opt.is_none());
                            job.state = JobState::Done(display_code);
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
    let sp = socket_path();
    let listener = UnixListener::bind(sp).expect("socket bind 失敗");
    println!("[bitrag-sched] 起動 socket={}  logs={}", sp, log_dir());
    println!("[bitrag-sched] 並列数={MAX_PARALLEL}  serial={:03}  qsub / qstat / qlog で操作", serial);

    thread::spawn(move || {
        for stream in listener.incoming() {
            match stream {
                Ok(s) => {
                    let q   = Arc::clone(&queue);
                    let ow  = Arc::clone(&owners);
                    let ctr = Arc::clone(&counter);
                    let tx  = quit_tx.clone();
                    let ser = Arc::clone(&serial_arc);
                    thread::spawn(move || handle_client(s, q, ow, ctr, tx, *ser));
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

/// パーセントエンコードされたパスをデコードする（%20→space, %25→%）
fn decode_path(s: &str) -> String {
    s.replace("%20", " ").replace("%25", "%")
}

/// SUBMIT [--owner <name>] [--after <id>...] [--cwd <encoded_path>] <cmd> をパース（順序非依存）
/// 戻り値: (owner, deps, cwd, cmd_string)
fn parse_submit(rest: &str) -> (Option<String>, Vec<u64>, Option<String>, String) {
    let tokens: Vec<&str> = rest.split_whitespace().collect();
    let mut owner: Option<String> = None;
    let mut deps: Vec<u64> = Vec::new();
    let mut cwd: Option<String> = None;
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
            "--cwd" => {
                i += 1;
                if i < tokens.len() {
                    cwd = Some(decode_path(tokens[i]));
                    i += 1;
                }
            }
            _ => {
                cmd_tokens.extend_from_slice(&tokens[i..]);
                break;
            }
        }
    }

    (owner, deps, cwd, cmd_tokens.join(" "))
}

fn handle_client(
    stream:  UnixStream,
    queue:   Queue,
    owners:  Owners,
    counter: Arc<Mutex<u64>>,
    quit_tx: mpsc::Sender<()>,
    serial:  u8,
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
            let (owner, deps, cwd, cmd) = parse_submit(rest);

            // owner 名の安全性検証（パストラバーサル防止）
            if let Some(ref ow_name) = owner {
                if !is_valid_owner_name(ow_name) {
                    let _ = writeln!(writer, "ERR invalid owner name '{}': only [A-Za-z0-9._-] allowed, must not start with '@'", ow_name);
                    continue;
                }
            }

            // owner 存在確認
            if let Some(ref ow_name) = owner {
                let ow = owners.lock().unwrap();
                if !ow.contains_key(ow_name) {
                    let _ = writeln!(writer, "ERR owner '{}' not found (use: qowner create {})", ow_name, ow_name);
                    continue;
                }
            }

            // CWD 検証: 絶対パスであること
            let base_dir = match cwd.as_deref() {
                Some(p) if p.starts_with('/') => p.to_string(),
                Some(p) => {
                    let _ = writeln!(writer, "ERR invalid --cwd '{}': must be an absolute path", p);
                    continue;
                }
                None => workdir_base().to_string(),
            };

            let id = {
                let mut c = counter.lock().unwrap();
                *c += 1;
                *c
            };
            let log_path = format!("{}/job-{id:04}.log", log_dir());

            let work_dir = match create_work_dir(serial, owner.as_deref(), id, &base_dir) {
                Ok(p) => p,
                Err(e) => {
                    eprintln!("[bitrag-sched] JOB workdir 作成失敗: {}", e);
                    let _ = writeln!(writer, "ERR workdir creation failed: {}", e);
                    // counter は使用済みのためデクリメントしない（ID はスキップ）
                    continue;
                }
            };
            eprintln!("[bitrag-sched] JOB {:04} workdir: {}", id, work_dir);

            let init_state = {
                let q = queue.lock().unwrap();
                // いずれかの依存ジョブが既に失敗済みなら即 Failed でブロック
                let any_dep_failed = deps.iter().any(|dep| {
                    q.iter().find(|j| j.id == *dep)
                        .map_or(false, |j| j.state.is_done() && !j.state.is_success())
                });
                // 全依存ジョブが正常完了済みなら即 Pending に昇格
                let all_dep_success = deps.iter().all(|dep| {
                    q.iter().find(|j| j.id == *dep)
                        .map_or(true, |j| j.state.is_success())
                });
                if any_dep_failed {
                    let failed_list: Vec<String> = deps.iter()
                        .filter(|dep| q.iter().find(|j| j.id == **dep)
                            .map_or(false, |j| j.state.is_done() && !j.state.is_success()))
                        .map(|dep| dep.to_string())
                        .collect();
                    let reason = format!("依存ジョブが失敗: [{}]", failed_list.join(", "));
                    eprintln!("[bitrag-sched] JOB {:04} 投入時に依存失敗を検出 → FAILED ({})", id, reason);
                    JobState::Failed(reason)
                } else if deps.is_empty() || all_dep_success {
                    JobState::Pending
                } else {
                    JobState::Waiting
                }
            };

            queue.lock().unwrap().push(Job {
                id,
                cmd: cmd.clone(),
                state: init_state,
                log_path,
                child: None,
                depends_on: deps.clone(),
                owner: owner.clone(),
                work_dir,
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
                let _ = writeln!(writer, "{:04}  {:22}  {}{}{}  {}",
                    job.id, job.state.label(), job.cmd, dep_str, owner_str, job.work_dir);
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

        } else if let Some(rest) = trimmed.strip_prefix("WORKDIR ") {
            let id: u64 = rest.trim().parse().unwrap_or(0);
            let work_dir = queue.lock().unwrap()
                .iter()
                .find(|j| j.id == id)
                .map(|j| j.work_dir.clone());
            match work_dir {
                Some(p) => { let _ = writeln!(writer, "{}", p); }
                None    => { let _ = writeln!(writer, "ERR job {id} not found"); }
            }

        } else if let Some(rest) = trimmed.strip_prefix("KILL ") {
            let id: u64 = rest.trim().parse().unwrap_or(0);
            let mut q = queue.lock().unwrap();
            match q.iter_mut().find(|j| j.id == id) {
                Some(job) if job.state == JobState::Running => {
                    if let Some(child) = &mut job.child {
                        let _ = child.kill();
                    }
                    update_execute_file(&job.work_dir, None, true);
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
            let _ = fs::remove_file(socket_path());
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
        let mut parts = args.split_whitespace();
        let name = match parts.next() {
            Some(n) => n.to_string(),
            None => { let _ = writeln!(writer, "ERR usage: OWNER CREATE <name> [--max-parallel N]"); return; }
        };
        if !is_valid_owner_name(&name) {
            let _ = writeln!(writer, "ERR invalid owner name '{}': only [A-Za-z0-9._-] allowed, must not start with '@'", name);
            return;
        }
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
                    update_execute_file(&job.work_dir, None, true);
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
