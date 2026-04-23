#!/usr/bin/env bash
# E176c 集計: results/run_<corpus>_R<r>.txt から AND 成功率 / gap / b_and popcount を抽出
set -uo pipefail
cd "$(dirname "$0")"
RES=results
CORPORA=(law rust mixture)
RS=(2 4 8 16 32)

extract() {
  # $1 = file, $2 = field {and_pct, and_gap, and_pop, or_pct, or_gap, xor_pct, xor_gap}
  local f=$1 fld=$2
  [[ -s "$f" ]] || { echo "?"; return; }
  case "$fld" in
    and_pct)
      grep -E 'AND 合成  → argmax=g' "$f" | tail -1 \
        | sed -nE 's/.*\(([0-9]+)%\).*/\1/p' ;;
    and_gap)
      grep -E 'AND 合成  → argmax=g' "$f" | tail -1 \
        | sed -nE 's/.*平均 gap = (-?[0-9]+).*/\1/p' ;;
    and_pop)
      grep -E '平均 b_and popcount' "$f" | tail -1 \
        | sed -nE 's/.*=[[:space:]]*([0-9]+).*/\1/p' ;;
    or_pct)
      grep -E 'OR  合成  → argmax=g' "$f" | tail -1 \
        | sed -nE 's/.*\(([0-9]+)%\).*/\1/p' ;;
    or_gap)
      grep -E 'OR  合成  → argmax=g' "$f" | tail -1 \
        | sed -nE 's/.*平均 gap = (-?[0-9]+).*/\1/p' ;;
    xor_pct)
      grep -E 'XOR 合成  → argmax=g' "$f" | tail -1 \
        | sed -nE 's/.*\(([0-9]+)%\).*/\1/p' ;;
    xor_gap)
      grep -E 'XOR 合成  → argmax=g' "$f" | tail -1 \
        | sed -nE 's/.*平均 gap = (-?[0-9]+).*/\1/p' ;;
  esac
}

cell() { local v=$1; printf "%8s" "${v:-?}"; }

print_table() {
  local field=$1
  printf "corpus      |"
  for r in "${RS[@]}"; do printf " R=%-2d    |" "$r"; done
  echo
  printf -- "------------+"; for r in "${RS[@]}"; do printf -- "---------+"; done; echo
  for c in "${CORPORA[@]}"; do
    printf "%-11s |" "$c"
    for r in "${RS[@]}"; do
      v=$(extract "$RES/run_${c}_R${r}.txt" "$field")
      printf " %-7s |" "${v:-?}"
    done
    echo
  done
}

echo "=== E176c: AND 合成の R 感度分析 ==="
echo
echo "# AND 成功率 (% / NDOC)"
print_table and_pct
echo
echo "# AND 平均 gap"
print_table and_gap
echo
echo "# AND 平均 b_and popcount (V=65536)"
print_table and_pop
echo
echo "# OR 成功率 (% / NDOC)"
print_table or_pct
echo
echo "# XOR 成功率 (% / NDOC)"
print_table xor_pct
echo
echo "# 100% 達成 最小 R (AND 合成)"
for c in "${CORPORA[@]}"; do
  min_r=""
  for r in "${RS[@]}"; do
    v=$(extract "$RES/run_${c}_R${r}.txt" and_pct)
    if [[ "$v" == "100" ]]; then min_r="$r"; break; fi
  done
  if [[ -n "$min_r" ]]; then
    echo "  $c : R=$min_r"
  else
    echo "  $c : 未達 (R∈{2,4,8,16,32} 全て < 100%)"
  fi
done
