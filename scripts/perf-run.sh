#!/usr/bin/env bash
# Build and run the ignored store_scale test (1M and 5M rows) and print the peak RSS.
# Needs tests/samples fetched. Linux: GNU time reports Max RSS. Windows: PowerShell polls the peak working set.
set -euo pipefail
cd "$(dirname "$0")/.."
cargo test -p nenrin-core --release --locked --test store_scale --no-run
# Newest test executable; skips .d, .pdb and .dwp files.
exe=$(ls -t target/release/deps/store_scale-* | grep -Ev '\.(d|pdb|dwp|rmeta|rlib)$' | head -n1)
echo "test binary: $exe"
if [[ "$(uname -s)" == Linux ]]; then
  /usr/bin/time -v "$exe" --ignored --nocapture store_scale 2>&1 | tee perf.log
  grep 'Maximum resident set size' perf.log | sed 's/^[[:space:]]*/PEAK RSS (kbytes): /'
else
  powershell -NoProfile -ExecutionPolicy Bypass -File scripts/perf-peak-rss.ps1 -Exe "$exe"
fi
