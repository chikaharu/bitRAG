// qmap: scatter操作 - コマンドテンプレートと入力リストからN個のジョブを一括投入
//
// 使い方:
//   qmap [--owner <name>] [--after <id>...] <items> <cmd_template>
//
// <items>: ファイルパス（1行1アイテム）またはコロン区切りのインラインリスト
// <cmd_template>: {} をアイテムに置換してジョブを投入

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::fs;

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

fn submit_job(owner: Option<&str>, after: &[u64], cmd: &str, cwd: &str) -> u64 {
    let mut stream = connect();

    let mut msg = String::from("SUBMIT");
    msg.push_str(&format!(" --cwd {}", cwd));
    if let Some(ow) = owner {
        msg.push_str(&format!(" --owner {}", ow));
    }
    if !after.is_empty() {
        msg.push_str(" --after");
        for id in after {
            msg.push_str(&format!(" {}", id));
        }
    }
    msg.push(' ');
    msg.push_str(cmd);

    writeln!(stream, "{}", msg).unwrap();

    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    reader.read_line(&mut line).unwrap();
    let resp = line.trim();

    if let Some(id_str) = resp.strip_prefix("OK ") {
        id_str.parse::<u64>().unwrap_or_else(|_| {
            eprintln!("デーモン応答の解析に失敗: {}", resp);
            std::process::exit(1);
        })
    } else {
        eprintln!("デーモン応答: {}", resp);
        std::process::exit(1);
    }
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
    let mut after: Vec<u64> = Vec::new();
    let mut pos_args: Vec<String> = Vec::new();
    let mut i = 0;

    while i < raw.len() {
        match raw[i].as_str() {
            "--owner" => {
                i += 1;
                if i >= raw.len() {
                    eprintln!("エラー: --owner の後にオーナー名が必要です");
                    std::process::exit(1);
                }
                owner = Some(raw[i].clone());
            }
            "--after" => {
                i += 1;
                while i < raw.len() {
                    match raw[i].parse::<u64>() {
                        Ok(id) => { after.push(id); i += 1; }
                        Err(_) => break,
                    }
                }
                continue;
            }
            _ => {
                pos_args.push(raw[i].clone());
            }
        }
        i += 1;
    }

    if pos_args.len() < 2 {
        eprintln!("エラー: <items> と <cmd_template> が必要です");
        print_usage();
        std::process::exit(1);
    }

    let items_arg = &pos_args[0];
    let template = pos_args[1..].join(" ");

    // アイテムリストを取得
    let items: Vec<String> = if std::path::Path::new(items_arg).exists() {
        let content = fs::read_to_string(items_arg).unwrap_or_else(|e| {
            eprintln!("エラー: ファイル '{}' の読み込みに失敗: {}", items_arg, e);
            std::process::exit(1);
        });
        content.lines()
            .map(|l| l.trim().to_string())
            .filter(|l| !l.is_empty())
            .collect()
    } else if items_arg.contains(':') {
        items_arg.split(':')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect()
    } else {
        vec![items_arg.clone()]
    };

    if items.is_empty() {
        eprintln!("エラー: アイテムリストが空です");
        std::process::exit(1);
    }

    println!("qmap: {} 件のジョブを投入します", items.len());
    let mut submitted_ids: Vec<u64> = Vec::new();

    for item in &items {
        let cmd = template.replace("{}", item);
        let id = submit_job(owner.as_deref(), &after, &cmd, &cwd);
        println!("  JOB {:04}: {}", id, cmd);
        submitted_ids.push(id);
    }

    println!("\n投入完了: {} 件", submitted_ids.len());
    println!("ジョブID: {}", submitted_ids.iter().map(|id| id.to_string()).collect::<Vec<_>>().join(" "));
    println!("状態確認: qstat");
}

fn print_usage() {
    eprintln!("使い方: qmap [--owner <name>] [--after <id>...] <items> <cmd_template>");
    eprintln!("");
    eprintln!("  <items>         ファイルパス (1行1アイテム) またはコロン区切りリスト");
    eprintln!("  <cmd_template>  {{}} をアイテムに置換するコマンドテンプレート");
    eprintln!("");
    eprintln!("  例:");
    eprintln!("    qmap items.txt \"process {{}}\"");
    eprintln!("    qmap a:b:c \"echo {{}}\"");
    eprintln!("    qmap --owner myexp items.txt \"node train.mjs --data {{}}\"");
}
