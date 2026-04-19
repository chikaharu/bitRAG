#!/usr/bin/env bash
# E115-COMPILE: rustc 通過率測定
# buggy / gold を全件コンパイルし pass/fail と stderr 行数を CSV 出力
set -u
OUT=artifacts/bitrag/experiment-115/results/compile_rate.csv
mkdir -p "$(dirname "$OUT")"
TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT
echo "kind,name,pass,err_lines,first_error" > "$OUT"
PAIRS=(type-ascription typeid-consistency type-check-defaults type-unsatisfiable verbose)
for kind in buggy gold; do
  case "$kind" in
    buggy) DIR="artifacts/bitrag/experiment-38/rust_ui_dataset" ;;
    gold)  DIR="artifacts/bitrag/experiment-59/gold" ;;
  esac
  for p in "${PAIRS[@]}"; do
    f="$DIR/$p.rs"
    [ -f "$f" ] || { echo "$kind,$p,MISSING,0," >> "$OUT"; continue; }
    rustc --edition=2021 --crate-type lib --emit=metadata --out-dir "$TMP" \
          -A warnings "$f" 2> "$TMP/err" 1>/dev/null
    rc=$?
    el=$(wc -l < "$TMP/err" | tr -d ' ')
    fe=$(grep -m1 "^error" "$TMP/err" | head -c 120 | tr ',\n' ';|')
    if [ $rc -eq 0 ]; then echo "$kind,$p,PASS,$el,\"$fe\"" >> "$OUT"
    else echo "$kind,$p,FAIL,$el,\"$fe\"" >> "$OUT"
    fi
  done
done
echo "=== compile_rate.csv ==="
column -t -s, "$OUT"
echo ""
echo "=== 集計 ==="
awk -F, 'NR>1 {kind[$1]++; if($3=="PASS") pass[$1]++} END {for (k in kind) printf "%-6s pass=%d/%d  rate=%.2f\n", k, pass[k]+0, kind[k], (pass[k]+0)/kind[k]}' "$OUT"
