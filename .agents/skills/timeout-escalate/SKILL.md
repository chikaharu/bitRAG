---
name: timeout-escalate
description: タイムアウト付きでコマンドを実行し、タイムアウトするたびに2倍ずつ延長して最大120秒まで自動リトライするスキル。2→4→8→16→32→64→120秒と倍増する。コマンドがタイムアウト以外で失敗した場合はリトライしない。Use when you need to run a command with escalating timeouts starting at 2s up to 120s.
---

# timeout-escalate

タイムアウトを 2 秒から始め、タイムアウトするたびに **2 倍** に増やしながら最大 120 秒まで繰り返しコマンドを実行するスキル。

## 挙動

| 試行 | タイムアウト |
|------|------------|
| 1    | 2 秒       |
| 2    | 4 秒       |
| 3    | 8 秒       |
| 4    | 16 秒      |
| 5    | 32 秒      |
| 6    | 64 秒      |
| 7    | 120 秒     |

- コマンドが **正常終了**（終了コード 0） → そこで終了（成功）
- **正常終了マーカーを検出**（`CascadeGuard` が書き出したマーカーファイルが存在） → 終了コードにかかわらず成功とみなしてカスケードを停止
- **タイムアウト** → タイムアウト値を 2 倍にして再試行（120 を超える場合は 120 にキャップ）
- **タイムアウト以外の失敗**（終了コード ≠ 124、マーカーなし）→ 即座に中断してそのコードで終了
- 120 秒でもタイムアウトした場合 → exit 124 で終了

## 使い方

### 方法1: スクリプトとして直接実行

```bash
bash .agents/skills/timeout-escalate/run.sh <コマンド> [引数...]
```

### 方法2: source して関数として呼び出す

```bash
source .agents/skills/timeout-escalate/run.sh
run_escalating <コマンド> [引数...]
```

### 例

```bash
# sleep コマンドで動作確認（7秒かかるコマンドを5秒→10秒で成功）
bash .agents/skills/timeout-escalate/run.sh sleep 7

# node スクリプトの実行
bash .agents/skills/timeout-escalate/run.sh node ensemble22.mjs

# source して関数として使う
source .agents/skills/timeout-escalate/run.sh
run_escalating node artifacts/bitrag/experiment-48/ensemble22.mjs

# 複合コマンドは bash -c でラップ
bash .agents/skills/timeout-escalate/run.sh bash -c "cd artifacts/bitrag/experiment-48 && node ensemble22.mjs"
```

## CascadeGuard との連携

`bitrag-sched` デーモン（Rust）は **`CascadeGuard`** という RAII 構造体を持ち、正常終了時にマーカーファイルを書き出す。
`timeout-escalate` はこのマーカーを確認することで、プロセスがタイムアウトで強制終了されても「正常完了した後で時間切れになった」ケースを正しく区別できる。

### マーカーファイルのパス

| 優先順位 | パス |
|----------|------|
| 環境変数 `BITRAG_CASCADE_DONE` が設定されている場合 | その値 |
| 未設定の場合（デフォルト） | `/tmp/bitrag-cascade.done` |

### 環境変数

| 変数名 | 説明 | デフォルト値 |
|--------|------|-------------|
| `BITRAG_CASCADE_DONE` | 正常終了マーカーファイルのパス | `/tmp/bitrag-cascade.done` |

### 動作の流れ

1. 各試行の開始時に `rm -f "${marker_path}"` でマーカーを削除
2. コマンド実行
3. 終了後、マーカーファイルが存在すれば **正常終了** と判定してカスケードを停止
4. 存在しなければ通常の終了コード判定（0 = 成功、124 = タイムアウト、その他 = 失敗）

### Rust 側の仕組み（CascadeGuard）

```rust
// main() 冒頭でガードを生成（プロセスライフタイムを保持）
let _guard = CascadeGuard::new();

// QUIT コマンドは mpsc チャネル経由で main() に通知
// → main() が _guard を drop() してからexit(0) を呼ぶ
quit_rx.recv().ok();
drop(_guard);          // ← プロセスライフタイムのガードを明示的に解放
std::process::exit(0); // ← exit は Drop を呼ばないため順序が重要
```

- `CascadeGuard` は `Drop` トレイトを実装しており、スコープ終端または明示的な `drop()` 時にマーカーを書き出す
- `std::process::exit()` はスタック巻き戻しを行わないため、`drop(_guard)` を先に明示呼び出しする
- パニックや `SIGKILL` による異常終了では `Drop` が呼ばれないため、マーカーは書かれずカスケードが継続する

## スクリプトの場所

`.agents/skills/timeout-escalate/run.sh`

## 注意

- `timeout` コマンド（GNU coreutils）が必要（Linux/NixOS 環境では標準で利用可能）
- パイプラインや複合コマンドを渡す場合は `bash -c "..."` でラップすること
