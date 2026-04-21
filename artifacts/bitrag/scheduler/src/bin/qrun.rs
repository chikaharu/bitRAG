// qrun: qsub + qwait-mark を 1 コマンドで実行するラッパー
//
// 使い方:
//   qrun <コマンド> [引数...]
//   qrun --marker <path> <コマンド> [引数...]
//   qrun --any <コマンド> [引数...]
//   qrun --owner myexp --after 1 2 node foo.mjs
//
// qsub で受け付けられる --owner / --after もそのまま SUBMIT に転送される。
// qrun 固有のフラグ（--marker / --any）だけを事前に取り出す。
//
// 処理の流れ:
//   1. スケジューラソケットに SUBMIT を送りジョブ ID を取得
//   2. 取得した ID で qwait を実行し完了を待つ
//   3. 成否をマーカーファイルに追記する（規約: 成功=1, 失敗=-1）
//
// SCHED_SOCKET 環境変数でソケットパスを上書き可能。
//
// 終了コード:
//   0 ... ジョブが DONE(0) で完了
//   1 ... ジョブが FAILED または DONE(N>0) で完了
//   127 ... qwait バイナリが見つからない

use std::fs::OpenOptions;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::process::Command;

const DEFAULT_SOCKET_PATH: &str =
    "/home/runner/workspace/artifacts/bitrag/scheduler/scheduler.sock";
const RELEASE_QWAIT: &str =
    "/home/runner/workspace/artifacts/bitrag/scheduler/target/release/qwait";

fn effective_socket_path() -> String {
    std::env::var("SCHED_SOCKET").unwrap_or_else(|_| DEFAULT_SOCKET_PATH.to_string())
}

/// パスをパーセントエンコードする（%→%25, スペース→%20）
fn encode_path(path: &str) -> String {
    path.replace('%', "%25").replace(' ', "%20")
}

/// qwait バイナリのパスを解決する。
fn resolve_qwait() -> Option<PathBuf> {
    let release = PathBuf::from(RELEASE_QWAIT);
    if release.exists() {
        return Some(release);
    }
    if let Ok(output) = Command::new("which").arg("qwait").output() {
        if output.status.success() {
            let p = String::from_utf8_lossy(&output.stdout).trim().to_string();
            if !p.is_empty() {
                return Some(PathBuf::from(p));
            }
        }
    }
    None
}

/// スケジューラソケットからジョブ状態を取得する
fn fetch_status() -> Vec<(u64, String)> {
    let sp = effective_socket_path();
    let mut stream = match UnixStream::connect(&sp) {
        Ok(s) => s,
        Err(_) => return vec![],
    };
    let _ = writeln!(stream, "STATUS");
    let reader = BufReader::new(stream);
    let mut jobs = Vec::new();
    for line in reader.lines() {
        let l = match line {
            Ok(l) => l,
            Err(_) => break,
        };
        let t = l.trim();
        if t == "." || t.starts_with('(') {
            break;
        }
        let mut parts = t.splitn(3, "  ").filter(|s| !s.trim().is_empty());
        let id_s = parts.next().unwrap_or("").trim().to_string();
        let state = parts.next().unwrap_or("").trim().to_string();
        if let Ok(id) = id_s.parse::<u64>() {
            jobs.push((id, state));
        }
    }
    jobs
}

fn is_success_state(state: &str) -> bool {
    state == "DONE" || state == "DONE(0)"
}

fn is_finished_state(state: &str) -> bool {
    state.starts_with("DONE") || state.starts_with("FAILED")
}

fn print_usage() {
    eprintln!("使い方: qrun [--marker <path>] [--any] <コマンド> [引数...] [--marker <path>]");
    eprintln!();
    eprintln!("  ジョブをキューに投入し、完了を待ち、マーカーに結果を書く。");
    eprintln!("  qsub → qwait-mark を 1 行で実行するショートハンド。");
    eprintln!();
    eprintln!("  qrun 固有オプション（コマンドの前後どちらでも指定可能）:");
    eprintln!("    --marker <path>  マーカーファイルのパス (省略時: ./processed)");
    eprintln!("    --any            qwait を --any モードで実行する");
    eprintln!();
    eprintln!("  qsub 互換フラグ（コマンドの一部として転送される）:");
    eprintln!("    --owner <scope>  ジョブをオーナースコープに紐づける");
    eprintln!("    --after <id>...  指定ジョブ完了後に実行");
    eprintln!();
    eprintln!("  -- 区切り:");
    eprintln!("    -- 以降の引数は qrun フラグを解釈せずそのままコマンドに転送する。");
    eprintln!("    コマンド自身が --marker や --any を受け取る場合は -- を使うこと。");
    eprintln!();
    eprintln!("  例:");
    eprintln!("    qrun node experiment.mjs");
    eprintln!("    qrun --marker /tmp/done node experiment.mjs");
    eprintln!("    qrun node experiment.mjs --marker /tmp/done   # 後置も可");
    eprintln!("    qrun --any node experiment.mjs");
    eprintln!("    qrun --owner myexp --after 1 2 node foo.mjs");
    eprintln!("    qrun -- node tool.mjs --marker out.txt        # tool へ転送");
    eprintln!();
    eprintln!("  マーカー規約: 成功=1, 失敗=-1 を追記");
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();

    if args.is_empty() {
        print_usage();
        std::process::exit(1);
    }

    // ---- 引数パース ----
    //
    // --marker と --any は引数列のどこに現れても qrun フラグとして解釈する。
    // それ以外（--owner, --after, コマンド名, コマンド引数など）はコマンドとして転送する。
    //
    // ただし "--" が現れた場合はそこで解析を停止し、以降の引数はすべてコマンドとして
    // そのまま転送する（コマンド自身が --marker などを受け取る場合の逃げ口）。
    //
    // --help / -h はコマンド部分がまだ空の場合にのみ qrun のヘルプを表示する。
    // コマンド開始後に現れた場合はコマンドに転送される。

    // -- 区切り位置を検索
    let sep_pos = args.iter().position(|a| a == "--");

    // sep_pos 前の範囲を qrun フラグゾーンとして解析する
    let qrun_zone_end = sep_pos.unwrap_or(args.len());
    let qrun_zone = &args[..qrun_zone_end];

    let mut marker_path = PathBuf::from("processed");
    let mut any_mode = false;
    let mut command_args: Vec<String> = Vec::new();

    let mut i = 0;
    while i < qrun_zone.len() {
        match qrun_zone[i].as_str() {
            "--marker" => {
                i += 1;
                if i >= qrun_zone.len() {
                    eprintln!("エラー: --marker の後にパスが必要です");
                    std::process::exit(1);
                }
                marker_path = PathBuf::from(&qrun_zone[i]);
            }
            "--any" => {
                any_mode = true;
            }
            "-h" | "--help" if command_args.is_empty() => {
                // コマンド部分がまだ空の場合のみ qrun のヘルプを表示する
                print_usage();
                std::process::exit(0);
            }
            other => {
                command_args.push(other.to_string());
            }
        }
        i += 1;
    }

    // -- 以降の引数はそのままコマンドへ追加（フラグ解釈なし）
    if let Some(sep) = sep_pos {
        command_args.extend(args[sep + 1..].iter().cloned());
    }

    if command_args.is_empty() {
        eprintln!("エラー: 実行するコマンドが指定されていません");
        print_usage();
        std::process::exit(1);
    }

    let submit_args = command_args;

    // ---- ステップ1: ジョブ投入 ----
    let cwd = std::env::current_dir()
        .map(|p| encode_path(&p.to_string_lossy()))
        .unwrap_or_else(|_| encode_path("/tmp"));

    let cmd = submit_args.join(" ");
    let sp = effective_socket_path();

    eprintln!("[qrun] SUBMIT: {}", cmd);

    let mut stream = UnixStream::connect(&sp).unwrap_or_else(|_| {
        eprintln!("エラー: デーモンに接続できません (socket={})", sp);
        eprintln!("先に  ./start.sh  でデーモンを起動してください");
        std::process::exit(1);
    });

    writeln!(stream, "SUBMIT --cwd {} {}", cwd, cmd).unwrap();

    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    reader.read_line(&mut line).unwrap();
    let resp = line.trim();

    let job_id: u64 = if let Some(id_str) = resp.strip_prefix("OK ") {
        match id_str.trim().parse::<u64>() {
            Ok(id) => {
                eprintln!("[qrun] ジョブ投入完了: JOB {}", id);
                id
            }
            Err(_) => {
                eprintln!("エラー: デーモン応答からジョブ ID を解析できませんでした: {}", resp);
                std::process::exit(1);
            }
        }
    } else {
        eprintln!("エラー: デーモン応答: {}", resp);
        std::process::exit(1);
    };

    // ---- ステップ2: qwait で完了待機 ----
    let qwait_bin = resolve_qwait().unwrap_or_else(|| {
        eprintln!("エラー: qwait バイナリが見つかりません");
        eprintln!("  試行パス: {}", RELEASE_QWAIT);
        eprintln!("  または PATH 内に qwait を配置してください");
        std::process::exit(127);
    });

    let mut qwait_args: Vec<String> = Vec::new();
    if any_mode {
        qwait_args.push("--any".to_string());
    }
    qwait_args.push(job_id.to_string());

    eprintln!(
        "[qrun] qwait={} args={:?} marker={}",
        qwait_bin.display(),
        qwait_args,
        marker_path.display()
    );

    let status = Command::new(&qwait_bin)
        .args(&qwait_args)
        .status()
        .unwrap_or_else(|e| {
            eprintln!("エラー: qwait の起動に失敗しました: {}", e);
            std::process::exit(1);
        });

    let qwait_exit = status.code().unwrap_or(1);

    // ---- ステップ3: ジョブ状態確認 ----
    let jobs = fetch_status();
    let success = if qwait_exit != 0 {
        false
    } else if any_mode {
        let mut saw_success = false;
        let mut saw_finished = false;
        if let Some((_, state)) = jobs.iter().find(|(id, _)| *id == job_id) {
            if is_finished_state(state) {
                saw_finished = true;
                if is_success_state(state) {
                    saw_success = true;
                }
            }
        } else {
            saw_finished = true;
            saw_success = true;
        }
        if !saw_finished {
            true
        } else {
            saw_success
        }
    } else {
        match jobs.iter().find(|(id, _)| *id == job_id) {
            Some((_, state)) => is_success_state(state),
            None => true,
        }
    };

    // ---- ステップ4: マーカー書き込み ----
    let marker_value = if success { "1\n" } else { "-1\n" };

    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&marker_path)
        .unwrap_or_else(|e| {
            eprintln!(
                "エラー: マーカーファイルを開けません ({}): {}",
                marker_path.display(),
                e
            );
            std::process::exit(1);
        });

    file.write_all(marker_value.as_bytes()).unwrap_or_else(|e| {
        eprintln!(
            "エラー: マーカーファイルへの書き込みに失敗しました ({}): {}",
            marker_path.display(),
            e
        );
        std::process::exit(1);
    });

    eprintln!(
        "[qrun] 完了: JOB {}  マーカー={} → {}  (qwait_exit={})",
        job_id,
        marker_path.display(),
        marker_value.trim(),
        qwait_exit
    );

    let final_exit = if qwait_exit != 0 {
        qwait_exit
    } else if !success {
        1
    } else {
        0
    };

    std::process::exit(final_exit);
}
