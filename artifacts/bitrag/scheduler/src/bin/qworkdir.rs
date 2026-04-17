// qworkdir: ジョブのワークディレクトリパスを表示
//
// 使い方:
//   qworkdir <job_id>
//
// SCHED_SOCKET 環境変数で接続先ソケットを上書き可能

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;

const DEFAULT_SOCKET_PATH: &str =
    "/home/runner/workspace/artifacts/bitrag/scheduler/scheduler.sock";

fn effective_socket_path() -> String {
    std::env::var("SCHED_SOCKET").unwrap_or_else(|_| DEFAULT_SOCKET_PATH.to_string())
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let id: u64 = args.get(0)
        .and_then(|s| s.parse().ok())
        .unwrap_or_else(|| {
            eprintln!("使い方: qworkdir <job_id>");
            std::process::exit(1);
        });

    let sp = effective_socket_path();
    let mut stream = UnixStream::connect(&sp).unwrap_or_else(|_| {
        eprintln!("エラー: デーモンに接続できません (socket={})", sp);
        eprintln!("先に  ./start.sh  でデーモンを起動してください");
        std::process::exit(1);
    });

    writeln!(stream, "WORKDIR {id}").unwrap();

    let mut reader = BufReader::new(stream);
    let mut line   = String::new();
    reader.read_line(&mut line).unwrap();
    let resp = line.trim();

    if resp.starts_with("ERR") {
        eprintln!("{resp}");
        std::process::exit(1);
    } else {
        println!("{resp}");
    }
}
