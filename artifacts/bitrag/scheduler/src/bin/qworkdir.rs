// qworkdir: ジョブのワークディレクトリパスを表示
//
// 使い方:
//   qworkdir <job_id>

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;

const SOCKET_PATH: &str = "/home/runner/workspace/artifacts/bitrag/scheduler/scheduler.sock";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let id: u64 = args.get(0)
        .and_then(|s| s.parse().ok())
        .unwrap_or_else(|| {
            eprintln!("使い方: qworkdir <job_id>");
            std::process::exit(1);
        });

    let mut stream = UnixStream::connect(SOCKET_PATH).unwrap_or_else(|_| {
        eprintln!("エラー: デーモンに接続できません (socket={SOCKET_PATH})");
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
