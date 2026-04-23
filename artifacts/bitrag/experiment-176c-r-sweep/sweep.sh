#!/usr/bin/env bash
# E176c: AND 合成の R 感度分析
# R∈{2,4,8,16,32} × {law(NDOC=8), rust(16), mixture(20)} = 15 ジョブ qsub
set -e
cd "$(dirname "$0")"

SCHEDULER_DIR="$(cd "../scheduler" && pwd)"
# shellcheck source=../scheduler/env.sh
source "$SCHEDULER_DIR/env.sh"

SRC=src/main.rs
OUT_DIR=results
JOB_DIR=jobs
mkdir -p "$OUT_DIR" "$JOB_DIR"

# qsub オーナーを準備 (既に存在する場合は無視)
qowner create e176c --max-parallel 4 2>/dev/null || true

# NDOC ごとに別 target-dir でビルドする (NDOC は const なので各値で別バイナリ)
build_for_ndoc() {
  local N=$1
  local TGT="target-ndoc${N}"
  local BIN="$TGT/release/experiment-176c-r-sweep"
  if [[ -x "$BIN" ]]; then
    return 0
  fi
  echo "[build] NDOC=${N} → ${TGT}"
  sed -i "s/^const NDOC: usize = [0-9]\+;/const NDOC: usize = ${N};/" "$SRC"
  CARGO_TARGET_DIR="$TGT" cargo build --release 2>&1 | tail -3
}

build_for_ndoc 8
build_for_ndoc 16
build_for_ndoc 20
sed -i "s/^const NDOC: usize = [0-9]\+;/const NDOC: usize = 16;/" "$SRC"

declare -A NDOC_OF=( [law]=8 [rust]=16 [mixture]=20 )
JOB_IDS=()
RUN_DIR="$(pwd)"
for C in law rust mixture; do
  N=${NDOC_OF[$C]}
  BIN="$RUN_DIR/target-ndoc${N}/release/experiment-176c-r-sweep"
  for R in 2 4 8 16 32; do
    LOG="$RUN_DIR/$OUT_DIR/run_${C}_R${R}.txt"
    WRAPPER="$RUN_DIR/$JOB_DIR/job_${C}_R${R}.sh"
    cat > "$WRAPPER" <<EOF
#!/usr/bin/env bash
set -e
export BITRAG_CORPUS=${C}
export BITRAG_R=${R}
export BITRAG_THREADS=2
exec "${BIN}" >"${LOG}" 2>&1
EOF
    chmod +x "$WRAPPER"
    OUT=$(qsub --owner e176c "$WRAPPER" 2>&1)
    JID=$(echo "$OUT" | grep -oE 'JOB [0-9]+' | head -1 | awk '{print $2}')
    echo "  qsub: corpus=${C} NDOC=${N} R=${R} → JOB ${JID}  log=${LOG}"
    JOB_IDS+=("$JID")
  done
done

echo ""
echo "=== qwait ${#JOB_IDS[@]} jobs ==="
qwait "${JOB_IDS[@]}"

echo ""
echo "=== aggregate ==="
bash ./aggregate.sh | tee "$OUT_DIR/summary.txt"

echo ""
echo "=== E176c-OUT-END ==="
