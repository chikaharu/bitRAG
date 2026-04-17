#!/usr/bin/env bash
# DOE plan_bench_subset.csv に基づき Cerebras 4モデルへ送信。
# benchmark/<model>__<cleansing>_<scope>_<stakeholder>__<ratio>.txt
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
COMP="$ROOT/compressed"
OUT="$ROOT/benchmark"
PLAN="$ROOT/design_of_experiments/plan_bench_subset.csv"
mkdir -p "$OUT"
: "${CEREBRAS_API_KEY:?required}"
[ -f "$PLAN" ] || { echo "missing $PLAN; run e82 pipeline first"; exit 1; }
PROMPT_PREFIX="以下は匿名化済みカーネル系コードレビュー本文を圧縮したレポートです。1段落で要旨を述べ、3点で論点を列挙してください:\n\n"

call_one() {
  local model="$1" cleansing="$2" scope="$3" stake="$4" ratio="$5"
  local file="$COMP/$ratio/${cleansing}_${scope}_${stake}.txt"
  local out="$OUT/${model}__${cleansing}_${scope}_${stake}__${ratio}.txt"
  [ -f "$file" ] || { echo "WARN: missing $file"; return 0; }
  if [ -f "$out" ] && [ -s "$out" ] && ! grep -qx "EMPTY" "$out"; then
    return 0
  fi
  local body; body=$(cat "$file")
  # zai-glm-4.7 は reasoning トークンを大量消費するため max_tokens を大きめに
  # ただし保存するのは message.content のみ (reasoning trace は混入させない)
  local mt=512
  case "$model" in zai-glm-4.7) mt=8192 ;; esac
  local payload; payload=$(jq -nc --arg m "$model" --arg c "${PROMPT_PREFIX}${body}" --argjson mt "$mt" \
    '{model:$m, max_tokens:$mt, temperature:0.3,
      messages:[{role:"user", content:$c}]}')
  local resp
  resp=$(curl -s --max-time 120 https://api.cerebras.ai/v1/chat/completions \
    -H "Authorization: Bearer $CEREBRAS_API_KEY" \
    -H "Content-Type: application/json" \
    -d "$payload" 2>/dev/null) || resp='{"error":{"message":"curl failed"}}'
  local content; content=$(echo "$resp" | jq -r '.choices[0].message.content // ""')
  # 汚染検出: 推論メタテキストが混入していたら DROP (空文字に置換し EMPTY 印)
  if echo "$content" | grep -qE "(The user (is asking|asks|wants|requests)|Analyze the (Request|Prompt)|Step-by-step|Let me (think|analyze)|First, (I|let me) (need|will|should)|^Reasoning:)"; then
    content=""
  fi
  if [ -z "$content" ]; then
    content="EMPTY"
  fi
  echo "$content" > "$out"
}
export -f call_one
export OUT PROMPT_PREFIX CEREBRAS_API_KEY COMP

JOBS=()
PAR=${PAR:-12}
# header をスキップしつつ csv 行ごとに送信
tail -n +2 "$PLAN" | while IFS=, read -r idx cleansing ratio model stake scope; do
  call_one "$model" "$cleansing" "$scope" "$stake" "$ratio" &
  JOBS+=($!)
  if [ "${#JOBS[@]}" -ge "$PAR" ]; then
    wait "${JOBS[@]}" 2>/dev/null || true
    JOBS=()
  fi
done
wait 2>/dev/null || true
echo "benchmark count: $(ls "$OUT" | wc -l)"
