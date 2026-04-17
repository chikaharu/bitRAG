// qclone: バイナリツリースケジューラー起動ツール
//
// 使い方:
//   qclone [--depth N]
//
// ノード ID 体系（バイナリヒープ形式）:
//   depth=1 → 葉 ID: 2, 3
//   depth=2 → 葉 ID: 4, 5, 6, 7
//   depth=N → 葉 ID: [1<<N, (1<<(N+1))-1]
//
// 葉 ID だけ分かれば:
//   depth    = 63 - id.leading_zeros()
//   path     = id ^ (1 << depth)  // 0=左, 1=右 のビット列
//   sibling  = id ^ 1
//   parent   = id >> 1
//   socket   = scheduler-node-{id}.sock

#[path = "../scheduler_handle.rs"]
mod scheduler_handle;
use scheduler_handle::SchedulerHandle;

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

const DEFAULT_SOCKET_PATH: &str =
    "/home/runner/workspace/artifacts/bitrag/scheduler/scheduler.sock";

static QUIT_REQUESTED: AtomicBool = AtomicBool::new(false);

extern "C" fn handle_sig(_: libc::c_int) {
    QUIT_REQUESTED.store(true, Ordering::Relaxed);
}

fn daemon_bin_path() -> PathBuf {
    let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("bitrag-sched"));
    let dir = exe.parent().unwrap_or_else(|| std::path::Path::new("."));
    let candidate = dir.join("bitrag-sched");
    if candidate.exists() { candidate } else { PathBuf::from("bitrag-sched") }
}

fn base_dir() -> PathBuf {
    std::env::var("SCHED_SOCKET")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from(DEFAULT_SOCKET_PATH))
        .parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| PathBuf::from("."))
}

/// 再帰的に clone_pair() を呼び、2^depth 個のリーフを返す。
///
/// - depth=0: handle がリーフ — ソケットパスを stdout に出力して保持
/// - depth>0: clone_pair() で左右の子を生成し、親を drop してから各子を再帰展開
///
/// ID から直接トポロジーを復元できる:
///   depth(id)  = 63 - id.leading_zeros()
///   path(id)   = id ^ (1 << depth(id))    // ビット列: 0=左, 1=右
fn build_tree(handle: SchedulerHandle, depth: usize) -> Vec<SchedulerHandle> {
    if depth == 0 {
        let id   = handle.id;
        let d    = handle.depth();
        let path = handle.path_bits();
        // stdout: ソケットパスのみ（パーサブル）
        println!("{}", handle.socket_path.display());
        // stderr: トポロジー情報（人間向け）
        eprintln!("[qclone] leaf id={} depth={} path={:0>width$b}  {}",
            id, d, path, handle.socket_path.display(), width = d as usize);
        return vec![handle];
    }

    let (left, right) = match handle.clone_pair() {
        Ok(pair) => pair,
        Err(e) => {
            eprintln!("[qclone] clone_pair 失敗 (id={}): {}", handle.id, e);
            std::process::exit(1);
        }
    };
    // 親は2子に分裂したので drop
    drop(handle);

    let mut leaves = build_tree(left,  depth - 1);
    leaves.extend(build_tree(right, depth - 1));
    leaves
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut depth = 1usize;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--depth" => {
                i += 1;
                if let Some(v) = args.get(i) {
                    depth = v.parse().unwrap_or_else(|_| {
                        eprintln!("エラー: --depth の値が不正です: {}", v);
                        std::process::exit(1);
                    });
                }
            }
            other => {
                eprintln!("エラー: 不明な引数 '{}'", other);
                eprintln!("使い方: qclone [--depth N]");
                std::process::exit(1);
            }
        }
        i += 1;
    }

    if depth > 10 {
        eprintln!("エラー: depth は 10 以下にしてください（{}個のリーフ上限）", 1usize << 10);
        std::process::exit(1);
    }

    let daemon_bin = daemon_bin_path();
    let base       = base_dir();
    let leaf_count = 1usize << depth;

    eprintln!("[qclone] depth={} → {}個のリーフ (ID範囲 {}..{})",
        depth, leaf_count, 1usize << depth, (1usize << (depth + 1)) - 1);
    eprintln!("[qclone] daemon={}", daemon_bin.display());

    // ルート（ID=1）を起動し、再帰的に clone_pair() でツリーを構築
    let root = match SchedulerHandle::spawn_root(&base, daemon_bin) {
        Ok(h) => h,
        Err(e) => {
            eprintln!("[qclone] ルート起動失敗: {}", e);
            std::process::exit(1);
        }
    };

    let leaves = build_tree(root, depth);

    eprintln!("[qclone] {}個のリーフ稼働中。Ctrl-C で終了します。", leaves.len());

    unsafe {
        libc::signal(libc::SIGINT,  handle_sig as libc::sighandler_t);
        libc::signal(libc::SIGTERM, handle_sig as libc::sighandler_t);
    }

    loop {
        std::thread::sleep(std::time::Duration::from_millis(500));
        if QUIT_REQUESTED.load(Ordering::Relaxed) { break; }
    }

    eprintln!("[qclone] 全スケジューラーをシャットダウン中...");
    drop(leaves);
    eprintln!("[qclone] クリーンアップ完了");
}
