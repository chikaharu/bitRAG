---
name: timeout-escalate
description: タイムアウト付きでコマンドを実行し、タイムアウトするたびに5秒ずつ延長して最大60秒まで自動リトライするスキル。初回5秒、2回目10秒…と段階的に伸ばす。コマンドがタイムアウト以外で失敗した場合はリトライしない。Use when you need to run a command with escalating timeouts starting at 5s up to 60s.
---

# timeout-escalate

タイムアウトを 5 秒から始め、タイムアウトするたびに 5 秒ずつ加算しながら最大 60 秒まで繰り返しコマンドを実行するスキル。

## 挙動

| 試行 | タイムアウト |
|------|------------|
| 1    | 5 秒       |
| 2    | 10 秒      |
| 3    | 15 秒      |
| …   | …          |
| 12   | 60 秒      |

- コマンドが **正常終了** → そこで終了（成功）
- **タイムアウト** → タイムアウト値を +5 秒して再試行
- **タイムアウト以外の失敗**（終了コード ≠ 124）→ 即座に中断してそのコードで終了
- 60 秒でもタイムアウトした場合 → exit 124 で終了

## 使い方

```bash
bash .agents/skills/timeout-escalate/run.sh <コマンド> [引数...]
```

### 例

```bash
# sleep コマンドで動作確認（7秒かかるコマンドを5秒→10秒で成功）
bash .agents/skills/timeout-escalate/run.sh sleep 7

# curl でリモートリソースを取得
bash .agents/skills/timeout-escalate/run.sh curl -s https://example.com

# シェルコマンドを渡す場合は bash -c で括る
bash .agents/skills/timeout-escalate/run.sh bash -c "echo hello && sleep 8"
```

## スクリプトの場所

`.agents/skills/timeout-escalate/run.sh`

## 注意

- `timeout` コマンド（GNU coreutils）が必要（Linux/NixOS 環境では標準で利用可能）
- パイプラインや複合コマンドを渡す場合は `bash -c "..."` でラップすること
