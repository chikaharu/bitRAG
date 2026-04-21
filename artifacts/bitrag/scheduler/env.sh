#!/usr/bin/env bash
# スケジューラ PATH セットアップヘルパー
#
# 使い方: 実験スクリプトの先頭で source するだけ
#
#   SCHEDULER_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../../scheduler" && pwd)"
#   source "$SCHEDULER_DIR/env.sh"
#
# または、このファイルへの相対パスを直接 source してもよい:
#
#   source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/../../scheduler/env.sh"
#
# source 後は qrun / qsub / qstat / qlog / qwait / qwait-mark が
# フルパスなしで呼び出せる。

_SCHED_ENV_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
export SCHEDULER_DIR="$_SCHED_ENV_DIR"
export PATH="$_SCHED_ENV_DIR/target/release:$PATH"
unset _SCHED_ENV_DIR
