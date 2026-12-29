#!/usr/bin/env bash
# Mede o tempo de abertura e a RAM (PSS: memória compartilhada dividida entre
# os processos que a usam) do launcher e dos processos da webview.
# Uso: [BIN=arquivo] scripts/measure.sh [repetições]
set -euo pipefail

bin="${BIN:-$(dirname "$0")/../target/release/tri-launcher}"
runs="${1:-5}"
log="$(mktemp)"
trap 'rm -f "$log"' EXIT

descendants() {
  echo "$1"
  local child
  for child in $(pgrep -P "$1" || true); do descendants "$child"; done
}

for run in $(seq "$runs"); do
  TRI_BENCH=1 "$bin" >"$log" 2>/dev/null &
  pid=$!
  for _ in $(seq 100); do
    grep -q ui_ready_ms "$log" && break
    sleep 0.1
  done
  sleep 3 # espera a memória estabilizar
  total=0
  detail=""
  for p in $(descendants "$pid"); do
    kb="$(awk '/^Pss:/ {print $2}' "/proc/$p/smaps_rollup" 2>/dev/null || true)"
    [ -n "$kb" ] || continue
    total=$((total + kb))
    detail+=" $(cat "/proc/$p/comm")=$((kb / 1024))"
  done
  echo "#$run $(cat "$log") ram_mb=$((total / 1024)) (${detail# })"
  kill "$pid"
  wait "$pid" 2>/dev/null || true
done
