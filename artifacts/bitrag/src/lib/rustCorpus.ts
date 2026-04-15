export interface RustSnippet {
  id: string;
  code: string;
  description: string;
  tags: string[];
}

export const RUST_CORPUS: RustSnippet[] = [
  // ── 構造体定義 ──────────────────────────────────────────────
  {
    id: "r001",
    code: `struct Point {
    x: f64,
    y: f64,
}`,
    description: "基本的な構造体定義",
    tags: ["struct", "basic"],
  },
  {
    id: "r002",
    code: `#[derive(Debug, Clone, PartialEq)]
struct Rectangle {
    width: f64,
    height: f64,
}

impl Rectangle {
    fn area(&self) -> f64 {
        self.width * self.height
    }
}`,
    description: "derive付き構造体とimplブロック",
    tags: ["struct", "impl", "derive", "method"],
  },
  {
    id: "r003",
    code: `struct Stack<T> {
    elements: Vec<T>,
}

impl<T> Stack<T> {
    fn new() -> Self {
        Stack { elements: Vec::new() }
    }
    fn push(&mut self, item: T) {
        self.elements.push(item);
    }
    fn pop(&mut self) -> Option<T> {
        self.elements.pop()
    }
}`,
    description: "ジェネリック構造体Stack",
    tags: ["struct", "generics", "impl", "option"],
  },
  {
    id: "r004",
    code: `struct Node<T> {
    value: T,
    next: Option<Box<Node<T>>>,
}`,
    description: "再帰的なノード構造体（Box使用）",
    tags: ["struct", "generics", "box", "option", "recursive"],
  },
  {
    id: "r005",
    code: `#[derive(Debug, Serialize, Deserialize)]
struct Config {
    host: String,
    port: u16,
    timeout_ms: u64,
    retries: u32,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            host: "localhost".to_string(),
            port: 8080,
            timeout_ms: 5000,
            retries: 3,
        }
    }
}`,
    description: "設定構造体とDefaultトレイト実装",
    tags: ["struct", "impl", "trait", "default", "serde"],
  },

  // ── traitとimpl ────────────────────────────────────────────
  {
    id: "r010",
    code: `trait Animal {
    fn name(&self) -> &str;
    fn sound(&self) -> &str;
    fn describe(&self) -> String {
        format!("{} says {}", self.name(), self.sound())
    }
}`,
    description: "トレイト定義とデフォルトメソッド",
    tags: ["trait", "default-method"],
  },
  {
    id: "r011",
    code: `trait Shape {
    fn area(&self) -> f64;
    fn perimeter(&self) -> f64;
}

impl Shape for Rectangle {
    fn area(&self) -> f64 { self.width * self.height }
    fn perimeter(&self) -> f64 { 2.0 * (self.width + self.height) }
}

impl Shape for Circle {
    fn area(&self) -> f64 { std::f64::consts::PI * self.radius * self.radius }
    fn perimeter(&self) -> f64 { 2.0 * std::f64::consts::PI * self.radius }
}`,
    description: "複数型へのトレイト実装",
    tags: ["trait", "impl", "polymorphism"],
  },
  {
    id: "r012",
    code: `trait Summary {
    fn summarize(&self) -> String;
}

fn notify(item: &impl Summary) {
    println!("Breaking news! {}", item.summarize());
}

fn notify_generic<T: Summary>(item: &T) {
    println!("Breaking news! {}", item.summarize());
}`,
    description: "トレイト境界とimpl Trait構文",
    tags: ["trait", "impl-trait", "generics", "bounds"],
  },
  {
    id: "r013",
    code: `trait Drawable: Sized {
    fn draw(&self);
}

trait Resizable: Drawable {
    fn resize(&mut self, factor: f64);
}`,
    description: "トレイトの継承",
    tags: ["trait", "inheritance", "sized"],
  },
  {
    id: "r014",
    code: `impl fmt::Display for Point {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "({}, {})", self.x, self.y)
    }
}`,
    description: "DisplayトレイトのカスタムImpl",
    tags: ["trait", "impl", "display", "fmt", "lifetime"],
  },

  // ── イテレーターチェーン ────────────────────────────────────
  {
    id: "r020",
    code: `let evens: Vec<i32> = (1..=10)
    .filter(|x| x % 2 == 0)
    .collect();`,
    description: "filter + collect イテレーター基本",
    tags: ["iterator", "filter", "collect"],
  },
  {
    id: "r021",
    code: `let squares: Vec<i32> = vec![1, 2, 3, 4, 5]
    .iter()
    .map(|x| x * x)
    .collect();`,
    description: "map変換イテレーター",
    tags: ["iterator", "map", "collect"],
  },
  {
    id: "r022",
    code: `let sum: i32 = (1..=100).sum();
let product: i64 = (1..=10).map(|x| x as i64).product();`,
    description: "sum と product アグリゲーター",
    tags: ["iterator", "sum", "product", "fold"],
  },
  {
    id: "r023",
    code: `let result: Vec<String> = words
    .iter()
    .filter(|w| w.len() > 3)
    .map(|w| w.to_uppercase())
    .take(5)
    .collect();`,
    description: "filter + map + take チェーン",
    tags: ["iterator", "filter", "map", "take", "collect"],
  },
  {
    id: "r024",
    code: `let flattened: Vec<i32> = vec![vec![1, 2], vec![3, 4], vec![5]]
    .into_iter()
    .flatten()
    .collect();`,
    description: "flatten でネストしたVecを平坦化",
    tags: ["iterator", "flatten", "collect"],
  },
  {
    id: "r025",
    code: `let pairs: Vec<(usize, &str)> = names
    .iter()
    .enumerate()
    .filter(|(i, _)| i % 2 == 0)
    .map(|(i, name)| (i, *name))
    .collect();`,
    description: "enumerate + filter + map",
    tags: ["iterator", "enumerate", "filter", "map"],
  },
  {
    id: "r026",
    code: `let total = data
    .iter()
    .fold(0, |acc, x| acc + x);`,
    description: "fold でアキュムレーター",
    tags: ["iterator", "fold"],
  },
  {
    id: "r027",
    code: `let mut iter = vec![1, 2, 3].into_iter().peekable();
while let Some(&val) = iter.peek() {
    if val > 2 { break; }
    iter.next();
}`,
    description: "Peekableイテレーターの使用",
    tags: ["iterator", "peekable"],
  },
  {
    id: "r028",
    code: `let zipped: Vec<_> = names.iter()
    .zip(scores.iter())
    .filter(|(_, &s)| s >= 60)
    .collect();`,
    description: "zip + filter で複数コレクション結合",
    tags: ["iterator", "zip", "filter"],
  },

  // ── エラーハンドリング (Result / Option) ──────────────────
  {
    id: "r030",
    code: `fn divide(a: f64, b: f64) -> Result<f64, String> {
    if b == 0.0 {
        Err("Division by zero".to_string())
    } else {
        Ok(a / b)
    }
}`,
    description: "Result型を返す関数",
    tags: ["result", "error-handling"],
  },
  {
    id: "r031",
    code: `fn parse_config(s: &str) -> Result<Config, Box<dyn Error>> {
    let config: Config = serde_json::from_str(s)?;
    Ok(config)
}`,
    description: "?演算子でエラー伝播",
    tags: ["result", "error-handling", "question-mark", "box-error"],
  },
  {
    id: "r032",
    code: `fn find_user(id: u64) -> Option<User> {
    USERS.iter().find(|u| u.id == id).cloned()
}

let name = find_user(42)
    .map(|u| u.name)
    .unwrap_or_else(|| "Unknown".to_string());`,
    description: "Option の map と unwrap_or_else",
    tags: ["option", "map", "unwrap"],
  },
  {
    id: "r033",
    code: `let result = some_option
    .ok_or("value missing")?;`,
    description: "Option を Result に変換して?で伝播",
    tags: ["option", "result", "ok-or", "question-mark"],
  },
  {
    id: "r034",
    code: `match result {
    Ok(value) => println!("Got: {}", value),
    Err(e) => eprintln!("Error: {}", e),
}`,
    description: "match で Result を展開",
    tags: ["result", "match", "error-handling"],
  },
  {
    id: "r035",
    code: `use std::num::ParseIntError;

#[derive(Debug)]
enum AppError {
    Parse(ParseIntError),
    OutOfRange(i32),
}

impl From<ParseIntError> for AppError {
    fn from(e: ParseIntError) -> Self {
        AppError::Parse(e)
    }
}`,
    description: "カスタムエラー型とFromトレイト",
    tags: ["error-handling", "enum", "from", "trait"],
  },

  // ── クロージャ ─────────────────────────────────────────────
  {
    id: "r040",
    code: `let add = |a: i32, b: i32| -> i32 { a + b };
let result = add(3, 4);`,
    description: "基本クロージャ定義",
    tags: ["closure"],
  },
  {
    id: "r041",
    code: `let threshold = 10;
let is_big = |x: i32| x > threshold;
let big_numbers: Vec<i32> = numbers.into_iter().filter(|&x| is_big(x)).collect();`,
    description: "環境をキャプチャするクロージャ",
    tags: ["closure", "capture", "filter"],
  },
  {
    id: "r042",
    code: `fn apply<F: Fn(i32) -> i32>(f: F, x: i32) -> i32 {
    f(x)
}

let double = |x| x * 2;
let result = apply(double, 5);`,
    description: "高階関数とFnトレイト境界",
    tags: ["closure", "fn-trait", "higher-order"],
  },
  {
    id: "r043",
    code: `fn make_adder(n: i32) -> impl Fn(i32) -> i32 {
    move |x| x + n
}

let add5 = make_adder(5);
println!("{}", add5(3)); // 8`,
    description: "クロージャを返す関数（move）",
    tags: ["closure", "move", "impl-fn", "return"],
  },
  {
    id: "r044",
    code: `let mut count = 0;
let mut increment = || {
    count += 1;
    count
};
println!("{}", increment()); // 1
println!("{}", increment()); // 2`,
    description: "FnMutクロージャで状態変更",
    tags: ["closure", "fn-mut", "mut"],
  },

  // ── 非同期 (async/await) ───────────────────────────────────
  {
    id: "r050",
    code: `async fn fetch_data(url: &str) -> Result<String, reqwest::Error> {
    let response = reqwest::get(url).await?;
    let text = response.text().await?;
    Ok(text)
}`,
    description: "非同期HTTP GET",
    tags: ["async", "await", "result", "reqwest"],
  },
  {
    id: "r051",
    code: `#[tokio::main]
async fn main() {
    let result = fetch_data("https://example.com").await;
    match result {
        Ok(data) => println!("{}", data),
        Err(e) => eprintln!("Error: {}", e),
    }
}`,
    description: "tokio::mainエントリーポイント",
    tags: ["async", "tokio", "main"],
  },
  {
    id: "r052",
    code: `use futures::future::join_all;

async fn process_all(urls: Vec<String>) -> Vec<Result<String, reqwest::Error>> {
    let futures: Vec<_> = urls.iter()
        .map(|url| fetch_data(url))
        .collect();
    join_all(futures).await
}`,
    description: "join_allで並列非同期処理",
    tags: ["async", "futures", "join-all", "parallel"],
  },
  {
    id: "r053",
    code: `async fn with_timeout(dur: Duration) -> Result<String, tokio::time::error::Elapsed> {
    tokio::time::timeout(dur, async {
        tokio::time::sleep(Duration::from_millis(100)).await;
        "done".to_string()
    }).await
}`,
    description: "tokio::time::timeoutでタイムアウト",
    tags: ["async", "tokio", "timeout"],
  },

  // ── ライフタイム ───────────────────────────────────────────
  {
    id: "r060",
    code: `fn longest<'a>(x: &'a str, y: &'a str) -> &'a str {
    if x.len() > y.len() { x } else { y }
}`,
    description: "ライフタイム注釈付き関数",
    tags: ["lifetime", "borrow"],
  },
  {
    id: "r061",
    code: `struct Important<'a> {
    part: &'a str,
}

impl<'a> Important<'a> {
    fn level(&self) -> usize {
        self.part.len()
    }
}`,
    description: "ライフタイム付き構造体",
    tags: ["lifetime", "struct", "borrow"],
  },
  {
    id: "r062",
    code: `fn first_word(s: &str) -> &str {
    let bytes = s.as_bytes();
    for (i, &b) in bytes.iter().enumerate() {
        if b == b' ' { return &s[..i]; }
    }
    &s[..]
}`,
    description: "文字列スライスとライフタイム",
    tags: ["lifetime", "string-slice", "borrow"],
  },

  // ── パターンマッチ ─────────────────────────────────────────
  {
    id: "r070",
    code: `match x {
    1 => println!("one"),
    2 | 3 => println!("two or three"),
    4..=9 => println!("four to nine"),
    _ => println!("other"),
}`,
    description: "matchの基本パターン",
    tags: ["match", "pattern"],
  },
  {
    id: "r071",
    code: `match msg {
    Message::Quit => std::process::exit(0),
    Message::Move { x, y } => move_to(x, y),
    Message::Write(text) => println!("{}", text),
    Message::ChangeColor(r, g, b) => change_color(r, g, b),
}`,
    description: "enumバリアントのマッチ",
    tags: ["match", "enum", "pattern"],
  },
  {
    id: "r072",
    code: `if let Some(value) = map.get("key") {
    println!("found: {}", value);
} else {
    println!("not found");
}`,
    description: "if let でOptionを展開",
    tags: ["match", "if-let", "option"],
  },
  {
    id: "r073",
    code: `while let Some(top) = stack.pop() {
    println!("{}", top);
}`,
    description: "while let でスタックを消費",
    tags: ["match", "while-let", "option"],
  },
  {
    id: "r074",
    code: `let Point { x, y } = point;
let (a, b, c) = tuple;
let [first, .., last] = slice else { return; };`,
    description: "分解束縛パターン",
    tags: ["pattern", "destructure", "let-else"],
  },
  {
    id: "r075",
    code: `match value {
    n if n < 0 => println!("negative: {}", n),
    0 => println!("zero"),
    n if n % 2 == 0 => println!("positive even: {}", n),
    n => println!("positive odd: {}", n),
}`,
    description: "matchガード条件",
    tags: ["match", "guard", "pattern"],
  },

  // ── スマートポインタ / 所有権 ──────────────────────────────
  {
    id: "r080",
    code: `let b = Box::new(5);
println!("b = {}", b);`,
    description: "Boxによるヒープアロケーション",
    tags: ["box", "heap", "smart-pointer"],
  },
  {
    id: "r081",
    code: `use std::rc::Rc;
use std::cell::RefCell;

let shared = Rc::new(RefCell::new(vec![1, 2, 3]));
let clone1 = Rc::clone(&shared);
clone1.borrow_mut().push(4);`,
    description: "Rc<RefCell<T>>で共有可変状態",
    tags: ["rc", "refcell", "smart-pointer", "interior-mutability"],
  },
  {
    id: "r082",
    code: `use std::sync::{Arc, Mutex};

let counter = Arc::new(Mutex::new(0));
let handles: Vec<_> = (0..10).map(|_| {
    let c = Arc::clone(&counter);
    std::thread::spawn(move || {
        *c.lock().unwrap() += 1;
    })
}).collect();
for h in handles { h.join().unwrap(); }`,
    description: "Arc<Mutex<T>>でスレッド安全カウンター",
    tags: ["arc", "mutex", "thread", "sync"],
  },

  // ── 列挙型 ─────────────────────────────────────────────────
  {
    id: "r090",
    code: `#[derive(Debug)]
enum Direction {
    North,
    South,
    East,
    West,
}`,
    description: "基本的なenum定義",
    tags: ["enum", "basic"],
  },
  {
    id: "r091",
    code: `#[derive(Debug)]
enum Shape {
    Circle(f64),
    Rectangle(f64, f64),
    Triangle { base: f64, height: f64 },
}

impl Shape {
    fn area(&self) -> f64 {
        match self {
            Shape::Circle(r) => std::f64::consts::PI * r * r,
            Shape::Rectangle(w, h) => w * h,
            Shape::Triangle { base, height } => 0.5 * base * height,
        }
    }
}`,
    description: "データを持つenum + matchで面積計算",
    tags: ["enum", "match", "impl"],
  },
  {
    id: "r092",
    code: `enum List<T> {
    Cons(T, Box<List<T>>),
    Nil,
}

impl<T> List<T> {
    fn new() -> Self { List::Nil }
    fn push(self, val: T) -> Self {
        List::Cons(val, Box::new(self))
    }
}`,
    description: "再帰的なリストenum",
    tags: ["enum", "generics", "box", "recursive"],
  },

  // ── コレクション操作 ───────────────────────────────────────
  {
    id: "r100",
    code: `use std::collections::HashMap;

let mut scores: HashMap<String, i32> = HashMap::new();
scores.insert("Alice".to_string(), 90);
scores.entry("Bob".to_string()).or_insert(0);
*scores.entry("Alice".to_string()).or_insert(0) += 10;`,
    description: "HashMapのentry APIで更新",
    tags: ["hashmap", "collections", "entry"],
  },
  {
    id: "r101",
    code: `use std::collections::HashSet;

let a: HashSet<i32> = vec![1, 2, 3, 4].into_iter().collect();
let b: HashSet<i32> = vec![3, 4, 5, 6].into_iter().collect();
let intersection: HashSet<_> = a.intersection(&b).collect();
let union: HashSet<_> = a.union(&b).collect();`,
    description: "HashSetの集合演算（交差・和集合）",
    tags: ["hashset", "collections", "set-operations"],
  },
  {
    id: "r102",
    code: `let word_count: HashMap<&str, usize> = text
    .split_whitespace()
    .fold(HashMap::new(), |mut map, word| {
        *map.entry(word).or_insert(0) += 1;
        map
    });`,
    description: "foldで単語頻度カウント",
    tags: ["hashmap", "iterator", "fold", "collections"],
  },
  {
    id: "r103",
    code: `let mut v = vec![5, 2, 8, 1, 9, 3];
v.sort();
v.dedup();
let idx = v.binary_search(&8).unwrap_or_else(|i| i);`,
    description: "Vecのsort・dedup・binary_search",
    tags: ["vec", "sort", "search", "collections"],
  },

  // ── クレート・モジュール ────────────────────────────────────
  {
    id: "r110",
    code: `pub mod math {
    pub fn gcd(mut a: u64, mut b: u64) -> u64 {
        while b != 0 {
            let t = b;
            b = a % b;
            a = t;
        }
        a
    }
    pub fn lcm(a: u64, b: u64) -> u64 {
        a / gcd(a, b) * b
    }
}`,
    description: "pubモジュールとGCD/LCM実装",
    tags: ["module", "pub", "math"],
  },
  {
    id: "r111",
    code: `use std::io::{self, BufRead, Write};

fn main() -> io::Result<()> {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut out = io::BufWriter::new(stdout.lock());
    for line in stdin.lock().lines() {
        writeln!(out, "{}", line?)?;
    }
    Ok(())
}`,
    description: "標準入出力のバッファリング",
    tags: ["io", "stdin", "stdout", "bufio"],
  },
  {
    id: "r112",
    code: `use std::fs;
use std::io::Write;

fn write_file(path: &str, content: &str) -> std::io::Result<()> {
    let mut file = fs::File::create(path)?;
    file.write_all(content.as_bytes())?;
    Ok(())
}

fn read_file(path: &str) -> std::io::Result<String> {
    fs::read_to_string(path)
}`,
    description: "ファイル読み書き",
    tags: ["io", "fs", "file"],
  },

  // ── テスト ────────────────────────────────────────────────
  {
    id: "r120",
    code: `#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_add() {
        assert_eq!(add(2, 3), 5);
    }

    #[test]
    #[should_panic(expected = "divide by zero")]
    fn test_divide_panic() {
        divide(10, 0);
    }
}`,
    description: "ユニットテストと#[should_panic]",
    tags: ["test", "assert", "panic"],
  },
  {
    id: "r121",
    code: `#[test]
fn test_iterator_chain() {
    let result: Vec<i32> = (1..=5)
        .filter(|x| x % 2 != 0)
        .map(|x| x * x)
        .collect();
    assert_eq!(result, vec![1, 9, 25]);
}`,
    description: "イテレーターチェーンのテスト",
    tags: ["test", "iterator", "filter", "map"],
  },

  // ── マクロ ────────────────────────────────────────────────
  {
    id: "r130",
    code: `macro_rules! vec_of_strings {
    ($($x:expr),*) => {
        vec![$($x.to_string()),*]
    };
}

let v = vec_of_strings!["hello", "world", "rust"];`,
    description: "宣言マクロ macro_rules! の定義",
    tags: ["macro", "macro-rules"],
  },
  {
    id: "r131",
    code: `#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct UserId(u64);

impl fmt::Display for UserId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "user:{}", self.0)
    }
}`,
    description: "NewtypeパターンとDisplayの実装",
    tags: ["newtype", "derive", "display", "fmt"],
  },

  // ── 文字列操作 ───────────────────────────────────────────
  {
    id: "r140",
    code: `let s = String::from("hello world");
let words: Vec<&str> = s.split_whitespace().collect();
let upper = s.to_uppercase();
let replaced = s.replace("world", "rust");
let trimmed = "  spaces  ".trim();`,
    description: "文字列の基本操作",
    tags: ["string", "split", "replace", "trim"],
  },
  {
    id: "r141",
    code: `fn is_palindrome(s: &str) -> bool {
    let chars: Vec<char> = s.chars().collect();
    chars == chars.iter().rev().cloned().collect::<Vec<_>>()
}`,
    description: "文字列の回文チェック",
    tags: ["string", "iterator", "chars", "rev"],
  },
  {
    id: "r142",
    code: `let formatted = format!("{:>10} | {:<10} | {:^10}", "right", "left", "center");
let padded = format!("{:0>5}", 42); // "00042"
let hex = format!("{:#010x}", 255); // "0x000000ff"`,
    description: "フォーマット指定子と整形",
    tags: ["string", "format", "fmt"],
  },

  // ── 並行処理 ─────────────────────────────────────────────
  {
    id: "r150",
    code: `use std::thread;
use std::sync::mpsc;

let (tx, rx) = mpsc::channel();
thread::spawn(move || {
    tx.send("hello from thread").unwrap();
});
let received = rx.recv().unwrap();`,
    description: "チャネルを使ったスレッド間通信",
    tags: ["thread", "channel", "mpsc", "concurrency"],
  },
  {
    id: "r151",
    code: `use rayon::prelude::*;

let sum: i64 = (1..=1_000_000i64)
    .into_par_iter()
    .sum();`,
    description: "rayonで並列イテレーター",
    tags: ["rayon", "parallel", "iterator", "concurrency"],
  },
];
