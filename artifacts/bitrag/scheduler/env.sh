#!/usr/bin/env bash
# tren toolchain PATH setup
#
# Usage:
#   source $TREN/env.sh
#
# Or, when sourcing by relative path, the script self-locates and exports
# `$TREN` as the absolute path to this directory (which holds the binaries
# under `target/release/`).
#
# After sourcing: qsub / qstat / qwait / qdel / qbind / qmap / qlog /
# qworkdir / qowner / qclone / qwait-mark / qrun become callable without a
# full path.
#
# tren is PWD-local: there is no central daemon. The first `qsub` invoked
# in a working directory auto-spawns a wrapper process that creates a
# `.tren-<uuid>/` directory beside it.
#
# Idle-timeout (auto-shutdown)
# ----------------------------
# The wrapper exits on its own once every allocated node is in a terminal
# state (DONE/FAILED) AND no client message has arrived for
# $TREN_IDLE_TIMEOUT seconds. The wrapper inherits this env var when it
# is auto-spawned by `qsub`, so setting it here is enough to apply the
# policy to every wrapper started from a shell that sourced env.sh.
#
# Default: 600 seconds (10 minutes). Set to 0 to disable auto-shutdown
# (the historical "stay up until SIGTERM/QUIT" behaviour).
: "${TREN_IDLE_TIMEOUT:=600}"
export TREN_IDLE_TIMEOUT

_TREN_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
export TREN="$_TREN_DIR"
export PATH="$_TREN_DIR/target/release:$PATH"
unset _TREN_DIR
