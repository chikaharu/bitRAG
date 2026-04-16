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
            // ステータス行フォーマット: id  state  cmd...  workdir
            // 先頭4桁がID、次のフィールドがstate、残りをまとめて表示
            let mut fields = trimmed.splitn(3, "  ");
            let id_s    = fields.next().unwrap_or("").trim();
            let state_s = fields.next().unwrap_or("").trim();
            let rest_s  = fields.next().unwrap_or("").trim();

            // workdir は rest の末尾フィールド（最後の "  " 区切り）
            let (cmd_s, workdir_s) = if let Some(idx) = rest_s.rfind("  ") {
                (rest_s[..idx].trim(), rest_s[idx..].trim())
            } else {
                (rest_s, "")
            };

            // workdir の末尾ディレクトリ名のみ表示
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
