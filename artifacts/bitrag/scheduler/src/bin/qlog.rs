// qlog: ジョブログ表示クライアント
//
// 使い方:
//   qlog <job_id>

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;

const SOCKET_PATH: &str = "/home/runner/workspace/artifacts/bitrag/scheduler/scheduler.sock";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let id: u64 = args.get(0)
        .and_then(|s| s.parse().ok())
        .unwrap_or_else(|| {
            eprintln!("使い方: qlog <job_id>");
            std::process::exit(1);
        });

    let mut stream = UnixStream::connect(SOCKET_PATH).unwrap_or_else(|_| {
        eprintln!("エラー: デーモンに接続できません (socket={SOCKET_PATH})");
        std::process::exit(1);
    });

    writeln!(stream, "LOG {id}").unwrap();

    let mut reader = BufReader::new(stream);
    let mut line   = String::new();
    loop {
        line.clear();
        if reader.read_line(&mut line).unwrap_or(0) == 0 { break; }
        let trimmed = line.trim_end();
        if trimmed == "." { break; }
        println!("{trimmed}");
    }
}
