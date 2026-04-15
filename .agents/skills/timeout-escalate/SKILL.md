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

- コマンドが **正常終了** → そこで終了（成功）
- **タイムアウト** → タイムアウト値を 2 倍にして再試行（120 を超える場合は 120 にキャップ）
- **タイムアウト以外の失敗**（終了コード ≠ 124）→ 即座に中断してそのコードで終了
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

## スクリプトの場所

`.agents/skills/timeout-escalate/run.sh`

## 注意

- `timeout` コマンド（GNU coreutils）が必要（Linux/NixOS 環境では標準で利用可能）
- パイプラインや複合コマンドを渡す場合は `bash -c "..."` でラップすること
