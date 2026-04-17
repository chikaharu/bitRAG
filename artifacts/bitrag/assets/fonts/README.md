# bitRAG 共有フォント

Rust の `plotters` から日本語ラベルを描画するための共有フォント置き場。
プロジェクト内のどのクレートも、環境変数 `BITRAG_FONT_DIR` を介してこのディレクトリを参照する。

```
BITRAG_FONT_DIR=<repo_root>/artifacts/bitrag/assets/fonts
```

## 同梱フォント

| ファイル | ファミリ | ウェイト | 用途 | ライセンス |
|---------|---------|---------|------|-----------|
| `NotoSansJP-300.ttf` | Noto Sans JP | Light (300) | 日本語サンセリフ・本文細字 | OFL 1.1 |
| `NotoSansJP-400.ttf` | Noto Sans JP | Regular (400) | 日本語サンセリフ・本文 | OFL 1.1 |
| `NotoSansJP-500.ttf` | Noto Sans JP | Medium (500) | 日本語サンセリフ・中字 | OFL 1.1 |
| `NotoSansJP-700.ttf` | Noto Sans JP | Bold (700) | 日本語サンセリフ・タイトル | OFL 1.1 |
| `NotoSansJP-900.ttf` | Noto Sans JP | Black (900) | 日本語サンセリフ・強調 | OFL 1.1 |
| `NotoSerifJP-400.ttf` | Noto Serif JP | Regular (400) | 日本語明朝・本文 | OFL 1.1 |
| `NotoSerifJP-700.ttf` | Noto Serif JP | Bold (700) | 日本語明朝・タイトル | OFL 1.1 |
| `LiberationSans-Regular.ttf` | Liberation Sans | Regular | **Helvetica 互換代替** (欧文) | OFL 1.1 |
| `LiberationSans-Bold.ttf`    | Liberation Sans | Bold    | **Helvetica 互換代替** (欧文) | OFL 1.1 |
| `LiberationSerif-Regular.ttf`| Liberation Serif| Regular | **Times New Roman 互換代替** (欧文) | OFL 1.1 |
| `LiberationSerif-Bold.ttf`   | Liberation Serif| Bold    | **Times New Roman 互換代替** (欧文) | OFL 1.1 |

合計 11 ファイル / 約 22 MB。

## Helvetica / Times New Roman の方針

Helvetica（Linotype/Monotype）と Times New Roman（Monotype）は商用プロプライエタリフォントであり
リポジトリへの再配布が禁じられているため、本プロジェクトでは **同梱しない**。

代替として、それぞれメトリクス互換の Liberation Sans / Liberation Serif を採用する:

- `Helvetica` を要求する箇所 → `LiberationSans-*.ttf` を使う
- `Times New Roman` を要求する箇所 → `LiberationSerif-*.ttf` を使う

Liberation フォントは Red Hat が後援する OFL 1.1 ライセンスのフォントで、文字幅が
それぞれ Helvetica / Times New Roman とほぼ同一に設計されている。レポートの段組や
ページ送りに依存するレイアウトでも問題なく差し替えできる。

## 取得元

| ファミリ | ソース |
|---------|-------|
| Noto Sans JP / Noto Serif JP (japanese subset) | `https://cdn.jsdelivr.net/fontsource/fonts/noto-sans-jp@latest/japanese-{w}-normal.ttf` (Fontsource パッケージ。元は Google Fonts) |
| Liberation Sans / Liberation Serif | `https://github.com/liberationfonts/liberation-fonts` (v2.1.5 リリース tarball) |

## ライセンス全文

すべての同梱フォントは **SIL Open Font License 1.1 (OFL)** で配布されている。
全文は `https://scripts.sil.org/OFL` を参照。

要点:

- 改変・再配布・商用利用すべて可
- 再配布時は OFL 全文を同梱する
- フォント単体での販売は不可
- フォント名（Reserved Font Name）の付け替えなしでの改変版頒布は不可

## Rust 側からの参照例

```rust
use std::env;
use std::fs;
use std::path::PathBuf;

fn font_path(name: &str) -> PathBuf {
    let dir = env::var("BITRAG_FONT_DIR")
        .expect("BITRAG_FONT_DIR が未設定。.replit / 起動スクリプトで設定すること");
    let p = PathBuf::from(dir).join(name);
    if !p.is_file() {
        panic!("font not found: {}", p.display()); // silent fallback 禁止
    }
    p
}

let bytes: &'static [u8] = Box::leak(
    fs::read(font_path("NotoSansJP-700.ttf")).unwrap().into_boxed_slice()
);
plotters::style::register_font("Noto Sans JP", plotters::style::FontStyle::Bold, bytes)
    .expect("register_font");
```

`plotters` で `ab_glyph` フィーチャを有効化しておくこと。
詳細なスモークテストは `artifacts/bitrag/experiment-font-smoke/` を参照。
