// qstat: キュー状態確認クライアント

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;

const SOCKET_PATH: &str = "/home/runner/workspace/artifacts/bitrag/scheduler/scheduler.sock";

fn main() {
    let mut stream = UnixStream::connect(SOCKET_PATH).unwrap_or_else(|_| {
        eprintln!("エラー: デーモンに接続できません (socket={SOCKET_PATH})");
        eprintln!("先に  ./start.sh  でデーモンを起動してください");
        std::process::exit(1);
    });

    writeln!(stream, "STATUS").unwrap();

    let mut reader = BufReader::new(stream);
    let mut line   = String::new();

    println!("┌──────────────────────────────────────────────────────────────┐");
    println!("│  bitRAG ジョブキュー                                         │");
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
