//! E-font-smoke: plotters で日本語＋英数字を 400dpi 相当の PNG に描画するスモーク。
//!
//! - フォントは `BITRAG_FONT_DIR` 環境変数 (例: `<repo>/artifacts/bitrag/assets/fonts`)
//!   から明示的にロードする。silent fallback 禁止: ファイルが見つからない場合は panic。
//! - キャンバスは 3200x2400 px (A5 横 ≒ 8.27in × 5.83in を 400dpi で印刷した場合の
//!   ピクセル数の目安)。
//! - 描画内容:
//!     * タイトル: 「bitRAG — ビット演算意味空間」 (Noto Sans JP Bold)
//!     * サブタイトル: 「XNOR cyclic spectrum / NAND completeness」 (Liberation Sans)
//!     * 軸ラベル: 「ビット位置」「相関値」 (Noto Sans JP Regular)
//!     * ダミー折れ線 1 本
//!     * フッター明朝サンプル (Noto Serif JP Regular)

use plotters::prelude::*;
use plotters::style::{register_font, FontStyle};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

const OUT_NAME: &str = "font_smoke_400dpi.png";
const W: u32 = 3200;
const H: u32 = 2400;

/// 出力 PNG パス: クレートディレクトリ直下に固定 (cwd 依存を排除)
fn out_png() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(OUT_NAME)
}

const FAM_JP_SANS: &str = "Noto Sans JP";
const FAM_JP_SERIF: &str = "Noto Serif JP";
const FAM_LATIN: &str = "Liberation Sans";

fn font_dir() -> PathBuf {
    let raw = env::var("BITRAG_FONT_DIR").unwrap_or_else(|_| {
        panic!(
            "BITRAG_FONT_DIR is not set. \
             Set it to the absolute path of artifacts/bitrag/assets/fonts \
             (see assets/fonts/README.md). silent fallback is forbidden."
        )
    });
    let p = PathBuf::from(raw);
    if !p.is_dir() {
        panic!("BITRAG_FONT_DIR={} is not a directory", p.display());
    }
    p
}

fn load_static(p: &Path) -> &'static [u8] {
    let bytes = fs::read(p).unwrap_or_else(|e| {
        panic!("required font missing: {}: {}", p.display(), e)
    });
    Box::leak(bytes.into_boxed_slice())
}

fn register_required(family: &str, style: FontStyle, file: &Path) {
    let bytes = load_static(file);
    let style_label = match style {
        FontStyle::Normal => "Normal",
        FontStyle::Bold => "Bold",
        FontStyle::Italic => "Italic",
        FontStyle::Oblique => "Oblique",
    };
    register_font(family, style, bytes).unwrap_or_else(|_| {
        panic!(
            "register_font failed for family={} style={} file={}",
            family,
            style_label,
            file.display()
        )
    });
}

fn register_all_fonts() {
    let d = font_dir();
    register_required(FAM_JP_SANS, FontStyle::Normal, &d.join("NotoSansJP-400.ttf"));
    register_required(FAM_JP_SANS, FontStyle::Bold, &d.join("NotoSansJP-700.ttf"));
    register_required(FAM_JP_SERIF, FontStyle::Normal, &d.join("NotoSerifJP-400.ttf"));
    register_required(FAM_JP_SERIF, FontStyle::Bold, &d.join("NotoSerifJP-700.ttf"));
    register_required(FAM_LATIN, FontStyle::Normal, &d.join("LiberationSans-Regular.ttf"));
    register_required(FAM_LATIN, FontStyle::Bold, &d.join("LiberationSans-Bold.ttf"));
}

/// 適当な疑似 XNOR popcount 風の波形 (k -> value)
fn dummy_series() -> Vec<(f64, f64)> {
    (0..=512)
        .map(|k| {
            let x = k as f64;
            let base = 256.0;
            // XNOR popcount 風: 平均近辺で振動 + 周期成分 + ピーク
            let v = base
                + 32.0 * (x * 0.0490874).sin()
                + 18.0 * (x * 0.0245437).cos()
                + 96.0 * (-((x - 96.0).powi(2)) / (2.0 * 24.0_f64.powi(2))).exp();
            (x, v)
        })
        .collect()
}

fn main() {
    register_all_fonts();

    let out_png = out_png();
    if let Some(parent) = out_png.parent() {
        fs::create_dir_all(parent).expect("create_dir_all OUT_PNG parent");
    }

    let series = dummy_series();
    let y_min = series.iter().map(|(_, y)| *y).fold(f64::INFINITY, f64::min);
    let y_max = series.iter().map(|(_, y)| *y).fold(f64::NEG_INFINITY, f64::max);
    let y_pad = (y_max - y_min) * 0.10;
    let y_lo = y_min - y_pad;
    let y_hi = y_max + y_pad;

    let root = BitMapBackend::new(&out_png, (W, H)).into_drawing_area();
    root.fill(&WHITE).expect("fill white");

    // タイトル / サブタイトル / フッター 用の余白を上下に確保
    let (title_area, rest1) = root.split_vertically(260);
    let (subtitle_area, rest2) = rest1.split_vertically(140);
    let (chart_area, footer_area) = rest2.split_vertically(rest2.dim_in_pixel().1 - 200);

    title_area
        .titled(
            "bitRAG — ビット演算意味空間",
            (FAM_JP_SANS, 110, FontStyle::Bold).into_font().color(&BLACK),
        )
        .expect("title");

    subtitle_area
        .titled(
            "XNOR cyclic spectrum / NAND completeness",
            (FAM_LATIN, 64, FontStyle::Normal).into_font().color(&RGBColor(80, 80, 80)),
        )
        .expect("subtitle");

    let mut chart = ChartBuilder::on(&chart_area)
        .margin(60)
        .x_label_area_size(180)
        .y_label_area_size(220)
        .caption(
            "巡回シフト k に対する XNOR popcount 相関",
            (FAM_JP_SANS, 56, FontStyle::Bold).into_font().color(&BLACK),
        )
        .build_cartesian_2d(0f64..512f64, y_lo..y_hi)
        .expect("build_cartesian_2d");

    chart
        .configure_mesh()
        .x_desc("ビット位置 k (cyclic shift)")
        .y_desc("相関値 A[k] = popcount(NOT(W ⊕ shift(W,k)))")
        .axis_desc_style((FAM_JP_SANS, 48, FontStyle::Normal).into_font().color(&BLACK))
        .label_style((FAM_LATIN, 36, FontStyle::Normal).into_font().color(&BLACK))
        .x_labels(9)
        .y_labels(8)
        .light_line_style(RGBColor(220, 220, 220))
        .bold_line_style(RGBColor(160, 160, 160))
        .draw()
        .expect("mesh");

    chart
        .draw_series(LineSeries::new(
            series.iter().copied(),
            ShapeStyle {
                color: RGBColor(30, 80, 200).to_rgba(),
                filled: false,
                stroke_width: 6,
            },
        ))
        .expect("line series")
        .label("dummy A[k]")
        .legend(|(x, y)| {
            PathElement::new(
                vec![(x, y), (x + 60, y)],
                ShapeStyle {
                    color: RGBColor(30, 80, 200).to_rgba(),
                    filled: false,
                    stroke_width: 6,
                },
            )
        });

    chart
        .configure_series_labels()
        .background_style(WHITE.mix(0.85))
        .border_style(BLACK)
        .label_font((FAM_LATIN, 36, FontStyle::Normal).into_font().color(&BLACK))
        .position(SeriesLabelPosition::UpperRight)
        .draw()
        .expect("series labels");

    footer_area
        .titled(
            "明朝サンプル: 意味の最小単位はビットである。 — bitRAG font smoke @ 400dpi (3200×2400 px)",
            (FAM_JP_SERIF, 44, FontStyle::Normal).into_font().color(&RGBColor(50, 50, 50)),
        )
        .expect("footer");

    root.present().expect("present PNG");
    println!("OK: wrote {} ({}x{} px @ ~400dpi)", out_png.display(), W, H);
}
