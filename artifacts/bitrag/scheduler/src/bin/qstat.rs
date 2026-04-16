// qstat: キュー状態確認クライアント
//
// 使い方:
//   qstat                  全ジョブ表示
//   qstat --owner <name>   オーナー内ジョブのみ表示

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;

const SOCKET_PATH: &str = "/home/runner/workspace/artifacts/bitrag/scheduler/scheduler.sock";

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

    let mut stream = UnixStream::connect(SOCKET_PATH).unwrap_or_else(|_| {
        eprintln!("エラー: デーモンに接続できません (socket={SOCKET_PATH})");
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

    println!("┌──────────────────────────────────────────────────────────────┐");
    println!("│  {:<60}│", title);
    println!("├──────┬──────────────────────┬────────────────────────────────┤");
    println!("│  ID  │  状態                │  コマンド                      │");
    println!("├──────┼──────────────────────┼────────────────────────────────┤");

    let mut any = false;
    loop {
        line.clear();
        if reader.read_line(&mut line).unwrap_or(0) == 0 { break; }
        let trimmed = line.trim();
        if trimmed == "." { break; }
        if trimmed.starts_with('(') {
            println!("│  (キューが空です)                                            │");
        } else {
            any = true;
            println!("│  {:<60}│", trimmed);
        }
    }
    if !any {
        println!("│  (キューが空です)                                            │");
    }
    println!("└──────────────────────────────────────────────────────────────┘");
}
