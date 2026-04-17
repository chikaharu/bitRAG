// SchedulerHandle: バイナリツリースケジューラーの RAII ハンドル
//
// ノード ID 体系（バイナリヒープ形式）:
//   root   = 1
//   左子   = parent_id << 1
//   右子   = parent_id << 1 | 1
//   深さ   = 63 - id.leading_zeros()
//   パス   = id ^ (1 << depth)  // 先頭 1 を除いたビット列がルートからのパス
//   兄弟   = id ^ 1
//
// この体系により:
//   - socket_path = "scheduler-node-{id}.sock" — 決定論的、タイムスタンプ不要
//   - 深さ D の全葉 = ID が [1<<D, (1<<(D+1))-1] の範囲
//   - ルートは全子のジョブ OR 集合（xnor_merge でマージしたノードがルートに向かう）
//   - bit shift / popcount だけでツリー全体のトポロジーを再現可能

use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

/// 衝突しない非ツリー merge ID を生成するカウンタ
/// 通常ツリー ID (1..2^63) とは重ならないよう高ビットを立てる
static MERGE_ID_COUNTER: AtomicU64 = AtomicU64::new(1);

fn next_merge_id() -> u64 {
    let n = MERGE_ID_COUNTER.fetch_add(1, Ordering::SeqCst);
    (1u64 << 60) | n
}

pub struct SchedulerHandle {
    /// バイナリヒープ形式のノード ID (root=1)
    pub id:          u64,
    /// 決定論的ソケットパス: base/scheduler-node-{id}.sock
    pub socket_path: PathBuf,
    /// 子デーモン起動に使うバイナリパス（内部保持）
    daemon_bin:      PathBuf,
    process:         Child,
}

impl SchedulerHandle {
    /// ルートスケジューラー（ID=1）を起動する
    pub fn spawn_root(base_dir: &Path, daemon_bin: PathBuf) -> Result<Self, String> {
        Self::spawn_node(1, base_dir, daemon_bin)
    }

    /// 指定 ID のノードスケジューラーを起動する（内部用）
    fn spawn_node(id: u64, base_dir: &Path, daemon_bin: PathBuf) -> Result<Self, String> {
        assert!(id >= 1, "ノード ID は 1 以上でなければなりません");
        let socket_path = base_dir.join(format!("scheduler-node-{}.sock", id));
        let log_dir     = base_dir.join(format!("logs-node-{}", id));
        let serial      = base_dir.join(format!("scheduler-node-{}.serial", id));

        fs::create_dir_all(&log_dir)
            .map_err(|e| format!("log_dir 作成失敗: {}", e))?;

        let process = Command::new(&daemon_bin)
            .env("SCHED_SOCKET",       &socket_path)
            .env("SCHED_LOG_DIR",      &log_dir)
            .env("SCHED_SERIAL",       &serial)
            .env("SCHED_WORKDIR_BASE", base_dir)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("デーモン起動失敗 {:?}: {}", daemon_bin, e))?;

        // ソケットが使えるようになるまでリトライ（最大 3 秒）
        let deadline = Instant::now() + Duration::from_secs(3);
        loop {
            if UnixStream::connect(&socket_path).is_ok() { break; }
            if Instant::now() >= deadline {
                return Err(format!(
                    "デーモン起動タイムアウト: ソケット {:?} が 3 秒以内に現れませんでした",
                    socket_path
                ));
            }
            std::thread::sleep(Duration::from_millis(50));
        }

        Ok(SchedulerHandle { id, socket_path, daemon_bin, process })
    }

    // ── ツリートポロジー計算（bit 演算のみ） ───────────────────────────────

    /// ツリー上の深さ（root=0）: `63 - id.leading_zeros()`
    pub fn depth(&self) -> u32 {
        63 - self.id.leading_zeros()
    }

    /// 親ノードの ID（root は None）
    pub fn parent_id(&self) -> Option<u64> {
        if self.id == 1 { None } else { Some(self.id >> 1) }
    }

    /// 兄弟ノードの ID（root は None）
    pub fn sibling_id(&self) -> Option<u64> {
        if self.id == 1 { None } else { Some(self.id ^ 1) }
    }

    /// ルートからこのノードへのパスビット列（先頭 1 を除く）
    /// 0=左, 1=右 — ビット長 = depth()
    pub fn path_bits(&self) -> u64 {
        let d = self.depth();
        self.id ^ (1u64 << d)
    }

    // ── ソケット通信 ────────────────────────────────────────────────────────

    fn connect(&self) -> Result<UnixStream, String> {
        UnixStream::connect(&self.socket_path)
            .map_err(|e| format!("接続失敗 {:?}: {}", self.socket_path, e))
    }

    /// ジョブを投入し、割り当てられた JOB ID を返す
    pub fn submit_job(&self, cmd: &str) -> Result<u64, String> {
        let mut stream = self.connect()?;
        writeln!(stream, "SUBMIT {}", cmd).map_err(|e| e.to_string())?;
        let mut reader = BufReader::new(stream);
        let mut line   = String::new();
        reader.read_line(&mut line).map_err(|e| e.to_string())?;
        let resp = line.trim();
        if let Some(id_str) = resp.strip_prefix("OK ") {
            id_str.parse::<u64>().map_err(|e| e.to_string())
        } else {
            Err(format!("SUBMIT 失敗: {}", resp))
        }
    }

    /// オーナーを作成する
    pub fn create_owner(&self, name: &str) -> Result<(), String> {
        let mut stream = self.connect()?;
        writeln!(stream, "OWNER CREATE {}", name).map_err(|e| e.to_string())?;
        let mut reader = BufReader::new(stream);
        let mut line   = String::new();
        reader.read_line(&mut line).map_err(|e| e.to_string())?;
        if line.trim() == "OK" { Ok(()) }
        else { Err(format!("OWNER CREATE 失敗: {}", line.trim())) }
    }

    /// STATUS コマンドで全ジョブの (id, cmd) リストを返す
    pub fn get_jobs(&self) -> Result<Vec<(u64, String)>, String> {
        let mut stream = self.connect()?;
        writeln!(stream, "STATUS").map_err(|e| e.to_string())?;
        let reader = BufReader::new(stream);
        let mut jobs = Vec::new();
        for line in reader.lines() {
            let l = line.map_err(|e| e.to_string())?;
            let t = l.trim();
            if t == "." || t.starts_with('(') { break; }
            if let Some(job) = parse_status_line(t) {
                jobs.push(job);
            }
        }
        Ok(jobs)
    }

    // ── clone / merge ────────────────────────────────────────────────────────

    /// このノードを2つの子に分裂させる（バイナリヒープ形式）。
    ///
    /// 左子 ID = self.id << 1
    /// 右子 ID = self.id << 1 | 1
    ///
    /// 返された (left, right) がリーフになる場合、ソケットパスは
    /// `scheduler-node-{id}.sock` として一意に決定される。
    pub fn clone_pair(&self) -> Result<(SchedulerHandle, SchedulerHandle), String> {
        let base = self.socket_path.parent()
            .ok_or_else(|| "socket_path has no parent directory".to_string())?;
        let left_id  = self.id << 1;
        let right_id = self.id << 1 | 1;
        let left  = Self::spawn_node(left_id,  base, self.daemon_bin.clone())?;
        let right = Self::spawn_node(right_id, base, self.daemon_bin.clone())?;
        Ok((left, right))
    }
}

impl Drop for SchedulerHandle {
    fn drop(&mut self) {
        if let Ok(mut stream) = UnixStream::connect(&self.socket_path) {
            let _ = writeln!(stream, "QUIT");
        }
        let _ = fs::remove_file(&self.socket_path);
        let _ = self.process.wait();
    }
}

/// STATUS 応答の1行をパースして (id, cmd) を返す
///
/// フォーマット: `"{:04}  {:22}  cmd [after:...] [owner:...]  /workdir"`
fn parse_status_line(line: &str) -> Option<(u64, String)> {
    if line.len() < 30 { return None; }
    let id: u64 = line[..4].trim().parse().ok()?;
    let rest = &line[30..];
    let cmd = if let Some(pos) = rest.rfind("  /") {
        rest[..pos].trim().to_string()
    } else {
        rest.trim().to_string()
    };
    let cmd = if let Some(pos) = cmd.find(" [after:") {
        cmd[..pos].trim().to_string()
    } else { cmd };
    let cmd = if let Some(pos) = cmd.find(" [owner:") {
        cmd[..pos].trim().to_string()
    } else { cmd };
    Some((id, cmd))
}

/// XNOR 減数分裂マージ
///
/// a と b のジョブキューを統合した新スケジューラーを返す。
/// a と b が兄弟ノード（`a.id ^ 1 == b.id`）の場合、マージ結果は
/// 共通の親ノード（`a.id >> 1`）として配置される。
///
/// XNOR 多様性: popcount(!(count_a ^ count_b)) 個のダミージョブ
/// (`owner=__diversity__`, `sleep 0`) を挿入してエントロピーを保つ。
/// a・b はこの関数内で消費（drop）される。
pub fn xnor_merge(
    a: SchedulerHandle,
    b: SchedulerHandle,
) -> Result<SchedulerHandle, String> {
    let jobs_a = a.get_jobs()
        .map_err(|e| format!("a の STATUS 取得失敗: {}", e))?;
    let jobs_b = b.get_jobs()
        .map_err(|e| format!("b の STATUS 取得失敗: {}", e))?;

    let count_a = jobs_a.len() as u64;
    let count_b = jobs_b.len() as u64;

    let base       = a.socket_path.parent()
        .ok_or_else(|| "socket_path has no parent".to_string())?;
    let daemon_bin = a.daemon_bin.clone();

    // 兄弟ノード（a.id ^ 1 == b.id）なら共通の親 ID を使用する。
    // 非兄弟の場合は衝突を避けるため専用カウンタから ID を発行する。
    let merge_id = if a.id ^ 1 == b.id || b.id ^ 1 == a.id {
        a.id.min(b.id) >> 1
    } else {
        next_merge_id()
    };

    let merged = SchedulerHandle::spawn_node(merge_id, base, daemon_bin)?;

    for (_, cmd) in &jobs_a {
        merged.submit_job(cmd)
            .map_err(|e| format!("a ジョブ再投入失敗: {}", e))?;
    }
    for (_, cmd) in &jobs_b {
        merged.submit_job(cmd)
            .map_err(|e| format!("b ジョブ再投入失敗: {}", e))?;
    }

    let xnor_val        = !(count_a ^ count_b);
    let diversity_count = xnor_val.count_ones() as u64;

    eprintln!(
        "[xnor_merge] id={}←({},{})  a_jobs={} b_jobs={} xnor_bits={} → diversity_jobs={}",
        merge_id, a.id, b.id, count_a, count_b, xnor_val, diversity_count
    );

    if diversity_count > 0 {
        merged.create_owner("__diversity__")
            .map_err(|e| format!("__diversity__ オーナー作成失敗: {}", e))?;
        for _ in 0..diversity_count {
            merged.submit_job("--owner __diversity__ sleep 0")
                .map_err(|e| format!("diversity ジョブ投入失敗: {}", e))?;
        }
    }

    drop(a);
    drop(b);

    Ok(merged)
}
