# scheduler/ — シム (本体は `~/UTILITY/tren/`)

このディレクトリは **過去の互換用シム** です。

スケジューラ (`tren` / `qsub` / `qstat` / `qwait` / `qrun` / `qmap` / `qbind` /
`qclone` / `qowner` / `qworkdir` / `qlog` / `qwait-mark` / `qdel` / `tren-wrapper`)
の本体は独立 crate として `~/UTILITY/tren/` に切り出されました
(version 0.2.0+, cwd-local `.tren.lock` race fix 入り)。

`artifacts/bitrag/scheduler/` 配下にあった Cargo crate / 生成バイナリ /
レガシー daemon の `._qsched*` 残骸 / `scheduler.sock` / `scheduler.serial` /
`logs/` はすべて削除済みです。**ここではビルドしないでください**
(version drift の元になります)。

---

## 使い方

```bash
# 一度だけ (本体側でビルド)
cd ~/UTILITY/tren
cargo build --release

# 毎セッション
source ~/UTILITY/tren/env.sh           # 推奨: $TREN が ~/UTILITY/tren/ を指す
# または、既存スクリプトとの互換のためこのシムを source してもよい:
source artifacts/bitrag/scheduler/env.sh
```

`env.sh` は本体 (`~/UTILITY/tren/env.sh`) を呼び出して `$TREN` と `$PATH`
(`$TREN/target/release`) をセットアップするだけの薄いラッパーです。

`source` 後はどの cwd でも `qsub` などをフルパス無しで呼べます。
バイナリは `$TREN/target/release/` から PATH 経由で見つかります。

---

## なぜ移したか

- 旧コピー (artifacts/bitrag/scheduler/, version 0.1.0) と
  `~/UTILITY/tren/` (version 0.2.0+) で **片方だけ編集される drift** が頻発した
- スケジューラは bitrag 専用ではなく、他プロジェクトからも使える汎用道具
- `~/UTILITY/tren/` を **single source of truth** にすることで `cargo build`
  も 1 箇所で済む

詳細な動作仕様 (bit_addr / `.tren-<uuid>/` レイアウト / `qsub` 等の引数) は
`~/UTILITY/tren/README.md` および `~/UTILITY/tren/technicalNote.md` を参照。
