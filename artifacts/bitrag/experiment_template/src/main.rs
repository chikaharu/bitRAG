use std::env;
use std::io::{self, Write};
use std::process::ExitCode;

fn print_usage(prog: &str) {
    eprintln!("usage: {} <subcommand> [args...]", prog);
    eprintln!("subcommands:");
    eprintln!("  run     主処理を 1 回実行 (stdout に JSON 1 行を出す)");
    eprintln!("  doe     実験計画法 (因子・水準・直交配列) を JSON で列挙");
    eprintln!("  observe 直前出力ファイルを読み込んで OODA Observe ブロックを作る");
}

fn cmd_run(_args: &[String]) -> i32 {
    let stdout = io::stdout();
    let mut h = stdout.lock();
    let _ = writeln!(
        h,
        "{{\"cycle_id\":\"replace-me\",\"verdict\":\"n/a\",\"metric\":null}}"
    );
    0
}

fn cmd_doe(_args: &[String]) -> i32 {
    let stdout = io::stdout();
    let mut h = stdout.lock();
    let _ = writeln!(
        h,
        "{{\"factors\":[],\"levels\":[],\"array\":\"L4\",\"futures\":[]}}"
    );
    0
}

fn cmd_observe(_args: &[String]) -> i32 {
    let stdout = io::stdout();
    let mut h = stdout.lock();
    let _ = writeln!(h, "{{\"observed\":null,\"anomaly\":false}}");
    0
}

fn main() -> ExitCode {
    let argv: Vec<String> = env::args().collect();
    let prog = argv.first().cloned().unwrap_or_else(|| "experiment".to_string());
    if argv.len() < 2 {
        print_usage(&prog);
        return ExitCode::from(2);
    }
    let sub = argv[1].as_str();
    let rest = &argv[2..].to_vec();
    let code = match sub {
        "run" => cmd_run(rest),
        "doe" => cmd_doe(rest),
        "observe" => cmd_observe(rest),
        _ => {
            print_usage(&prog);
            2
        }
    };
    ExitCode::from(code as u8)
}
