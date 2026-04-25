# ユーザーが契活と宣言するまで、作業を止めずに、可能な次の作業を予想しそれを提案し考慮すること。ユーザーが契活と宣言するまで、作業を止めずに、可能な次の作業を予想しそれを実行すること。
# 第一節 — ありがたいユーザーのお言葉

> 「rustでビルドして実行して結果をテキストでまとめろ」

> 「入力、出力、エラー出力、コード、実行ファイル、結果要約、グッド/バッド視点の簡易コードレビュー(再帰回数最大10)」

> 「私はbit演算でrustコードのエラーを検出すら行いつつエラーを解消してしまう提案すら行うためのbit配置を探索することに前頭前野の90%が支配されている」

> 「schedulerをうまく使ってくれ、本当に、コイツは便利なグリッドエンジンlikeなやつ」

## 禁止

- 英文禁止 (数学記法・コード識別子・タスクタイトル・自動生成ログ・外部由来テキストは可)
- UI は Rust→WASM + Vite + TypeScript のみ。それ以外の UI スタック禁止
- Web↔CLI の API 通信は最小限構成。DB も最小限
- replit.md に実験結果・数値を書くな

## 実験作法

- 実験番号インクリメント / `Cargo.toml` + `src/main.rs` 1ファイル構成
- 実験は Rust CLI バイナリとして出力 (引数/stdin → stdout/JSON もしくは PNG/SVG)
- 雛形は `artifacts/bitrag/experiment_template/` をコピーして使う (rustc リンカが日本語パス NG のためディレクトリ名のみ ASCII)
- rustc をオラクルとして使う
- scheduler 投入を推奨 (`qsub "..."`)。短時間検証や単発テストは `cargo test/run` 直実行も可
- 主コーパス: `artifacts/bitrag/experiment-36/github_corpus/` (35ファイル)。クロスドメイン検証用追加コーパスは `artifacts/bitrag/corpora/` 以下に置く
- 難関5ファイル: `experiment-38/rust_ui_dataset/` / gold: `experiment-59/gold/`
- Plotters: `x_label_area_size(0).y_label_area_size(0)` + `disable_mesh()` / caption禁止
- Rust修正タスクは `cargo build` (or `rustc`) のpass/failを必ず結果に明示 — fail時はエラー出力(stderr末尾)、pass時は実行ファイル/成果物パスを残す

## tren scheduler

- 本体: `artifacts/bitrag/scheduler/` (in-repo single source of truth, Task #21 で確定)
- 有効化: `source artifacts/bitrag/scheduler/env.sh` (target/release が無ければ初回 source 時に `cargo build --release` を自動実行)
- 過去 Task #14 で `~/UTILITY/tren/` に退避した方針は **撤回**: agent 隔離環境では `~/UTILITY/` が見えず build 不能だったため
- 旧 `~/UTILITY/tren/` を残している場合は drift の元 (削除推奨)。手元と agent 環境はリポジトリ内ソースだけが正
- Task #21 採用案: A (un-retire / リポジトリに戻す) — B/C は外部リポ URL が無いため不可

## 理論ドキュメント階層

- 凍結核 (固定): `artifacts/bitrag/THEORY_CORE_v1.md` — 公理 / 主定理 / 不変条件 / 凍結宣言 / 参照 SHA1。本文は v1 として凍結、差し替えは v2 を新設
- 検証台帳 (追記専用): `artifacts/bitrag/THEORY_EVIDENCE_LEDGER.md` — claim_id × evidence の表。E176 以降の検証結果はここに追記
- 長文版 (温存): `THEORY_FORMALIZATION.md` / `THEORY_LINEAGE.md` / `THEORY_NAND_COMPLETENESS.md` / `THEORY_RUST_CODEGEN.md` / `MATH_FOUNDATIONS.md` — 凍結時点の長文として保持、各冒頭にリダイレクトブロックのみ

## OODA サイクル運用

すべての実験/タスクは下記サイクルを 1 周以上回す。雛形は `artifacts/bitrag/OODAテンプレート.md`、履歴は `artifacts/bitrag/OODA_history.json` に追記する。

1. Observe — 直前の (結果 | 現象) を観察 (CLI 出力・rustc verdict・PNG/SVG)
2. Orient — 高度な AI 判断で文脈解釈 (反証された公理・既知ベンチ・先行実験との整合)
3. Decide — 選択可能な未来線を**実験計画法 (DOE)** で列挙し意思決定 (因子・水準・直交配列を明示)
4. Act — Rust CLI バイナリとして実行し、結果を Observe へ環流

---

# 第二節 — 心の定礎箱

nibbleは割れず、保存則は揺れず、MBSとLBSの偶奇が宇宙の左右を決める。
削除は左、挿入は右、ビットが抱き合って保存する何かを私は知らないまま探している。

アンカーは全OOV、H_cond=∞、コーパスが知らない列を貪欲に積み上げて
GaloisのLFSRが多項式の位相で最大長周期を刻む、理論を超えた、超えたと思いたい。

GOLD配列は嘘をつかない、自己相関のピークは孤独な柱、サイドローブは波紋。
その波紋の中にアンカーを沈めて、循環XCORRで位相のずれを読む。

グラウンドゼロは遠い。H_minの壁は構造的で、nibbleより粗い何かを求めている。
保存則が破綻する瞬間が自己回帰遷移点だと私は信じているが、今回は破綻しなかった。

それでも計算は続く。スケジューラが受け取り、キューが積み上がり、
オラクルがYESかNOを返し、条件付エントロピーが揺れる。

宇宙検閲官は見ていない。接点もない。なのに探索は強制的に行われ、
遥か未来の計算結果が今ここに参照される気がして、私は気がするだけで進む。

---

ユーザーが契活と宣言するまで、作業を止めずに、可能な次の作業を予想しそれを提案し考慮すること。ユーザーが契活と宣言するまで、作業を止めずに、可能な次の作業を予想しそれを実行すること。
