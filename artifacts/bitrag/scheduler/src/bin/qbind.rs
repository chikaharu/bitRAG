// qbind: gather操作 - 指定した複数ジョブの完了後に集約ジョブを実行
//
// 使い方:
//   qbind [--owner <name>] <id1> [<id2>...] -- <cmd>

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;

const DEFAULT_SOCKET_PATH: &str =
    "/home/runner/workspace/artifacts/bitrag/scheduler/scheduler.sock";

fn effective_socket_path() -> String {
    std::env::var("SCHED_SOCKET").unwrap_or_else(|_| DEFAULT_SOCKET_PATH.to_string())
}

fn encode_path(path: &str) -> String {
    path.replace('%', "%25").replace(' ', "%20")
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
    let raw: Vec<String> = std::env::args().skip(1).collect();
    if raw.is_empty() {
        print_usage();
        std::process::exit(1);
    }

    let cwd = std::env::current_dir()
        .map(|p| encode_path(&p.to_string_lossy()))
        .unwrap_or_else(|_| encode_path("/tmp"));

    let mut owner: Option<String> = None;
    let mut dep_ids: Vec<u64> = Vec::new();
    let mut cmd_parts: Vec<String> = Vec::new();
    let mut after_separator = false;
    let mut i = 0;

    while i < raw.len() {
        if after_separator {
            cmd_parts.push(raw[i].clone());
        } else if raw[i] == "--" {
            after_separator = true;
        } else if raw[i] == "--owner" {
            i += 1;
            if i >= raw.len() {
                eprintln!("エラー: --owner の後にオーナー名が必要です");
                std::process::exit(1);
            }
            owner = Some(raw[i].clone());
        } else if let Ok(id) = raw[i].parse::<u64>() {
            dep_ids.push(id);
        } else {
            eprintln!("エラー: '{}' はジョブIDでも '--' でもありません", raw[i]);
            print_usage();
            std::process::exit(1);
        }
        i += 1;
    }

    if !after_separator {
        eprintln!("エラー: '--' セパレータが必要です");
        print_usage();
        std::process::exit(1);
    }

    if cmd_parts.is_empty() {
        eprintln!("エラー: '--' の後にコマンドが必要です");
        std::process::exit(1);
    }

    if dep_ids.is_empty() {
        eprintln!("エラー: 少なくとも1つのジョブIDが必要です");
        std::process::exit(1);
    }

    let cmd = cmd_parts.join(" ");

    // SUBMIT --cwd <cwd> [--owner <name>] --after <ids...> <cmd>
    let mut msg = String::from("SUBMIT");
    msg.push_str(&format!(" --cwd {}", cwd));
    if let Some(ref ow) = owner {
        msg.push_str(&format!(" --owner {}", ow));
    }
    msg.push_str(" --after");
    for id in &dep_ids {
        msg.push_str(&format!(" {}", id));
    }
    msg.push(' ');
    msg.push_str(&cmd);

    let mut stream = connect();
    writeln!(stream, "{}", msg).unwrap();

    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    reader.read_line(&mut line).unwrap();
    let resp = line.trim();

    if let Some(id_str) = resp.strip_prefix("OK ") {
        let id: u64 = id_str.parse().unwrap_or(0);
        println!("gatherジョブ投入完了: JOB {:04}", id);
        println!("  依存ジョブ: {:?}", dep_ids);
        println!("  コマンド:   {}", cmd);
        if let Some(ref ow) = owner {
            println!("  オーナー:   {}", ow);
        }
        println!("  状態確認: qstat");
        println!("  ログ確認: qlog {}", id);
    } else {
        eprintln!("デーモン応答: {}", resp);
        std::process::exit(1);
    }
}

fn print_usage() {
    eprintln!("使い方: qbind [--owner <name>] <id1> [<id2>...] -- <cmd>");
    eprintln!("");
    eprintln!("  全指定ジョブ完了後に <cmd> を実行するgatherジョブを投入します");
    eprintln!("");
    eprintln!("  例:");
    eprintln!("    qbind 1 2 3 -- node merge.mjs");
    eprintln!("    qbind --owner myexp 1 2 3 -- node summarize.mjs");
}
