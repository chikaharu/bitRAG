// qstat: キュー状態確認クライアント
//
// 使い方:
//   qstat                  全ジョブ表示
//   qstat --owner <name>   オーナー内ジョブのみ表示
//
// 完了待ち:  qwait <id>  /  qwait-mark <id> [marker_path] (推奨)
//
// SCHED_SOCKET 環境変数で接続先ソケットを上書き可能（qclone のリーフ指定に使用）

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;

const DEFAULT_SOCKET_PATH: &str =
    "/home/runner/workspace/artifacts/bitrag/scheduler/scheduler.sock";

fn effective_socket_path() -> String {
    std::env::var("SCHED_SOCKET").unwrap_or_else(|_| DEFAULT_SOCKET_PATH.to_string())
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();

    let owner_filter: Option<String> = {
        let mut it = args.iter();
        if it.next().map_or(false, |a| a == "--owner") {
            it.next().cloned()
        } else {
            None
        }
    };

    let sp = effective_socket_path();
    let mut stream = UnixStream::connect(&sp).unwrap_or_else(|_| {
        eprintln!("エラー: デーモンに接続できません (socket={})", sp);
        eprintln!("先に  ./start.sh  でデーモンを起動してください");
        std::process::exit(1);
    });

    let cmd = if let Some(ref owner) = owner_filter {
        format!("STATUS --owner {}", owner)
    } else {
        "STATUS".to_string()
    };
    writeln!(stream, "{}", cmd).unwrap();

    let mut reader = BufReader::new(stream);
    let mut line   = String::new();

    let title = if let Some(ref owner) = owner_filter {
        format!("bitRAG ジョブキュー [owner={}]", owner)
    } else {
        "bitRAG ジョブキュー".to_string()
    };

    println!("┌──────────────────────────────────────────────────────────────────────────────────┐");
    println!("│  {:<78}│", title);
    println!("├──────┬──────────────────────┬──────────────────────────────────────────────────┤");
    println!("│  ID  │  状態                │  コマンド / ワークディレクトリ                   │");
    println!("├──────┼──────────────────────┼──────────────────────────────────────────────────┤");

    let mut any = false;
    loop {
        line.clear();
        if reader.read_line(&mut line).unwrap_or(0) == 0 { break; }
        let trimmed = line.trim();
        if trimmed == "." { break; }
        if trimmed.starts_with('(') {
            println!("│  {:<78}│", "(キューが空です)");
        } else {
            any = true;
            let mut fields = trimmed.splitn(3, "  ");
            let id_s    = fields.next().unwrap_or("").trim();
            let state_s = fields.next().unwrap_or("").trim();
            let rest_s  = fields.next().unwrap_or("").trim();

            let (cmd_s, workdir_s) = if let Some(idx) = rest_s.rfind("  ") {
                (rest_s[..idx].trim(), rest_s[idx..].trim())
            } else {
                (rest_s, "")
            };

            let workdir_short = std::path::Path::new(workdir_s)
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or(workdir_s);

            println!("│  {:<4}  │  {:<20}  │  {:<48}  │", id_s, state_s, cmd_s);
            if !workdir_short.is_empty() {
                println!("│        │                      │  wd: {:<44}  │", workdir_short);
            }
        }
    }
    if !any {
        println!("│  {:<78}│", "(キューが空です)");
    }
    println!("└──────────────────────────────────────────────────────────────────────────────────┘");
}
