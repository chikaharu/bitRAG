//! jarus — JApanese RUst Synthesizer
//!
//! ハイブリッド日本語→Rust コード生成パイプライン:
//!
//!   ① Cerebras（LLM）で日本語クエリ → Rust キーワード展開
//!      "ハッシュマップで文字列を数える"
//!        → "use std::collections::HashMap struct fn main insert get"
//!
//!   ② E103-0000 ベースの bitRAG 検索（whitened cos_D スコアリング）
//!      IDF² 対角行列 D による空間等方化:
//!        cos_D(q,s) = ⟨q,s⟩_D / √(G_qq · G_ss)   — $\cos_D$
//!      整数近似: cos_ppm = inner × PPM / isqrt(G_qq × G_ss)
//!
//!   ③ greedy 合成ループ + rustc --emit=metadata 検証
//!
//! 使い方（ワークスペースルートから）:
//!   export CEREBRAS_API_KEY="..."
//!   ./target/release/jarus --query "ハッシュマップで文字列を数える"
//!   ./target/release/jarus --query "..." --top-k 5 --no-llm
//!   ./target/release/jarus --batch  # サンプルクエリ一括実行

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const PASS_DIR:    &str = "artifacts/bitrag/dataset-rustc-ui/pass";
const RESULTS_DIR: &str = "artifacts/bitrag/experiment-106-0000/results";
const NGRAM:       usize = 3;
const TOP_K_USE:   usize = 6;
const TOP_K_TYPE:  usize = 3;
const TOP_K_FN:    usize = 3;
const MAX_SYNTH_ITER: usize = 20;
const PPM: u64 = 1_000_000;

// ── 1. 日本語→Rust キーワード展開（Cerebras LLM） ───────────────────────────

/// Cerebras API (OpenAI 互換) へ HTTPS 接続せず、HTTP/1.1 で直接呼び出す。
/// TLS は std にないため、実用時は reqwest 等を使う代わりに
/// ここでは環境変数 JARUS_KEYWORDS で手動バイパスも可能にしてある。
///
/// 実際の通信は openssl s_client / curl 相当を子プロセスで実行する方式にする
/// （deps ゼロ制約を保ちながら HTTPS を通す最小実装）。
fn expand_query_with_llm(ja_query: &str, api_key: &str) -> Result<String, String> {
    let prompt = format!(
        "Convert the following Japanese description to English Rust keywords for code search. \
Output ONLY space-separated keywords, nothing else. No explanation, no punctuation, no newlines. \
Include Rust type names, trait names, std library paths, fn, struct, enum as relevant.\n\
Japanese: {ja_query}\nKeywords:"
    );

    // curl コマンドで Cerebras API を呼び出す（TLS 対応、deps ゼロ）
    let body = format!(
        r#"{{"model":"llama3.1-8b","messages":[{{"role":"user","content":{content}}}],"max_tokens":120,"temperature":0}}"#,
        content = serde_json_string(&prompt),
    );

    let output = Command::new("curl")
        .args([
            "-sS",
            "-X", "POST",
            "https://api.cerebras.ai/v1/chat/completions",
            "-H", "Content-Type: application/json",
            "-H", &format!("Authorization: Bearer {api_key}"),
            "--max-time", "20",
            "-d", &body,
        ])
        .output()
        .map_err(|e| format!("curl 実行失敗: {e}"))?;

    if !output.status.success() {
        return Err(format!("curl error: {}", String::from_utf8_lossy(&output.stderr)));
    }

    let resp = String::from_utf8_lossy(&output.stdout);
    extract_content_from_response(&resp)
}

/// 最小限の JSON 文字列エスケープ（deps ゼロ）
fn serde_json_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"'  => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c    => out.push(c),
        }
    }
    out.push('"');
    out
}

/// OpenAI 互換レスポンス JSON から choices[0].message.content を抽出する。
/// 最小限の手書きパーサ（serde 不使用）。
fn extract_content_from_response(json: &str) -> Result<String, String> {
    // "content": "..." を探す（最初の出現）
    let marker = "\"content\":";
    let pos = json.find(marker)
        .ok_or_else(|| format!("content フィールドが見つかりません: {}", &json[..json.len().min(200)]))?;
    let after = json[pos + marker.len()..].trim_start();
    if !after.starts_with('"') {
        return Err(format!("content が文字列でない: {}", &after[..after.len().min(100)]));
    }
    let mut result = String::new();
    let mut chars = after[1..].chars();
    loop {
        match chars.next() {
            None => break,
            Some('\\') => {
                match chars.next() {
                    Some('"')  => result.push('"'),
                    Some('\\') => result.push('\\'),
                    Some('n')  => result.push('\n'),
                    Some('r')  => result.push('\r'),
                    Some('t')  => result.push('\t'),
                    Some(c)    => { result.push('\\'); result.push(c); }
                    None       => break,
                }
            }
            Some('"') => break,
            Some(c)   => result.push(c),
        }
    }
    // 最初の行だけ取得（LLM が余分な説明を出した場合に備える）
    let first_line = result.lines().next().unwrap_or("").trim();
    // "キーワード:" / "Keywords:" プレフィックスを除去
    let cleaned = if let Some(colon) = first_line.find(':') {
        first_line[colon+1..].trim().to_string()
    } else {
        first_line.to_string()
    };
    // 括弧・日本語など非ASCII をスペースに置換してキーワードのみ残す
    let ascii_only: String = cleaned.chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == ':' { c } else { ' ' })
        .collect();
    let kw = ascii_only.split_whitespace().collect::<Vec<_>>().join(" ");
    if kw.is_empty() { return Err("LLM からキーワードが得られませんでした".to_string()); }
    Ok(kw)
}

// ── 2. トークナイザ（E103-0000 と同一） ────────────────────────────────────

fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf29ce4_84222325;
    for &b in bytes { h ^= b as u64; h = h.wrapping_mul(0x100000001b3); }
    h
}

#[inline(always)]
fn sign_of(tok: u64) -> i64 { if tok & 1 == 0 { 1 } else { -1 } }

fn tokens_of(bytes: &[u8]) -> Vec<u64> {
    if bytes.len() < NGRAM { return Vec::new(); }
    let mut seen: BTreeSet<u64> = BTreeSet::new();
    for w in bytes.windows(NGRAM) { seen.insert(fnv1a64(w)); }
    seen.into_iter().collect()
}

// ── 3. IDF² builder ─────────────────────────────────────────────────────────

struct IdfBuilder { df: HashMap<u64, u32>, n_docs: u32 }

impl IdfBuilder {
    fn new() -> Self { Self { df: HashMap::new(), n_docs: 0 } }
    fn add_doc(&mut self, tokens: &[u64]) {
        self.n_docs += 1;
        for &t in tokens { *self.df.entry(t).or_insert(0) += 1; }
    }
    fn finalize(&self) -> HashMap<u64, u64> {
        let mut idf2 = HashMap::with_capacity(self.df.len());
        for (&t, &d) in &self.df {
            let ratio = (self.n_docs / d.max(1)).max(1);
            let lg = ratio.ilog2().max(1) as u64;
            idf2.insert(t, lg * lg);
        }
        idf2
    }
}

// ── 4. isqrt（Newton–Raphson, E145 参照） ───────────────────────────────────

fn isqrt(n: u128) -> u128 {
    if n == 0 { return 0; }
    if n < 4  { return 1; }
    let mut x = n;
    let mut y = (x + 1) / 2;
    while y < x { x = y; y = (x + n / x) / 2; }
    x
}

/// whitened cosine $\cos_D$ in PPM scale（整数, float 不使用）
fn cosine_d_ppm(inner: u64, gram_q: u64, gram_s: u64) -> u64 {
    if gram_q == 0 || gram_s == 0 { return 0; }
    let denom = isqrt((gram_q as u128) * (gram_s as u128));
    if denom == 0 { return 0; }
    let num = (inner as u128) * (PPM as u128);
    (num / denom) as u64
}

// ── 5. スニペット型 ─────────────────────────────────────────────────────────

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum Kind { Use, Type, Fn }

#[derive(Clone)]
struct Snippet {
    kind:      Kind,
    text:      String,
    tokens:    Vec<u64>,
    has_main:  bool,
    gram_diag: u64,
}

// ── 6. Item splitter（E103-0000 と同一） ────────────────────────────────────

fn detect_kind(bytes: &[u8], mut i: usize) -> Option<Kind> {
    loop {
        let w = peek_word(bytes, i);
        if w.is_empty() { return None; }
        match w.as_str() {
            "pub" => {
                i += w.len();
                while i < bytes.len() && (bytes[i] as char).is_whitespace() { i += 1; }
                if i < bytes.len() && bytes[i] == b'(' {
                    let mut depth = 0;
                    while i < bytes.len() {
                        if bytes[i] == b'(' { depth += 1; }
                        else if bytes[i] == b')' { depth -= 1; i += 1; if depth == 0 { break; } else { continue; } }
                        i += 1;
                    }
                }
                while i < bytes.len() && (bytes[i] as char).is_whitespace() { i += 1; }
            }
            "unsafe" | "async" | "default" | "extern" => {
                i += w.len();
                while i < bytes.len() && (bytes[i] as char).is_whitespace() { i += 1; }
                if i < bytes.len() && bytes[i] == b'"' {
                    i += 1;
                    while i < bytes.len() && bytes[i] != b'"' { i += 1; }
                    if i < bytes.len() { i += 1; }
                    while i < bytes.len() && (bytes[i] as char).is_whitespace() { i += 1; }
                }
            }
            "const" | "static" => {
                let after = i + w.len();
                let mut j = after;
                while j < bytes.len() && (bytes[j] as char).is_whitespace() { j += 1; }
                if peek_word(bytes, j) == "fn" { return Some(Kind::Fn); }
                return Some(Kind::Type);
            }
            "use"    => return Some(Kind::Use),
            "fn"     => return Some(Kind::Fn),
            "struct" | "enum" | "trait" | "impl" | "type" | "mod" | "union" =>
                return Some(Kind::Type),
            _ => return None,
        }
    }
}

fn peek_word(bytes: &[u8], i: usize) -> String {
    let mut j = i;
    while j < bytes.len() {
        let c = bytes[j];
        if c.is_ascii_alphanumeric() || c == b'_' { j += 1; } else { break; }
    }
    std::str::from_utf8(&bytes[i..j]).unwrap_or("").to_string()
}

fn split_items(src: &str, source_path: &str) -> Vec<Snippet> {
    let bytes = src.as_bytes();
    let mut items = Vec::new();
    let mut depth: i32 = 0;
    let mut start: Option<usize> = None;
    let mut start_kind: Option<Kind> = None;
    let mut in_lc = false;
    let mut in_bc: i32 = 0;
    let mut in_str = false;
    let mut i = 0usize;
    while i < bytes.len() {
        let c = bytes[i];
        if in_lc { if c == b'\n' { in_lc = false; } i += 1; continue; }
        if in_bc > 0 {
            if c == b'/' && i+1<bytes.len() && bytes[i+1]==b'*' { in_bc+=1; i+=2; continue; }
            if c == b'*' && i+1<bytes.len() && bytes[i+1]==b'/' { in_bc-=1; i+=2; continue; }
            i += 1; continue;
        }
        if in_str {
            if c == b'\\' && i+1<bytes.len() { i+=2; continue; }
            if c == b'"' { in_str = false; }
            i += 1; continue;
        }
        if c==b'/' && i+1<bytes.len() && bytes[i+1]==b'/' { in_lc=true; i+=2; continue; }
        if c==b'/' && i+1<bytes.len() && bytes[i+1]==b'*' { in_bc=1; i+=2; continue; }
        if c==b'"' { in_str=true; i+=1; continue; }
        if c == b'\'' {
            let mut j = i+1; let mut found = None;
            while j<bytes.len() && j<i+8 {
                if bytes[j]==b'\'' { found=Some(j); break; }
                if bytes[j]==b'\n' { break; }
                j+=1;
            }
            if let Some(eq)=found { i=eq+1; continue; }
            i+=1; continue;
        }
        if c==b'{' { depth+=1; i+=1; continue; }
        if c==b'}' {
            depth-=1; i+=1;
            if depth<=0 {
                depth=0;
                if let (Some(s),Some(k))=(start,start_kind) {
                    if k!=Kind::Use { push_snippet(&mut items,k,&src[s..i],source_path); start=None; start_kind=None; }
                }
            }
            continue;
        }
        if c==b';' && depth==0 {
            if let (Some(s),Some(k))=(start,start_kind) {
                push_snippet(&mut items,k,&src[s..i+1],source_path); start=None; start_kind=None;
            }
            i+=1; continue;
        }
        if depth==0 && start.is_none() {
            if c==b'#' {
                let mut j=i+1;
                if j<bytes.len()&&bytes[j]==b'!' { j+=1; }
                if j<bytes.len()&&bytes[j]==b'[' {
                    let mut bd=1; j+=1;
                    while j<bytes.len()&&bd>0 { match bytes[j] { b'['=> bd+=1, b']'=> bd-=1, _=>{} } j+=1; }
                    i=j; continue;
                }
            }
            if let Some(k)=detect_kind(bytes,i) { start=Some(i); start_kind=Some(k); }
        }
        i+=1;
    }
    items
}

fn push_snippet(items: &mut Vec<Snippet>, kind: Kind, text: &str, _source: &str) {
    let trimmed = text.trim();
    if trimmed.is_empty() { return; }
    let toks = tokens_of(trimmed.as_bytes());
    let has_main = kind==Kind::Fn && (trimmed.contains("fn main(")||trimmed.contains("fn main ("));
    items.push(Snippet { kind, text: trimmed.to_string(), tokens: toks, has_main, gram_diag: 0 });
}

fn fill_gram_diag(corpus: &mut Vec<Snippet>, idf2: &HashMap<u64, u64>) {
    for s in corpus.iter_mut() {
        s.gram_diag = s.tokens.iter().map(|t| idf2.get(t).copied().unwrap_or(0)).sum();
    }
}

// ── 7. コーパスロード ────────────────────────────────────────────────────────

fn load_corpus() -> Vec<Snippet> {
    let mut all = Vec::new();
    let mut paths: Vec<PathBuf> = fs::read_dir(PASS_DIR)
        .unwrap_or_else(|e| panic!("JARUS FATAL: cannot read {PASS_DIR}: {e}"))
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("rs"))
        .collect();
    paths.sort();
    for p in &paths {
        let src = match fs::read_to_string(p) { Ok(s) => s, Err(_) => continue };
        let cleaned: String = src.lines()
            .filter(|l| { let t=l.trim_start(); !t.starts_with("//~")&&!t.starts_with("//@") })
            .collect::<Vec<_>>().join("\n");
        all.extend(split_items(&cleaned, p.to_string_lossy().as_ref()));
    }
    all
}

// ── 8. whitened cos_D 検索 ─────────────────────────────────────────────────

struct Hit<'a> { cos_ppm: u64, density_x1k: u64, snip: &'a Snippet }

fn topk_per_kind<'a>(query: &str,
                     idf2: &HashMap<u64, u64>,
                     corpus: &'a [Snippet],
                     top_k_use: usize,
                     top_k_type: usize,
                     top_k_fn: usize) -> Vec<Hit<'a>> {
    let qtoks: BTreeSet<u64> = tokens_of(query.as_bytes()).into_iter().collect();
    let gram_q: u64 = qtoks.iter().map(|t| idf2.get(t).copied().unwrap_or(0)).sum();
    let mut by_kind: BTreeMap<Kind, Vec<Hit<'a>>> = BTreeMap::new();
    for k in [Kind::Use, Kind::Type, Kind::Fn] { by_kind.insert(k, Vec::new()); }
    for s in corpus {
        let inner: u64 = s.tokens.iter()
            .filter(|t| qtoks.contains(t))
            .map(|t| {
                let sp: i64 = sign_of(*t) * sign_of(*t); // sgn(q_t)·sgn(s_t) = +1
                idf2.get(t).copied().unwrap_or(0) * (sp as u64)
            })
            .sum();
        if inner == 0 { continue; }
        let cos_ppm = cosine_d_ppm(inner, gram_q, s.gram_diag);
        if cos_ppm == 0 { continue; }
        let denom = (s.tokens.len() as u64).max(1);
        let density = cos_ppm.saturating_mul(1000) / denom;
        by_kind.get_mut(&s.kind).unwrap().push(Hit { cos_ppm, density_x1k: density, snip: s });
    }
    let mut out = Vec::new();
    for (k, mut v) in by_kind {
        v.sort_by(|a,b| b.density_x1k.cmp(&a.density_x1k)
            .then_with(||a.snip.text.len().cmp(&b.snip.text.len()))
            .then_with(||b.cos_ppm.cmp(&a.cos_ppm)));
        let cap = match k { Kind::Use=>top_k_use, Kind::Type=>top_k_type, Kind::Fn=>top_k_fn };
        for h in v.into_iter().take(cap) { out.push(h); }
    }
    out
}

// ── 9. 合成 + greedy drop ──────────────────────────────────────────────────

fn synthesize_from(selected: &[&Snippet], ja_query: &str, kw: &str) -> String {
    let mut uses:      std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    let mut types:     Vec<String> = Vec::new();
    let mut fns:       Vec<String> = Vec::new();
    let mut seen:      std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    let mut have_main = false;
    for s in selected {
        if !seen.insert(s.text.clone()) { continue; }
        match s.kind {
            Kind::Use  => { uses.insert(s.text.clone()); }
            Kind::Type => { types.push(s.text.clone()); }
            Kind::Fn   => {
                if s.has_main { if have_main { continue; } have_main = true; }
                fns.push(s.text.clone());
            }
        }
    }
    let mut out = String::new();
    out.push_str(&format!("// jarus synthesized — 日本語: {ja_query}\n"));
    out.push_str(&format!("// LLM keywords: {kw}\n"));
    out.push_str("#![allow(warnings)]\n\n");
    for u in &uses  { out.push_str(u); out.push('\n'); }
    if !uses.is_empty() { out.push('\n'); }
    for t in &types { out.push_str(t); out.push_str("\n\n"); }
    for f in &fns   { out.push_str(f); out.push_str("\n\n"); }
    if !have_main { out.push_str("fn main() {}\n"); }
    out
}

fn synthesize_greedy<'a>(hits: &[Hit<'a>], out_path: &Path, work_dir: &Path,
                          ja_query: &str, kw: &str)
    -> (String, Vec<&'a Snippet>, bool, String, usize)
{
    let mut active: Vec<&Snippet> = hits.iter().map(|h| h.snip).collect();
    let mut last_stderr = String::new();
    let mut iters = 0usize;
    loop {
        iters += 1;
        let src = synthesize_from(&active, ja_query, kw);
        fs::write(out_path, &src)
            .unwrap_or_else(|e| panic!("JARUS FATAL: write {}: {e}", out_path.display()));
        let (ok, stderr) = rustc_check(out_path, work_dir);
        last_stderr = stderr;
        if ok { return (src, active, true, last_stderr, iters); }
        if iters >= MAX_SYNTH_ITER { return (src, active, false, last_stderr, iters); }
        let mut drop_idx: Option<usize> = None;
        for (idx, s) in active.iter().enumerate().rev() {
            if s.kind==Kind::Type || (s.kind==Kind::Fn && !s.has_main) { drop_idx=Some(idx); break; }
        }
        if drop_idx.is_none() {
            for (idx, s) in active.iter().enumerate().rev() {
                if s.kind==Kind::Use { drop_idx=Some(idx); break; }
            }
        }
        if drop_idx.is_none() {
            for (idx, s) in active.iter().enumerate().rev() {
                if s.kind==Kind::Fn && s.has_main { drop_idx=Some(idx); break; }
            }
        }
        match drop_idx {
            Some(i) => { active.remove(i); }
            None    => return (src, active, false, last_stderr, iters),
        }
    }
}

fn rustc_check(src_path: &Path, work_dir: &Path) -> (bool, String) {
    let _ = fs::create_dir_all(work_dir);
    let stem = src_path.file_stem().and_then(|s| s.to_str()).unwrap_or("jarus");
    let crate_name = format!("jarus_{}", stem.replace('-', "_"));
    let out = Command::new("rustc")
        .args(["--edition", "2021", "--crate-type", "bin", "-A", "warnings", "--emit=metadata"])
        .arg("--out-dir").arg(work_dir)
        .arg("--crate-name").arg(&crate_name)
        .arg(src_path)
        .output();
    if let Ok(entries) = fs::read_dir(work_dir) {
        for e in entries.flatten() {
            let p = e.path();
            if let Some(ext) = p.extension().and_then(|s| s.to_str()) {
                if matches!(ext, "rmeta"|"rlib"|"d") { let _ = fs::remove_file(&p); }
            }
        }
    }
    match out {
        Ok(o) => (o.status.success(), String::from_utf8_lossy(&o.stderr).to_string()),
        Err(e) => (false, format!("rustc spawn error: {e}")),
    }
}

// ── 10. パイプライン（メイン処理） ──────────────────────────────────────────

struct RunResult {
    ja_query:  String,
    kw:        String,
    rustc_ok:  bool,
    iters:     usize,
    kept_u:    usize,
    kept_t:    usize,
    kept_f:    usize,
    out_path:  PathBuf,
}

fn run_query(ja_query: &str,
             name: &str,
             api_key: Option<&str>,
             idf2: &HashMap<u64, u64>,
             corpus: &[Snippet],
             work_dir: &Path,
             top_k: Option<usize>) -> RunResult {
    let _ = fs::create_dir_all(RESULTS_DIR);
    let top_k_fn   = top_k.unwrap_or(TOP_K_FN);
    let top_k_type = top_k.unwrap_or(TOP_K_TYPE);
    let top_k_use  = top_k.unwrap_or(TOP_K_USE);

    // ① LLM でキーワード展開
    let kw = if let Some(key) = api_key {
        eprintln!("[jarus] ① LLM キーワード展開中...");
        match expand_query_with_llm(ja_query, key) {
            Ok(k) => {
                eprintln!("[jarus]   → {k}");
                k
            }
            Err(e) => {
                eprintln!("[jarus]   LLM 失敗: {e}  → 日本語をそのまま使用");
                ja_query.to_string()
            }
        }
    } else {
        eprintln!("[jarus] ① LLM スキップ（--no-llm）→ 日本語クエリをそのまま使用");
        ja_query.to_string()
    };

    // ② bitRAG 検索（whitened cos_D）
    eprintln!("[jarus] ② bitRAG 検索: kw={kw:?}");
    let hits = topk_per_kind(&kw, idf2, corpus, top_k_use, top_k_type, top_k_fn);
    eprintln!("[jarus]   hits: use={} type={} fn={}",
        hits.iter().filter(|h| h.snip.kind==Kind::Use).count(),
        hits.iter().filter(|h| h.snip.kind==Kind::Type).count(),
        hits.iter().filter(|h| h.snip.kind==Kind::Fn).count(),
    );

    // ③ 合成 + rustc 検証
    let out_path = PathBuf::from(RESULTS_DIR).join(format!("synth_{name}.rs"));
    eprintln!("[jarus] ③ 合成 + rustc 検証 → {}", out_path.display());
    let (_src, kept, ok, stderr, iters) =
        synthesize_greedy(&hits, &out_path, work_dir, ja_query, &kw);
    let kept_u = kept.iter().filter(|s| s.kind==Kind::Use).count();
    let kept_t = kept.iter().filter(|s| s.kind==Kind::Type).count();
    let kept_f = kept.iter().filter(|s| s.kind==Kind::Fn).count();

    if !ok {
        let sp = out_path.with_extension("stderr.txt");
        let _ = fs::write(&sp, &stderr);
        eprintln!("[jarus]   rustc 失敗 → stderr: {}", sp.display());
    }

    RunResult { ja_query: ja_query.to_string(), kw, rustc_ok: ok, iters, kept_u, kept_t, kept_f, out_path }
}

// ── 11. サンプルクエリ（バッチモード） ─────────────────────────────────────

const SAMPLE_QUERIES: &[(&str, &str)] = &[
    ("q1_hashmap",   "HashMapを使って文字列の出現回数を数える"),
    ("q2_trait",     "Displayトレイトを実装した構造体を定義する"),
    ("q3_iter",      "イテレータでベクタをフィルタして合計を求める"),
    ("q4_enum",      "エラー型としてenumを使いResult型で返す"),
    ("q5_lifetime",  "ライフタイムを持つ構造体とメソッドを定義する"),
    ("q6_thread",    "スレッドを生成してチャネルでメッセージを送る"),
];

// ── 12. CLI ─────────────────────────────────────────────────────────────────

struct Cli {
    query:   Option<String>,
    name:    String,
    no_llm:  bool,
    batch:   bool,
    top_k:   Option<usize>,
}

fn parse_cli() -> Cli {
    let mut args = std::env::args().skip(1);
    let mut query:  Option<String> = None;
    let mut name   = "output".to_string();
    let mut no_llm = false;
    let mut batch  = false;
    let mut top_k: Option<usize> = None;
    while let Some(a) = args.next() {
        match a.as_str() {
            "--query"|"-q" => { query = Some(args.next().expect("--query requires value")); }
            "--name"|"-n"  => { name  = args.next().expect("--name requires value"); }
            "--top-k"      => { top_k = Some(args.next().expect("--top-k requires value").parse().expect("数値")); }
            "--no-llm"     => { no_llm = true; }
            "--batch"      => { batch = true; }
            "--help"|"-h"  => {
                eprintln!(
                    "jarus — JApanese RUst Synthesizer\n\
                     usage:\n  \
                       jarus --query \"<日本語>\" [--name slug] [--no-llm] [--top-k N]\n  \
                       jarus --batch   # サンプルクエリ一括実行\n\n\
                     env:\n  CEREBRAS_API_KEY — LLM キーワード展開に使用\n"
                );
                std::process::exit(0);
            }
            other => { eprintln!("JARUS: 未知の引数 {other}"); std::process::exit(1); }
        }
    }
    Cli { query, name, no_llm, batch, top_k }
}

fn main() {
    let _ = fs::create_dir_all(RESULTS_DIR);
    let cli = parse_cli();

    eprintln!("[jarus] コーパスロード中: {PASS_DIR}");
    let mut corpus = load_corpus();
    eprintln!("[jarus] corpus: {} snippets", corpus.len());
    let mut idfb = IdfBuilder::new();
    for s in &corpus { idfb.add_doc(&s.tokens); }
    let idf2 = idfb.finalize();
    fill_gram_diag(&mut corpus, &idf2);
    eprintln!("[jarus] vocab: {} tokens", idf2.len());

    let api_key_val = std::env::var("CEREBRAS_API_KEY").ok();
    let api_key = if cli.no_llm { None } else { api_key_val.as_deref() };

    let work_dir = std::env::temp_dir().join("jarus_rustc");
    let _ = fs::create_dir_all(&work_dir);

    if let Some(q) = cli.query {
        let r = run_query(&q, &cli.name, api_key, &idf2, &corpus, &work_dir, cli.top_k);
        let mark = if r.rustc_ok { "✓" } else { "✗" };
        println!(
            "[jarus RESULT] rustc={mark}  iters={}  kept(u/t/f)={}/{}/{}  out={}",
            r.iters, r.kept_u, r.kept_t, r.kept_f, r.out_path.display()
        );
        if !r.rustc_ok { std::process::exit(1); }
        return;
    }

    if cli.batch {
        let mut pass = 0usize;
        let mut md = String::new();
        md.push_str("# jarus バッチ結果\n\n");
        md.push_str("| # | 日本語クエリ | rustc | iters | kept(u/t/f) | LLM キーワード |\n");
        md.push_str("|---|-------------|-------|-------|-------------|----------------|\n");
        for (idx,(name,q)) in SAMPLE_QUERIES.iter().enumerate() {
            eprintln!("\n[jarus] === q{} {} ===", idx+1, q);
            let r = run_query(q, name, api_key, &idf2, &corpus, &work_dir, cli.top_k);
            if r.rustc_ok { pass += 1; }
            let mark = if r.rustc_ok { "✓" } else { "✗" };
            println!(
                "[jarus] q{}={:<16} rustc={}  iters={:>2}  kept(u/t/f)={}/{}/{}",
                idx+1, name, mark, r.iters, r.kept_u, r.kept_t, r.kept_f
            );
            md.push_str(&format!(
                "| {} | {} | {mark} | {} | {}/{}/{} | `{}` |\n",
                idx+1, q, r.iters, r.kept_u, r.kept_t, r.kept_f, r.kw
            ));
        }
        md.push_str(&format!("\n**rustc 通過率: {pass} / {}**\n", SAMPLE_QUERIES.len()));
        let result_path = PathBuf::from(RESULTS_DIR).join("batch_result.md");
        fs::write(&result_path, &md)
            .unwrap_or_else(|e| panic!("JARUS FATAL: write result: {e}"));
        println!("[jarus FINAL] rustc-pass {pass} / {}  result={}",
                 SAMPLE_QUERIES.len(), result_path.display());
        if pass == 0 { panic!("JARUS FATAL: zero queries passed"); }
        return;
    }

    eprintln!("JARUS: --query または --batch を指定してください。--help で使い方を確認。");
    std::process::exit(1);
}
