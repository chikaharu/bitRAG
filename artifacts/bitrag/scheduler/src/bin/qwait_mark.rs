// qwait-mark: qwait を実行し、完了後に processed マーカーに結果を追記する
//
// 使い方:
//   qwait-mark <id1> [id2 ...] [marker_path]
//   qwait-mark [--any] <id1> [id2 ...] [marker_path]
//   qwait-mark [--marker <path>] [--any] <id1> [id2 ...]
//
// - 位置引数の最後が非数値ならマーカーパスとして扱う
// - `--marker <path>` でも指定可（こちらが優先）
// - 省略時は CWD 直下の `./processed`
//
// マーカー規約:
//   1   ... 全ジョブが正常完了 (--all) / いずれかが正常完了 (--any)
//   -1  ... 失敗 (FAILED または DONE(N>0))
//
// 終了コード:
//   - qwait の終了コードをそのまま伝搬する
//   - qwait が 0 でも DONE(N>0) を検出した場合は 1 で上書き

use std::fs::OpenOptions;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::process::Command;

const RELEASE_QWAIT: &str =
    "/home/runner/workspace/artifacts/bitrag/scheduler/target/release/qwait";
const DEFAULT_SOCKET_PATH: &str =
    "/home/runner/workspace/artifacts/bitrag/scheduler/scheduler.sock";

/// qwait バイナリのパスを解決する。
/// 1. リリースビルド先が存在すればそれを使う
/// 2. なければ PATH から探す（which 経由）
fn resolve_qwait() -> Option<PathBuf> {
    let release = PathBuf::from(RELEASE_QWAIT);
    if release.exists() {
        return Some(release);
    }
    if let Ok(output) = Command::new("which").arg("qwait").output() {
        if output.status.success() {
            let p = String::from_utf8_lossy(&output.stdout).trim().to_string();
            if !p.is_empty() {
                return Some(PathBuf::from(p));
            }
        }
    }
    None
}

fn effective_socket_path() -> String {
    std::env::var("SCHED_SOCKET").unwrap_or_else(|_| DEFAULT_SOCKET_PATH.to_string())
}

/// スケジューラソケットからジョブ状態を取得する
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

/// DONE(0) または素の DONE のみ成功扱い
fn is_success_state(state: &str) -> bool {
    state == "DONE" || state == "DONE(0)"
}

/// 終了済みステート（DONE / FAILED / DONE(N)）か
fn is_finished_state(state: &str) -> bool {
    state.starts_with("DONE") || state.starts_with("FAILED")
}

fn print_usage() {
    eprintln!("使い方: qwait-mark [--marker <path>] [--any] <id1> [id2 ...] [marker_path]");
    eprintln!("  位置引数の末尾が非数値ならマーカーパスとして使用 (省略時 ./processed)");
    eprintln!("  --marker <path>  マーカーパスを明示指定（位置引数より優先）");
    eprintln!("  --any            qwait の --any モードに転送");
    eprintln!("  マーカー規約: 成功=1, 失敗=-1 を追記");
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();

    if args.is_empty() {
        print_usage();
        std::process::exit(1);
    }

    let mut explicit_marker: Option<PathBuf> = None;
    let mut qwait_args: Vec<String> = Vec::new();
    let mut positional: Vec<String> = Vec::new();
    let mut i = 0;

    while i < args.len() {
        match args[i].as_str() {
            "--marker" => {
                i += 1;
                if i >= args.len() {
                    eprintln!("エラー: --marker の後にパスが必要です");
                    std::process::exit(1);
                }
                explicit_marker = Some(PathBuf::from(&args[i]));
            }
            "--any" => {
                qwait_args.push("--any".to_string());
            }
            "-h" | "--help" => {
                print_usage();
                std::process::exit(0);
            }
            other => {
                positional.push(other.to_string());
            }
        }
        i += 1;
    }

    // 位置引数末尾が非数値ならマーカーパスとして切り出す
    let mut marker_path = explicit_marker.unwrap_or_else(|| PathBuf::from("processed"));
    if explicit_marker_was_unset(&args) {
        if let Some(last) = positional.last() {
            if last.parse::<u64>().is_err() {
                marker_path = PathBuf::from(positional.pop().unwrap());
            }
        }
    }

    // 残った位置引数 = 数値 ID
    let mut target_ids: Vec<u64> = Vec::new();
    for p in &positional {
        match p.parse::<u64>() {
            Ok(id) => {
                target_ids.push(id);
                qwait_args.push(p.clone());
            }
            Err(_) => {
                eprintln!("エラー: JOB ID として解釈できません: {}", p);
                std::process::exit(1);
            }
        }
    }

    if target_ids.is_empty() {
        eprintln!("エラー: JOB ID が指定されていません");
        print_usage();
        std::process::exit(1);
    }

    let any_mode = qwait_args.iter().any(|a| a == "--any");

    let qwait_bin = resolve_qwait().unwrap_or_else(|| {
        eprintln!("エラー: qwait バイナリが見つかりません");
        eprintln!("  試行パス: {}", RELEASE_QWAIT);
        eprintln!("  または PATH 内に qwait を配置してください");
        std::process::exit(127);
    });

    eprintln!(
        "[qwait-mark] qwait={} args={:?} marker={}",
        qwait_bin.display(),
        qwait_args,
        marker_path.display()
    );

    let status = Command::new(&qwait_bin)
        .args(&qwait_args)
        .status()
        .unwrap_or_else(|e| {
            eprintln!("エラー: qwait の起動に失敗しました: {}", e);
            std::process::exit(1);
        });

    let qwait_exit = status.code().unwrap_or(1);

    // qwait 完了後にスケジューラを再問合せして DONE(N>0) を検出する
    let jobs = fetch_status();
    let success = if qwait_exit != 0 {
        false
    } else if any_mode {
        // --any: 完了済みターゲットのうち少なくとも1つが DONE(0) なら成功
        let mut saw_success = false;
        let mut saw_finished = false;
        for &tid in &target_ids {
            if let Some((_, state)) = jobs.iter().find(|(id, _)| *id == tid) {
                if is_finished_state(state) {
                    saw_finished = true;
                    if is_success_state(state) {
                        saw_success = true;
                        break;
                    }
                }
            } else {
                // ステータスから消えた → 完了済みとみなし、qwait_exit==0 なので成功扱い
                saw_finished = true;
                saw_success = true;
                break;
            }
        }
        // ステータスが取れず判定不能な場合は qwait の判断（exit==0）に従う
        if !saw_finished { true } else { saw_success }
    } else {
        // --all: 全ターゲットが DONE(0) なら成功
        target_ids.iter().all(|&tid| {
            match jobs.iter().find(|(id, _)| *id == tid) {
                Some((_, state)) => is_success_state(state),
                // ステータスから消えた → qwait_exit==0 なので成功扱い
                None => true,
            }
        })
    };

    let marker_value = if success { "1\n" } else { "-1\n" };

    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&marker_path)
        .unwrap_or_else(|e| {
            eprintln!(
                "エラー: マーカーファイルを開けません ({}): {}",
                marker_path.display(),
                e
            );
            std::process::exit(1);
        });

    file.write_all(marker_value.as_bytes()).unwrap_or_else(|e| {
        eprintln!(
            "エラー: マーカーファイルへの書き込みに失敗しました ({}): {}",
            marker_path.display(),
            e
        );
        std::process::exit(1);
    });

    eprintln!(
        "[qwait-mark] マーカー更新: {} → {}  (qwait_exit={})",
        marker_path.display(),
        marker_value.trim(),
        qwait_exit
    );

    // qwait の終了コードをそのまま伝搬する。
    // qwait が 0 を返したが状態確認で失敗を検出した場合のみ 1 で上書き。
    let final_exit = if qwait_exit != 0 {
        qwait_exit
    } else if !success {
        1
    } else {
        0
    };

    std::process::exit(final_exit);
}

/// 元の引数列に `--marker` が含まれていなかったかどうか
fn explicit_marker_was_unset(args: &[String]) -> bool {
    !args.iter().any(|a| a == "--marker")
}
