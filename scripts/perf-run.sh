#!/usr/bin/env bash
# Build and run the ignored store_scale test (1M and 5M rows) and print the peak RSS.
# Needs tests/samples fetched. Linux: GNU time reports Max RSS. Windows: PowerShell polls the peak working set.
set -euo pipefail
cd "$(dirname "$0")/.."
# The executable path comes from cargo itself: the build folder layout differs between cargo versions.
exe=$(cargo test -p nenrin-core --release --locked --test store_scale --no-run --message-format=json \
  | jq -r 'select(.reason=="compiler-artifact" and .target.name=="store_scale" and .executable!=null) | .executable' \
  | tail -n1)
[[ -n "$exe" ]] || { echo "store_scale executable not found" >&2; exit 1; }
echo "test binary: $exe"
if [[ "$(uname -s)" == Linux ]]; then
  /usr/bin/time -v "$exe" --ignored --nocapture store_scale 2>&1 | tee perf.log
  grep 'Maximum resident set size' perf.log | sed 's/^[[:space:]]*/PEAK RSS (kbytes): /'
else
  powershell -NoProfile -ExecutionPolicy Bypass -File scripts/perf-peak-rss.ps1 -Exe "$exe"
fi
