# experiment-font-smoke — plotters 日本語フォント描画スモーク

`plotters` を使って **日本語＋英数字＋明朝** をすべて含む 400dpi 相当の PNG を 1 枚出力し、
共有フォントディレクトリ (`artifacts/bitrag/assets/fonts`) と `BITRAG_FONT_DIR` 環境変数経由の
明示ロード経路が機能していることを確認する。

## What & Why

これまで `experiment-79` / `experiment-80` などの plotters プロットでは、フォント未指定/未検出を
回避するためにラベルやキャプションを **すべて空文字で逃げていた**。日本語ラベルを描画しようとすると
plotters のデフォルトフォント解決 (font-kit / fontconfig 経由) が失敗してエラーになる、もしくは
無音で「豆腐 (□)」になるため、

- 共有フォント置き場 `artifacts/bitrag/assets/fonts/` を整備
- フォントは **環境変数 `BITRAG_FONT_DIR` から明示ロード** (silent fallback 禁止)
- `ab_glyph` 経由で `plotters::style::register_font()` に登録

の 3 点を本クレートで実証する。

## 出力

- `font_smoke_400dpi.png` — 3200×2400 px, 8-bit RGB

  - **キャンバスサイズの根拠**: A5 横 ≒ 8.27 in × 5.83 in。これを 400 dpi で印刷すると
    およそ `8.27 × 400 ≈ 3308`, `5.83 × 400 ≈ 2332` ピクセル。キリのよい近似値として
    `3200 × 2400 px` を採用した (実効 ≈ 387 dpi × 411 dpi)。
  - **dpi 換算根拠**: plotters の `BitMapBackend` は dpi メタを書き出さないため、
    出力 PNG はあくまで「400dpi 相当の論理キャンバス」である。プリンタや LaTeX 側で
    `\includegraphics[width=8in]{font_smoke_400dpi.png}` のように物理サイズを指定すれば
    実 dpi はそれに応じて決まる。

### 描画内容

| 要素 | フォント | サイズ | 備考 |
|------|---------|-------|------|
| タイトル | Noto Sans JP Bold | 110 | 「bitRAG — ビット演算意味空間」 |
| サブタイトル | Liberation Sans Regular (Helvetica 代替) | 64 | 「XNOR cyclic spectrum / NAND completeness」 |
| グラフキャプション | Noto Sans JP Bold | 56 | 「巡回シフト k に対する XNOR popcount 相関」 |
| 軸タイトル | Noto Sans JP Regular | 48 | 「ビット位置 k」「相関値 A[k]」 |
| 軸目盛 | Liberation Sans Regular | 36 | 数値ラベル |
| 凡例 | Liberation Sans Regular | 36 | "dummy A[k]" |
| フッター | Noto Serif JP Regular | 44 | 明朝サンプル文 |
| データ | LineSeries | — | 疑似 XNOR popcount 風波形 (k=0..512) |

## 実行手順

### 前提

`artifacts/bitrag/assets/fonts/` に以下のフォントが存在すること
(`assets/fonts/README.md` を参照)。

- `NotoSansJP-{300,400,500,700,900}.ttf`
- `NotoSerifJP-{400,700}.ttf`
- `LiberationSans-{Regular,Bold}.ttf` (Helvetica 代替)
- `LiberationSerif-{Regular,Bold}.ttf` (Times New Roman 代替)

### ビルド & 実行

```sh
# リポジトリルートから
export BITRAG_FONT_DIR="$PWD/artifacts/bitrag/assets/fonts"

cd artifacts/bitrag/experiment-font-smoke
cargo run --release
```

成功すると次のように表示される:

```
OK: wrote /home/runner/workspace/artifacts/bitrag/experiment-font-smoke/font_smoke_400dpi.png (3200x2400 px @ ~400dpi)
```

出力 PNG パスは `CARGO_MANIFEST_DIR` を基点とするため、cwd に依存しない。

### 環境変数

| 変数 | 必須 | 用途 |
|------|------|------|
| `BITRAG_FONT_DIR` | **必須** | フォントディレクトリの絶対パス。未設定なら panic。 |

`bitrag-sched: Job Scheduler` ワークフロー (`.replit`) でも同じ env を設定済み。
plotters フォント解決を共有フォント置き場経由に統一するため、Rust 側で
`fontconfig` / `XDG_DATA_HOME` などには依存しない方針。

### Silent fallback 禁止ポリシー

`src/main.rs` の `font_dir()` / `load_static()` / `register_required()` は、

- `BITRAG_FONT_DIR` 未設定 → panic
- 指定されたパスがディレクトリでない → panic
- フォントファイルが見つからない / 読めない → panic
- `register_font()` がエラーを返す → panic

として、フォント解決失敗を **必ず loud に落とす**。豆腐 (□) や代替フォントへの暗黙置換で
気付かないうちに表現が壊れる事故を防ぐ。

## 依存クレート

- `plotters = "0.3"` (default-features = false, `bitmap_backend` + `ab_glyph` 等)
- `ab_glyph = "0.2"` (TTF パーサ)

`ab_glyph` フィーチャを有効化することで `plotters::style::register_font()` が利用可能に
なり、`font-kit` / `fontconfig` を完全にバイパスできる。
