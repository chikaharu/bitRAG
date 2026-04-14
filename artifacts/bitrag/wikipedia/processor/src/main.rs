/// Wikipedia日本語版 API コーパス取得ツール
/// Usage: wiki-corpus [--count N] [--output FILE]

use std::collections::HashSet;
use std::fs;
use std::io::Write;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

static API_BASE: &str = "https://ja.wikipedia.org/w/api.php";

fn fetch_random_titles(n: usize) -> Vec<String> {
    let url = format!(
        "{}?action=query&list=random&rnnamespace=0&rnlimit={}&format=json",
        API_BASE,
        n.min(500)
    );
    let Ok(resp) = ureq::get(&url).call() else { return vec![] };
    let Ok(json) = resp.into_json::<serde_json::Value>() else { return vec![] };
    json["query"]["random"]
        .as_array()
        .unwrap_or(&vec![])
        .iter()
        .filter_map(|v| v["title"].as_str().map(|s| s.to_string()))
        .collect()
}

fn fetch_extracts(titles: &[String]) -> Vec<String> {
    if titles.is_empty() {
        return vec![];
    }
    let joined = titles.join("|");
    let encoded = urlencoding::encode(&joined);
    let url = format!(
        "{}?action=query&titles={}&prop=extracts&exintro=1&explaintext=1&exlimit=50&format=json",
        API_BASE, encoded
    );
    let Ok(resp) = ureq::get(&url).call() else { return vec![] };
    let Ok(json) = resp.into_json::<serde_json::Value>() else { return vec![] };

    let Some(pages) = json["query"]["pages"].as_object() else { return vec![] };
    let mut out = Vec::new();
    for (_id, page) in pages {
        if let Some(extract) = page["extract"].as_str() {
            let cleaned = clean_extract(extract);
            if !cleaned.is_empty() {
                out.push(cleaned);
            }
        }
    }
    out
}

fn worker(
    rx: mpsc::Receiver<Vec<String>>,
    tx: mpsc::Sender<Vec<String>>,
) {
    for batch in rx {
        let extracts = fetch_extracts(&batch);
        let _ = tx.send(extracts);
    }
}

/// 抄録の最初の有効行を返す（1文書1行）
fn clean_extract(raw: &str) -> String {
    for line in raw.lines() {
        let l = line.trim();
        let cc = l.chars().count();
        if cc >= 15
            && cc <= 500
            && !l.starts_with("==")
            && !l.contains("曖昧さ回避")
            && !l.contains("disambiguation")
            && !l.starts_with("{{")
            && !l.starts_with("#")
        {
            return l.to_string();
        }
    }
    String::new()
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut target: usize = 3000;
    let mut output = "wikipedia/ja_corpus.txt".to_string();
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--count"  => { i += 1; target = args[i].parse().unwrap_or(3000); }
            "--output" => { i += 1; output = args[i].clone(); }
            _ => {}
        }
        i += 1;
    }

    println!("=== Wikipedia日本語版 コーパス取得 ===");
    println!("目標: {}件  出力: {}", target, output);

    if let Some(parent) = std::path::Path::new(&output).parent() {
        let _ = fs::create_dir_all(parent);
    }
    let mut file = fs::File::create(&output).expect("output file");
    let mut seen: HashSet<String> = HashSet::new();
    let mut total = 0usize;
    let mut failures = 0usize;
    let workers = 4usize;
    let (result_tx, result_rx) = mpsc::channel::<Vec<String>>();
    let mut task_txs = Vec::new();
    for _ in 0..workers {
        let (task_tx, task_rx) = mpsc::channel::<Vec<String>>();
        let tx = result_tx.clone();
        thread::spawn(move || worker(task_rx, tx));
        task_txs.push(task_tx);
    }
    drop(result_tx);
    let mut rr = 0usize;

    while total < target {
        let titles = fetch_random_titles(50);
        if titles.is_empty() {
            failures += 1;
            if failures > 10 { eprintln!("取得失敗 10回超 → 中断"); break; }
            thread::sleep(Duration::from_secs(3));
            continue;
        }

        let new_titles: Vec<String> = titles.into_iter()
            .filter(|t| !seen.contains(t))
            .collect();
        for t in &new_titles { seen.insert(t.clone()); }

        let mut sent = 0usize;
        for chunk in new_titles.chunks(50) {
            let idx = rr % workers;
            rr += 1;
            let _ = task_txs[idx].send(chunk.to_vec());
            sent += 1;
        }

        for _ in 0..sent {
            if let Ok(extracts) = result_rx.recv() {
                for ext in extracts {
                    writeln!(file, "{}", ext).expect("write");
                    total += 1;
                    if total % 100 == 0 {
                        print!("\r  取得: {}/{}", total, target);
                        let _ = std::io::stdout().flush();
                    }
                    if total >= target { break; }
                }
            }
            if total >= target { break; }
        }

        thread::sleep(Duration::from_millis(300));
    }

    println!("\n完了: {}件 → {}", total, output);

    // 統計
    let content = fs::read_to_string(&output).unwrap_or_default();
    let lines: Vec<&str> = content.lines().filter(|l| !l.is_empty()).collect();
    let cc: Vec<usize> = lines.iter().map(|l| l.chars().count()).collect();
    let total_c: usize = cc.iter().sum();
    println!("  文書数: {}  平均: {}文字  最小: {}  最大: {}",
        lines.len(),
        if lines.is_empty() { 0 } else { total_c / lines.len() },
        cc.iter().min().copied().unwrap_or(0),
        cc.iter().max().copied().unwrap_or(0),
    );
    println!("\n先頭3件:");
    for l in lines.iter().take(3) {
        let p: String = l.chars().take(80).collect();
        println!("  [{}] {}", l.chars().count(), p);
    }
}
