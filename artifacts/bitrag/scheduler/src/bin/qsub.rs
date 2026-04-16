// qsub: ジョブ投入クライアント
//
// 使い方:
//   qsub "node artifacts/bitrag/experiment-49/ensemble23.mjs"
//   qsub bash -c "cd /some/dir && node foo.mjs"
//   qsub --after 1 2 node foo.mjs           ← ジョブ1,2完了後に実行
//   qsub --owner myexp node foo.mjs         ← オーナーに紐づけて投入
//   qsub --owner myexp --after 1 2 node foo.mjs

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;

const SOCKET_PATH: &str = "/home/runner/workspace/artifacts/bitrag/scheduler/scheduler.sock";

/// パスをパーセントエンコードする（%→%25, スペース→%20）
fn encode_path(path: &str) -> String {
    path.replace('%', "%25").replace(' ', "%20")
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() {
        eprintln!("使い方: qsub [--owner <scope>] [--after <id>...] <コマンド> [引数...]");
        eprintln!("  例:   qsub node artifacts/bitrag/experiment-49/ensemble23.mjs");
        eprintln!("  例:   qsub --after 1 2 node foo.mjs");
        eprintln!("  例:   qsub --owner myexp node foo.mjs");
        std::process::exit(1);
    }

    let cwd = std::env::current_dir()
        .map(|p| encode_path(&p.to_string_lossy()))
        .unwrap_or_else(|_| encode_path("/tmp"));

    // --owner と --after を含めてそのままデーモンに渡す（--cwd を追加）
    let cmd = args.join(" ");

    let mut stream = UnixStream::connect(SOCKET_PATH).unwrap_or_else(|_| {
        eprintln!("エラー: デーモンに接続できません (socket={SOCKET_PATH})");
        eprintln!("先に  ./start.sh  でデーモンを起動してください");
        std::process::exit(1);
    });

    writeln!(stream, "SUBMIT --cwd {} {}", cwd, cmd).unwrap();

    let mut reader = BufReader::new(stream);
    let mut line   = String::new();
    reader.read_line(&mut line).unwrap();
    let resp = line.trim();

    if let Some(id) = resp.strip_prefix("OK ") {
        println!("ジョブ投入完了: JOB {id}");
        println!("  状態確認: qstat");
        println!("  ログ確認: qlog {id}");
        println!("  workdir:  qworkdir {id}");
    } else {
        eprintln!("デーモン応答: {resp}");
        std::process::exit(1);
    }
}
