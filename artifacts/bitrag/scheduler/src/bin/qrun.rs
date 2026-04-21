// qrun: qsub + qwait-mark を 1 コマンドで実行するラッパー
//
// 使い方:
//   qrun <コマンド> [引数...]
//   qrun --marker <path> <コマンド> [引数...]
//   qrun --any <コマンド> [引数...]
//   qrun --owner myexp --after 1 2 node foo.mjs
//   qrun --parallel cmd1 ::: cmd2 ::: cmd3
//   qrun --parallel --after 1 node a.mjs ::: --after 2 node b.mjs
//   qrun --parallel --per-block-marker node a.mjs ::: node b.mjs
//
// qsub で受け付けられる --owner / --after もそのまま SUBMIT に転送される。
// qrun 固有のフラグ（--marker / --any / --parallel / --per-block-marker）だけを事前に取り出す。
//
// --parallel モードでは各 ::: ブロックの先頭に独立した --owner / --after を
// 指定できる。ブロック内の --owner / --after は qsub フラグとしてデーモンに転送
// され、残りがコマンド文字列として扱われる。
//
// 処理の流れ（通常モード）:
//   1. スケジューラソケットに SUBMIT を送りジョブ ID を取得
//   2. 取得した ID で qwait を実行し完了を待つ
//   3. 成否をマーカーファイルに追記する（規約: 成功=1, 失敗=-1）
//
// 処理の流れ（--parallel モード）:
//   1. ::: 区切りで複数コマンドに分割
//   2. 各ブロックの --owner / --after を解析し、コマンド部を分離
//   3. 各コマンドを順次 SUBMIT し、全ジョブ ID を収集
//   4. qwait <id1> <id2> ... で全ジョブ完了を一括待機
//   5a. (--per-block-marker なし) 全ジョブの成否をまとめてマーカーファイルに追記する
//   5b. (--per-block-marker あり) ブロックごとに "<値>:<job_id>" 形式で個別に追記する
//
// --per-block-marker 形式の規約（--parallel 専用）:
//   1:<job_id>   … そのブロックが DONE(0) で正常完了
//   -1:<job_id>  … そのブロックが FAILED または DONE(N>0) で失敗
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
const DEFAULT_LOG_DIR: &str =
    "/home/runner/workspace/artifacts/bitrag/scheduler/logs";
const RELEASE_QWAIT: &str =
    "/home/runner/workspace/artifacts/bitrag/scheduler/target/release/qwait";

fn effective_socket_path() -> String {
    std::env::var("SCHED_SOCKET").unwrap_or_else(|_| DEFAULT_SOCKET_PATH.to_string())
}

fn effective_log_dir() -> String {
    std::env::var("SCHED_LOG_DIR").unwrap_or_else(|_| DEFAULT_LOG_DIR.to_string())
}

/// パスをパーセントエンコードする（%→%25, スペース→%20）
fn encode_path(path: &str) -> String {
    path.replace('%', "%25").replace(' ', "%20")
}

/// qwait バイナリのパスを解決する。
/// 優先順位:
///   1. 環境変数 QRUN_QWAIT_BIN（テスト用にモック qwait を差し込めるようにする）
///   2. RELEASE_QWAIT 固定パス
///   3. PATH 内の qwait（which qwait）
fn resolve_qwait() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("QRUN_QWAIT_BIN") {
        if !p.is_empty() {
            let pb = PathBuf::from(p);
            if pb.exists() {
                return Some(pb);
            }
        }
    }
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

/// 1 つのコマンド文字列をスケジューラに投入してジョブ ID を返す。
/// submit_flags には "--owner <scope>" や "--after <id1> <id2>" 等を含められる。
fn submit_job(cwd: &str, submit_flags: &str, cmd: &str) -> u64 {
    let sp = effective_socket_path();
    let flags_display = if submit_flags.is_empty() {
        String::new()
    } else {
        format!("{} ", submit_flags)
    };
    eprintln!("[qrun] SUBMIT: {}{}", flags_display, cmd);

    let mut stream = UnixStream::connect(&sp).unwrap_or_else(|_| {
        eprintln!("エラー: デーモンに接続できません (socket={})", sp);
        eprintln!("先に  ./start.sh  でデーモンを起動してください");
        std::process::exit(1);
    });

    let submit_line = if submit_flags.is_empty() {
        format!("SUBMIT --cwd {} {}\n", cwd, cmd)
    } else {
        format!("SUBMIT --cwd {} {} {}\n", cwd, submit_flags, cmd)
    };
    stream.write_all(submit_line.as_bytes()).unwrap();

    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    reader.read_line(&mut line).unwrap();
    let resp = line.trim();

    if let Some(id_str) = resp.strip_prefix("OK ") {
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
    }
}

/// ::: ブロック 1 つから抽出した per-block フラグとコマンド部
#[derive(Debug)]
struct BlockSpec {
    /// --owner <scope>
    owner: Option<String>,
    /// --after <id1> <id2> ...
    after: Vec<u64>,
    /// 実際に実行するコマンドとその引数
    cmd_parts: Vec<String>,
}

impl BlockSpec {
    /// SUBMIT に渡す "--owner xxx --after 1 2" 形式のフラグ文字列を生成する
    fn submit_flags(&self) -> String {
        let mut parts: Vec<String> = Vec::new();
        if let Some(ref o) = self.owner {
            parts.push(format!("--owner {}", o));
        }
        if !self.after.is_empty() {
            let ids: Vec<String> = self.after.iter().map(|id| id.to_string()).collect();
            parts.push(format!("--after {}", ids.join(" ")));
        }
        parts.join(" ")
    }
}

/// ブロック引数（Vec<String>）を解析して BlockSpec を返す。
/// ブロック先頭の --owner / --after は qsub フラグとして取り出し、
/// 残りをコマンド部とする。コマンド部が空の場合はエラーを返す。
fn parse_block(args: Vec<String>, block_index: usize) -> Result<BlockSpec, String> {
    let mut owner: Option<String> = None;
    let mut after: Vec<u64> = Vec::new();
    let mut cmd_parts: Vec<String> = Vec::new();
    let mut i = 0;

    while i < args.len() {
        match args[i].as_str() {
            "--owner" => {
                i += 1;
                if i >= args.len() {
                    return Err(format!(
                        "ブロック {} の --owner の後にスコープ名が必要です",
                        block_index + 1
                    ));
                }
                owner = Some(args[i].clone());
                i += 1;
            }
            "--after" => {
                i += 1;
                let before = after.len();
                while i < args.len() {
                    if let Ok(id) = args[i].parse::<u64>() {
                        after.push(id);
                        i += 1;
                    } else {
                        break;
                    }
                }
                if after.len() == before {
                    return Err(format!(
                        "ブロック {} の --after の後にジョブ ID（数値）が必要です",
                        block_index + 1
                    ));
                }
            }
            _ => {
                // コマンド部の開始：残り全てをコマンドとして取り込む
                cmd_parts = args[i..].to_vec();
                break;
            }
        }
    }

    if cmd_parts.is_empty() {
        return Err(format!(
            "ブロック {} にコマンドが指定されていません（フラグのみです）",
            block_index + 1
        ));
    }

    Ok(BlockSpec { owner, after, cmd_parts })
}

/// args を ":::" で分割して複数のブロック引数リストに返す。
/// 空セグメント（連続した ::: や先頭/末尾の :::）はエラーを返す。
fn split_parallel_commands(args: &[String]) -> Result<Vec<Vec<String>>, String> {
    let mut commands: Vec<Vec<String>> = Vec::new();
    let mut current: Vec<String> = Vec::new();
    for arg in args {
        if arg == ":::" {
            if current.is_empty() {
                return Err("::: の前後に空のコマンドセグメントがあります".to_string());
            }
            commands.push(current.clone());
            current.clear();
        } else {
            current.push(arg.clone());
        }
    }
    if current.is_empty() && !commands.is_empty() {
        return Err("::: の後にコマンドが指定されていません".to_string());
    }
    if !current.is_empty() {
        commands.push(current);
    }
    Ok(commands)
}

fn print_usage() {
    eprintln!("使い方: qrun [--marker <path>] [--any] <コマンド> [引数...] [--marker <path>]");
    eprintln!("       qrun --parallel <cmd1> ::: <cmd2> ::: <cmd3> [--marker <path>]");
    eprintln!("       qrun --parallel [--owner O] [--after ID...] <cmd1> ::: [--owner O] [--after ID...] <cmd2>");
    eprintln!("       qrun --parallel --per-block-marker <cmd1> ::: <cmd2>   # ブロックごとに個別記録");
    eprintln!();
    eprintln!("  ジョブをキューに投入し、完了を待ち、マーカーに結果を書く。");
    eprintln!("  qsub → qwait-mark を 1 行で実行するショートハンド。");
    eprintln!();
    eprintln!("  qrun 固有オプション（コマンドの前後どちらでも指定可能）:");
    eprintln!("    --marker <path>       マーカーファイルのパス (省略時: ./processed)");
    eprintln!("    --any                 qwait を --any モードで実行する");
    eprintln!("    --parallel            ::: 区切りで複数コマンドを並列投入し、全完了を待つ");
    eprintln!("    --per-block-marker    --parallel 専用: ブロックごとに \"<値>:<job_id>\" 形式で個別追記");
    eprintln!("                          省略時は全ジョブまとめて 1 または -1 の 1 行を追記（従来の動作）");
    eprintln!();
    eprintln!("  qsub 互換フラグ（コマンドの一部として転送される）:");
    eprintln!("    --owner <scope>  ジョブをオーナースコープに紐づける");
    eprintln!("    --after <id>...  指定ジョブ完了後に実行");
    eprintln!();
    eprintln!("  --parallel モードでのブロックごとのフラグ指定:");
    eprintln!("    各 ::: ブロックの先頭に --owner / --after を置くと、");
    eprintln!("    そのブロックのジョブにだけ独立して適用される。");
    eprintln!("    例: qrun --parallel --after 1 node a.mjs ::: --after 2 node b.mjs");
    eprintln!("    例: qrun --parallel --owner expA node a.mjs ::: --owner expB node b.mjs");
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
    eprintln!("    qrun --parallel node exp_a.mjs ::: node exp_b.mjs ::: node exp_c.mjs");
    eprintln!("    qrun --parallel node exp_a.mjs ::: node exp_b.mjs --marker /tmp/done");
    eprintln!("    qrun --parallel --after 1 node a.mjs ::: --after 2 node b.mjs");
    eprintln!("    qrun --parallel --owner A --after 1 node a.mjs ::: --owner B node b.mjs");
    eprintln!("    qrun --parallel --per-block-marker node a.mjs ::: node b.mjs  # 個別マーカー");
    eprintln!();
    eprintln!("  マーカー規約:");
    eprintln!("    通常モード: 成功=1, 失敗=-1 を追記");
    eprintln!("    --per-block-marker: 成功=\"1:<job_id>\", 失敗=\"-1:<job_id>\" をブロックごとに追記");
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
    // --parallel は並列投入モードを有効にし、残りの引数を ::: で分割する。
    // それ以外（--owner, --after, コマンド名, コマンド引数など）はコマンドとして転送する。
    //
    // ただし "--" が現れた場合はそこで解析を停止し、以降の引数はすべてコマンドとして
    // そのまま転送する（コマンド自身が --marker などを受け取る場合の逃げ口）。
    //
    // --help / -h はコマンド部分がまだ空の場合にのみ qrun のヘルプを表示する。
    // コマンド開始後に現れた場合はコマンドに転送される。
    //
    // --parallel モードでは ::: で分割された各ブロックの先頭に --owner / --after を
    // 指定できる。ブロック内フラグは parse_block() で解析される。

    // -- 区切り位置を検索
    let sep_pos = args.iter().position(|a| a == "--");

    // sep_pos 前の範囲を qrun フラグゾーンとして解析する
    let qrun_zone_end = sep_pos.unwrap_or(args.len());
    let qrun_zone = &args[..qrun_zone_end];

    let mut marker_path = PathBuf::from("processed");
    let mut any_mode = false;
    let mut parallel_mode = false;
    let mut per_block_marker = false;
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
            "--parallel" => {
                parallel_mode = true;
            }
            "--per-block-marker" => {
                per_block_marker = true;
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

    if per_block_marker && !parallel_mode {
        eprintln!("エラー: --per-block-marker は --parallel と組み合わせて使用する必要があります。");
        eprintln!("  例: qrun --parallel --per-block-marker node a.mjs ::: node b.mjs");
        std::process::exit(1);
    }

    // ---- cwd の取得 ----
    let cwd = std::env::current_dir()
        .map(|p| encode_path(&p.to_string_lossy()))
        .unwrap_or_else(|_| encode_path("/tmp"));

    // ---- qwait バイナリの解決（早期エラー検出）----
    let qwait_bin = resolve_qwait().unwrap_or_else(|| {
        eprintln!("エラー: qwait バイナリが見つかりません");
        eprintln!("  試行パス: {}", RELEASE_QWAIT);
        eprintln!("  または PATH 内に qwait を配置してください");
        std::process::exit(127);
    });

    if parallel_mode {
        // ================================================================
        // --parallel モード: ::: 区切りで複数コマンドを並列投入
        // ================================================================

        // --parallel と --any の組み合わせは意味的に矛盾する。
        // --any は「いずれか 1 つ完了で進む」であり、全ジョブ完了を保証しない。
        // --parallel は「全ジョブ完了後にマーカーを 1 回書く」が要件であるため禁止する。
        if any_mode {
            eprintln!("エラー: --parallel と --any は同時に指定できません。");
            eprintln!("  --parallel は全ジョブ完了を待ちますが、--any はいずれか 1 つで完了するため");
            eprintln!("  マーカーを書く時点で残りのジョブが未完了になる可能性があります。");
            std::process::exit(1);
        }

        let raw_blocks = split_parallel_commands(&command_args).unwrap_or_else(|e| {
            eprintln!("エラー: {}", e);
            eprintln!("  例: qrun --parallel node a.mjs ::: node b.mjs");
            std::process::exit(1);
        });

        if raw_blocks.is_empty() {
            eprintln!("エラー: --parallel モードですがコマンドが指定されていません");
            std::process::exit(1);
        }

        if raw_blocks.len() == 1 {
            eprintln!("警告: --parallel が指定されましたがコマンドが 1 つしかありません。");
            eprintln!("  複数コマンドは ::: で区切ってください。");
        }

        // 各ブロックの --owner / --after を解析して BlockSpec に変換する
        let blocks: Vec<BlockSpec> = raw_blocks
            .into_iter()
            .enumerate()
            .map(|(idx, args)| {
                parse_block(args, idx).unwrap_or_else(|e| {
                    eprintln!("エラー: {}", e);
                    eprintln!("  例: qrun --parallel --after 1 node a.mjs ::: --after 2 node b.mjs");
                    std::process::exit(1);
                })
            })
            .collect();

        // 全コマンドを投入してジョブ ID を収集
        let mut job_ids: Vec<u64> = Vec::new();
        for block in &blocks {
            let flags = block.submit_flags();
            let cmd = block.cmd_parts.join(" ");
            let id = submit_job(&cwd, &flags, &cmd);
            job_ids.push(id);
        }

        eprintln!(
            "[qrun] {} ジョブを並列投入しました: {:?}",
            job_ids.len(),
            job_ids
        );

        // qwait で全ジョブ完了を一括待機
        let mut qwait_args: Vec<String> = Vec::new();
        if any_mode {
            qwait_args.push("--any".to_string());
        }
        for id in &job_ids {
            qwait_args.push(id.to_string());
        }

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

        // 全ジョブの状態を確認してまとめて成否を判定
        let jobs = fetch_status();

        // ジョブ別成否を計算する（job_ids と blocks は同じ順序）
        let block_results: Vec<bool> = job_ids
            .iter()
            .map(|id| {
                match jobs.iter().find(|(jid, _)| jid == id) {
                    Some((_, state)) => is_success_state(state),
                    None => true, // キューから消えた = 完了扱い
                }
            })
            .collect();

        // ジョブ別結果サマリーを stderr に表示
        {
            fn wrap_cmd(s: &str, col_width: usize) -> Vec<String> {
                if s.is_empty() {
                    return vec![String::new()];
                }
                let chars: Vec<char> = s.chars().collect();
                let mut lines = Vec::new();
                let mut start = 0;
                while start < chars.len() {
                    let end = (start + col_width).min(chars.len());
                    lines.push(chars[start..end].iter().collect());
                    start = end;
                }
                lines
            }

            let log_dir = effective_log_dir();
            eprintln!();
            eprintln!("┌─────────────────────────────────────────────────┐");
            eprintln!("│           --parallel ジョブ結果サマリー          │");
            eprintln!("├────────┬──────────┬──────────────────────────────┤");
            eprintln!("│ JOB ID │  結果    │ コマンド                     │");
            eprintln!("├────────┼──────────┼──────────────────────────────┤");
            let mut done_count = 0usize;
            let mut failed_count = 0usize;
            let mut failed_ids: Vec<u64> = Vec::new();
            for ((id, block), &ok) in job_ids.iter().zip(blocks.iter()).zip(block_results.iter()) {
                let state_label = if ok { "DONE" } else { "FAILED" };
                if ok {
                    done_count += 1;
                } else {
                    failed_count += 1;
                    failed_ids.push(*id);
                }
                let cmd_display = block.cmd_parts.join(" ");
                let wrapped = wrap_cmd(&cmd_display, 28);
                for (line_idx, line) in wrapped.iter().enumerate() {
                    if line_idx == 0 {
                        eprintln!("│ {:>6} │ {:^8} │ {:<28} │", id, state_label, line);
                    } else {
                        eprintln!("│        │          │ {:<28} │", line);
                    }
                }
            }
            eprintln!("├────────┴──────────┴──────────────────────────────┤");
            eprintln!(
                "│  合計 {}件: 成功 {}件 / 失敗 {}件{}│",
                job_ids.len(),
                done_count,
                failed_count,
                " ".repeat(
                    49usize.saturating_sub(
                        format!("  合計 {}件: 成功 {}件 / 失敗 {}件", job_ids.len(), done_count, failed_count).len()
                    )
                )
            );
            eprintln!("└─────────────────────────────────────────────────┘");
            if !failed_ids.is_empty() {
                eprintln!();
                eprintln!("失敗ジョブのログ:");
                for fid in &failed_ids {
                    eprintln!("  less {}/job-{:04}.log", log_dir, fid);
                }
            }
            eprintln!();
        }

        let success = if qwait_exit != 0 {
            false
        } else if any_mode {
            // --any モード: いずれか 1 つが成功で完了していれば OK
            block_results.iter().any(|&ok| ok)
        } else {
            // 通常モード: 全ジョブ DONE であれば OK
            block_results.iter().all(|&ok| ok)
        };

        // マーカー書き込み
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

        if per_block_marker {
            // --per-block-marker: ブロックごとに "<値>:<job_id>" 形式で個別追記
            for (id, &ok) in job_ids.iter().zip(block_results.iter()) {
                let line = if ok {
                    format!("1:{}\n", id)
                } else {
                    format!("-1:{}\n", id)
                };
                file.write_all(line.as_bytes()).unwrap_or_else(|e| {
                    eprintln!(
                        "エラー: マーカーファイルへの書き込みに失敗しました ({}): {}",
                        marker_path.display(),
                        e
                    );
                    std::process::exit(1);
                });
            }
            eprintln!(
                "[qrun] 完了: JOBs {:?}  マーカー={} → per-block  (qwait_exit={})",
                job_ids,
                marker_path.display(),
                qwait_exit
            );
            // Additionally write separate per-block files: <marker_path>.<block_index>
            for (block_idx, (job_id, &ok)) in job_ids.iter().zip(block_results.iter()).enumerate() {
                let per_block_value = if ok { "1\n" } else { "-1\n" };
                let per_block_path = marker_path.with_extension(block_idx.to_string());
                let mut pb_file = OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(&per_block_path)
                    .unwrap_or_else(|e| {
                        eprintln!(
                            "エラー: ブロックマーカーファイルを開けません ({}): {}",
                            per_block_path.display(),
                            e
                        );
                        std::process::exit(1);
                    });
                pb_file.write_all(per_block_value.as_bytes()).unwrap_or_else(|e| {
                    eprintln!(
                        "エラー: ブロックマーカーへの書き込みに失敗しました ({}): {}",
                        per_block_path.display(),
                        e
                    );
                    std::process::exit(1);
                });
                eprintln!(
                    "[qrun] per-block marker JOB={} ブロック={} → {} → {}",
                    job_id,
                    block_idx,
                    per_block_path.display(),
                    per_block_value.trim()
                );
            }
            eprintln!(
                "[qrun] 完了: JOBs {:?}  マーカー={} → per-block  (qwait_exit={})",
                job_ids,
                marker_path.display(),
                qwait_exit
            );
        } else {
            // 従来動作: 全体の成否を 1 行で追記
            let marker_value = if success { "1\n" } else { "-1\n" };
            file.write_all(marker_value.as_bytes()).unwrap_or_else(|e| {
                eprintln!(
                    "エラー: マーカーファイルへの書き込みに失敗しました ({}): {}",
                    marker_path.display(),
                    e
                );
                std::process::exit(1);
            });
            eprintln!(
                "[qrun] 完了: JOBs {:?}  マーカー={} → {}  (qwait_exit={})",
                job_ids,
                marker_path.display(),
                marker_value.trim(),
                qwait_exit
            );
        }

        let final_exit = if qwait_exit != 0 {
            qwait_exit
        } else if !success {
            1
        } else {
            0
        };

        std::process::exit(final_exit);
    } else {
        // ================================================================
        // 通常モード（従来通り）: 1 コマンドを投入して待機
        // ================================================================
        let cmd = command_args.join(" ");

        let job_id = submit_job(&cwd, "", &cmd);

        // ---- ステップ2: qwait で完了待機 ----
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
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sv(strs: &[&str]) -> Vec<String> {
        strs.iter().map(|s| s.to_string()).collect()
    }

    // -----------------------------------------------------------------------
    // parse_block — 正常系
    // -----------------------------------------------------------------------

    #[test]
    fn parse_block_only_command() {
        let spec = parse_block(sv(&["node", "a.mjs"]), 0).unwrap();
        assert_eq!(spec.owner, None);
        assert!(spec.after.is_empty());
        assert_eq!(spec.cmd_parts, sv(&["node", "a.mjs"]));
    }

    #[test]
    fn parse_block_after_single_id() {
        let spec = parse_block(sv(&["--after", "42", "node", "a.mjs"]), 0).unwrap();
        assert_eq!(spec.owner, None);
        assert_eq!(spec.after, vec![42u64]);
        assert_eq!(spec.cmd_parts, sv(&["node", "a.mjs"]));
    }

    #[test]
    fn parse_block_after_multiple_ids() {
        let spec = parse_block(sv(&["--after", "1", "2", "3", "node", "a.mjs"]), 0).unwrap();
        assert_eq!(spec.after, vec![1u64, 2, 3]);
        assert_eq!(spec.cmd_parts, sv(&["node", "a.mjs"]));
    }

    #[test]
    fn parse_block_owner_only_flag() {
        let spec = parse_block(sv(&["--owner", "myexp", "node", "a.mjs"]), 0).unwrap();
        assert_eq!(spec.owner, Some("myexp".to_string()));
        assert!(spec.after.is_empty());
        assert_eq!(spec.cmd_parts, sv(&["node", "a.mjs"]));
    }

    #[test]
    fn parse_block_owner_and_after() {
        let spec = parse_block(
            sv(&["--owner", "expA", "--after", "10", "20", "python", "run.py"]),
            0,
        )
        .unwrap();
        assert_eq!(spec.owner, Some("expA".to_string()));
        assert_eq!(spec.after, vec![10u64, 20]);
        assert_eq!(spec.cmd_parts, sv(&["python", "run.py"]));
    }

    #[test]
    fn parse_block_after_then_owner() {
        let spec = parse_block(
            sv(&["--after", "5", "--owner", "scope1", "bash", "run.sh"]),
            0,
        )
        .unwrap();
        assert_eq!(spec.owner, Some("scope1".to_string()));
        assert_eq!(spec.after, vec![5u64]);
        assert_eq!(spec.cmd_parts, sv(&["bash", "run.sh"]));
    }

    #[test]
    fn parse_block_submit_flags_after_only() {
        let spec = parse_block(sv(&["--after", "7", "echo", "hi"]), 0).unwrap();
        assert_eq!(spec.submit_flags(), "--after 7");
    }

    #[test]
    fn parse_block_submit_flags_owner_and_after() {
        let spec = parse_block(
            sv(&["--owner", "exp", "--after", "1", "2", "echo", "hi"]),
            0,
        )
        .unwrap();
        assert_eq!(spec.submit_flags(), "--owner exp --after 1 2");
    }

    #[test]
    fn parse_block_submit_flags_empty_when_no_flags() {
        let spec = parse_block(sv(&["echo", "hello"]), 0).unwrap();
        assert_eq!(spec.submit_flags(), "");
    }

    // -----------------------------------------------------------------------
    // parse_block — 異常系
    // -----------------------------------------------------------------------

    #[test]
    fn parse_block_error_after_without_id() {
        let result = parse_block(sv(&["--after", "node", "a.mjs"]), 0);
        assert!(result.is_err(), "should fail when --after has no numeric ID");
        let msg = result.unwrap_err();
        assert!(msg.contains("--after"), "error message should mention --after: {}", msg);
    }

    #[test]
    fn parse_block_error_after_at_end_of_args() {
        let result = parse_block(sv(&["--after"]), 0);
        assert!(result.is_err(), "should fail when --after appears alone at end");
    }

    #[test]
    fn parse_block_error_owner_without_value() {
        let result = parse_block(sv(&["--owner"]), 0);
        assert!(result.is_err(), "should fail when --owner has no value");
        let msg = result.unwrap_err();
        assert!(msg.contains("--owner"), "error message should mention --owner: {}", msg);
    }

    #[test]
    fn parse_block_error_no_command() {
        let result = parse_block(sv(&["--after", "1"]), 0);
        assert!(result.is_err(), "should fail when block has no command");
        let msg = result.unwrap_err();
        assert!(
            msg.contains("コマンドが指定されていません"),
            "error message should describe missing command: {}",
            msg
        );
    }

    #[test]
    fn parse_block_error_only_owner_no_command() {
        let result = parse_block(sv(&["--owner", "exp"]), 0);
        assert!(result.is_err(), "should fail when only --owner is given with no command");
    }

    #[test]
    fn parse_block_error_block_index_in_message() {
        let result = parse_block(sv(&["--after"]), 2);
        let msg = result.unwrap_err();
        assert!(
            msg.contains('3'),
            "error message should contain 1-based block index (3): {}",
            msg
        );
    }

    // -----------------------------------------------------------------------
    // split_parallel_commands — 正常系
    // -----------------------------------------------------------------------

    #[test]
    fn split_two_blocks() {
        let args = sv(&["node", "a.mjs", ":::", "node", "b.mjs"]);
        let blocks = split_parallel_commands(&args).unwrap();
        assert_eq!(blocks.len(), 2);
        assert_eq!(blocks[0], sv(&["node", "a.mjs"]));
        assert_eq!(blocks[1], sv(&["node", "b.mjs"]));
    }

    #[test]
    fn split_three_blocks() {
        let args = sv(&["a", ":::", "b", ":::", "c"]);
        let blocks = split_parallel_commands(&args).unwrap();
        assert_eq!(blocks.len(), 3);
        assert_eq!(blocks[0], sv(&["a"]));
        assert_eq!(blocks[1], sv(&["b"]));
        assert_eq!(blocks[2], sv(&["c"]));
    }

    #[test]
    fn split_single_block_no_separator() {
        let args = sv(&["node", "a.mjs"]);
        let blocks = split_parallel_commands(&args).unwrap();
        assert_eq!(blocks.len(), 1);
        assert_eq!(blocks[0], sv(&["node", "a.mjs"]));
    }

    #[test]
    fn split_empty_input_gives_empty_result() {
        let args: Vec<String> = vec![];
        let blocks = split_parallel_commands(&args).unwrap();
        assert!(blocks.is_empty());
    }

    // -----------------------------------------------------------------------
    // split_parallel_commands — 異常系（空セグメント）
    // -----------------------------------------------------------------------

    #[test]
    fn split_error_leading_separator() {
        let args = sv(&[":::", "node", "a.mjs"]);
        let result = split_parallel_commands(&args);
        assert!(result.is_err(), "leading ::: should be an error");
        let msg = result.unwrap_err();
        assert!(msg.contains(":::"), "error should mention :::: {}", msg);
    }

    #[test]
    fn split_error_trailing_separator() {
        let args = sv(&["node", "a.mjs", ":::"]);
        let result = split_parallel_commands(&args);
        assert!(result.is_err(), "trailing ::: should be an error");
    }

    #[test]
    fn split_error_consecutive_separators() {
        let args = sv(&["node", "a.mjs", ":::", ":::", "node", "b.mjs"]);
        let result = split_parallel_commands(&args);
        assert!(result.is_err(), "consecutive ::: should be an error");
    }

    // -----------------------------------------------------------------------
    // encode_path
    // -----------------------------------------------------------------------

    #[test]
    fn encode_path_no_special_chars() {
        assert_eq!(encode_path("/home/user/project"), "/home/user/project");
    }

    #[test]
    fn encode_path_space() {
        assert_eq!(encode_path("/home/my project"), "/home/my%20project");
    }

    #[test]
    fn encode_path_multiple_spaces() {
        assert_eq!(encode_path("a b c"), "a%20b%20c");
    }

    #[test]
    fn encode_path_percent_sign() {
        assert_eq!(encode_path("/tmp/100%done"), "/tmp/100%25done");
    }

    #[test]
    fn encode_path_percent_and_space() {
        assert_eq!(encode_path("/tmp/50% done"), "/tmp/50%25%20done");
    }

    #[test]
    fn encode_path_already_encoded_sequence_is_double_encoded() {
        // encode_path is not idempotent: a literal "%20" becomes "%2520"
        assert_eq!(encode_path("/tmp/%20"), "/tmp/%2520");
    }

    #[test]
    fn encode_path_empty_string() {
        assert_eq!(encode_path(""), "");
    }

    // -----------------------------------------------------------------------
    // is_success_state
    // -----------------------------------------------------------------------

    #[test]
    fn is_success_state_done_bare() {
        assert!(is_success_state("DONE"));
    }

    #[test]
    fn is_success_state_done_zero() {
        assert!(is_success_state("DONE(0)"));
    }

    #[test]
    fn is_success_state_done_nonzero_is_failure() {
        assert!(!is_success_state("DONE(1)"));
        assert!(!is_success_state("DONE(2)"));
        assert!(!is_success_state("DONE(127)"));
    }

    #[test]
    fn is_success_state_failed_is_not_success() {
        assert!(!is_success_state("FAILED"));
    }

    #[test]
    fn is_success_state_pending_states_are_not_success() {
        assert!(!is_success_state("PENDING"));
        assert!(!is_success_state("RUNNING"));
        assert!(!is_success_state(""));
    }

    // -----------------------------------------------------------------------
    // is_finished_state
    // -----------------------------------------------------------------------

    #[test]
    fn is_finished_state_done_bare() {
        assert!(is_finished_state("DONE"));
    }

    #[test]
    fn is_finished_state_done_zero() {
        assert!(is_finished_state("DONE(0)"));
    }

    #[test]
    fn is_finished_state_done_nonzero() {
        assert!(is_finished_state("DONE(1)"));
        assert!(is_finished_state("DONE(127)"));
    }

    #[test]
    fn is_finished_state_failed() {
        assert!(is_finished_state("FAILED"));
    }

    #[test]
    fn is_finished_state_pending_states_are_not_finished() {
        assert!(!is_finished_state("PENDING"));
        assert!(!is_finished_state("RUNNING"));
        assert!(!is_finished_state(""));
    }

    // -----------------------------------------------------------------------
    // BlockSpec::submit_flags — additional edge cases
    // -----------------------------------------------------------------------

    #[test]
    fn submit_flags_only_owner() {
        let spec = BlockSpec {
            owner: Some("myexp".to_string()),
            after: vec![],
            cmd_parts: vec!["echo".to_string()],
        };
        assert_eq!(spec.submit_flags(), "--owner myexp");
    }

    #[test]
    fn submit_flags_only_after_multiple_ids() {
        let spec = BlockSpec {
            owner: None,
            after: vec![1, 2, 3],
            cmd_parts: vec!["echo".to_string()],
        };
        assert_eq!(spec.submit_flags(), "--after 1 2 3");
    }

    #[test]
    fn submit_flags_owner_and_after() {
        let spec = BlockSpec {
            owner: Some("expB".to_string()),
            after: vec![10, 20],
            cmd_parts: vec!["echo".to_string()],
        };
        assert_eq!(spec.submit_flags(), "--owner expB --after 10 20");
    }

    #[test]
    fn submit_flags_no_owner_no_after() {
        let spec = BlockSpec {
            owner: None,
            after: vec![],
            cmd_parts: vec!["echo".to_string()],
        };
        assert_eq!(spec.submit_flags(), "");
    }

    // -----------------------------------------------------------------------
    // per-block marker — パス生成
    // -----------------------------------------------------------------------

    #[test]
    fn per_block_marker_path_block0() {
        // processed.0 が生成されること
        let base = PathBuf::from("processed");
        let p0 = base.with_extension("0");
        assert_eq!(p0, PathBuf::from("processed.0"));
    }

    #[test]
    fn per_block_marker_path_block1() {
        let base = PathBuf::from("processed");
        let p1 = base.with_extension("1");
        assert_eq!(p1, PathBuf::from("processed.1"));
    }

    #[test]
    fn per_block_marker_path_custom_base() {
        // カスタムマーカーパスでもブロックインデックスが正しく付与されること
        let base = PathBuf::from("/tmp/my_marker");
        let p2 = base.with_extension("2");
        assert_eq!(p2, PathBuf::from("/tmp/my_marker.2"));
    }

    #[test]
    fn per_block_marker_paths_all_blocks_distinct() {
        // 複数ブロックのパスが全て異なること
        let base = PathBuf::from("processed");
        let paths: Vec<PathBuf> = (0..5).map(|i| base.with_extension(i.to_string())).collect();
        let expected: Vec<PathBuf> = (0..5)
            .map(|i| PathBuf::from(format!("processed.{}", i)))
            .collect();
        assert_eq!(paths, expected);
    }

    #[test]
    fn per_block_marker_path_existing_extension() {
        // ベースパスに既存の拡張子がある場合、with_extension でそれが置換される
        let base = PathBuf::from("processed.marker");
        let p0 = base.with_extension("0");
        // Rust の with_extension は既存の拡張子を置換する
        assert_eq!(p0, PathBuf::from("processed.0"));
    }

    // -----------------------------------------------------------------------
    // --per-block-marker: --parallel との組み合わせ (引数分割ロジックを利用)
    // -----------------------------------------------------------------------

    #[test]
    fn split_parallel_used_with_per_block_marker_args() {
        // --per-block-marker は qrun フラグであり、コマンドブロックには含まれない想定。
        // split_parallel_commands はコマンド側だけを扱うため、
        // ブロックに --per-block-marker が混入しないことを検証する。
        let cmd_args = sv(&["node", "a.mjs", ":::", "node", "b.mjs"]);
        let blocks = split_parallel_commands(&cmd_args).unwrap();
        assert_eq!(blocks.len(), 2);
        assert_eq!(blocks[0], sv(&["node", "a.mjs"]));
        assert_eq!(blocks[1], sv(&["node", "b.mjs"]));
    }
}
