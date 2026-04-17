// qowner: オーナー（スコープ）管理クライアント
//
// 使い方:
//   qowner create <name> [--max-parallel N]
//   qowner list
//   qowner drop <name>
//   qowner kill <name>

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;

const DEFAULT_SOCKET_PATH: &str =
    "/home/runner/workspace/artifacts/bitrag/scheduler/scheduler.sock";

fn effective_socket_path() -> String {
    std::env::var("SCHED_SOCKET").unwrap_or_else(|_| DEFAULT_SOCKET_PATH.to_string())
}

fn connect() -> UnixStream {
    let sp = effective_socket_path();
    UnixStream::connect(&sp).unwrap_or_else(|_| {
        eprintln!("エラー: デーモンに接続できません (socket={})", sp);
        eprintln!("先に  ./start.sh  でデーモンを起動してください");
        std::process::exit(1);
    })
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() {
        print_usage();
        std::process::exit(1);
    }

    match args[0].as_str() {
        "create" => cmd_create(&args[1..]),
        "list"   => cmd_list(),
        "drop"   => cmd_drop(&args[1..]),
        "kill"   => cmd_kill(&args[1..]),
        other    => {
            eprintln!("エラー: 不明なサブコマンド '{}'", other);
            print_usage();
            std::process::exit(1);
        }
    }
}

fn print_usage() {
    eprintln!("使い方:");
    eprintln!("  qowner create <name> [--max-parallel N]  オーナーを作成");
    eprintln!("  qowner list                               オーナー一覧");
    eprintln!("  qowner drop <name>                        オーナーを削除");
    eprintln!("  qowner kill <name>                        オーナー内ジョブを一括キャンセル");
}

fn cmd_create(args: &[String]) {
    if args.is_empty() {
        eprintln!("エラー: オーナー名を指定してください");
        eprintln!("  例: qowner create myexp --max-parallel 3");
        std::process::exit(1);
    }
    let name = &args[0];
    let rest = args[1..].join(" ");
    let msg = if rest.is_empty() {
        format!("OWNER CREATE {}", name)
    } else {
        format!("OWNER CREATE {} {}", name, rest)
    };

    let mut stream = connect();
    writeln!(stream, "{}", msg).unwrap();

    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    reader.read_line(&mut line).unwrap();
    let resp = line.trim();
    if resp == "OK" {
        println!("オーナー '{}' を作成しました", name);
        if rest.contains("--max-parallel") {
            println!("  設定: {}", rest);
        }
    } else {
        eprintln!("デーモン応答: {}", resp);
        std::process::exit(1);
    }
}

fn cmd_list() {
    let mut stream = connect();
    writeln!(stream, "OWNER LIST").unwrap();

    let reader = BufReader::new(stream);
    println!("┌──────────────────────────────────────────┐");
    println!("│  bitRAG オーナー一覧                     │");
    println!("├──────────────────────────────────────────┤");

    let mut any = false;
    for line in reader.lines() {
        let l = match line { Ok(l) => l, Err(_) => break };
        let t = l.trim();
        if t == "." { break; }
        if t.starts_with('(') {
            any = true;
            println!("│  (ownerなし)                             │");
        } else {
            any = true;
            println!("│  {:<40}│", t);
        }
    }
    if !any {
        println!("│  (ownerなし)                             │");
    }
    println!("└──────────────────────────────────────────┘");
}

fn cmd_drop(args: &[String]) {
    let name = args.get(0).unwrap_or_else(|| {
        eprintln!("エラー: オーナー名を指定してください");
        std::process::exit(1);
    });

    let mut stream = connect();
    writeln!(stream, "OWNER DROP {}", name).unwrap();

    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    reader.read_line(&mut line).unwrap();
    let resp = line.trim();
    if resp == "OK" {
        println!("オーナー '{}' を削除しました", name);
    } else {
        eprintln!("デーモン応答: {}", resp);
        std::process::exit(1);
    }
}

fn cmd_kill(args: &[String]) {
    let name = args.get(0).unwrap_or_else(|| {
        eprintln!("エラー: オーナー名を指定してください");
        std::process::exit(1);
    });

    let mut stream = connect();
    writeln!(stream, "OWNER KILL {}", name).unwrap();

    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    reader.read_line(&mut line).unwrap();
    let resp = line.trim();
    if resp.starts_with("OK") {
        println!("オーナー '{}': {}", name, resp);
    } else {
        eprintln!("デーモン応答: {}", resp);
        std::process::exit(1);
    }
}
