#!/usr/bin/env bash
# Write or verify SHA256SUMS for a flat release directory.
# Usage: release-sums.sh write|check <dir>
# Both modes fail when the directory holds a file SHA256SUMS does not list (or lists a missing one),
# because `sha256sum --check` alone only looks at the names inside the list.
set -euo pipefail
mode="${1:?usage: release-sums.sh write|check <dir>}"
dir="${2:?usage: release-sums.sh write|check <dir>}"
cd "$dir"

# SHA256SUMS never lists itself, so a stale copy from an earlier run is not hashed into the new one.
files() { find . -maxdepth 1 -type f ! -name SHA256SUMS -printf '%f\n' | LC_ALL=C sort; }

[[ -n "$(files)" ]] || { echo "no files to hash in $dir" >&2; exit 1; }

case "$mode" in
  write)
    files | xargs -d '\n' sha256sum -- > SHA256SUMS
    cat SHA256SUMS
    ;;
  check)
    [[ -f SHA256SUMS ]] || { echo "SHA256SUMS missing" >&2; exit 1; }
    sha256sum --check SHA256SUMS
    # Two spaces after the hash (text mode), or ` *` for binary mode; strip both.
    listed="$(sed -E 's/^[0-9a-f]{64}  ?[ *]?//' SHA256SUMS | LC_ALL=C sort)"
    if [[ "$listed" != "$(files)" ]]; then
      echo "file list differs from SHA256SUMS:" >&2
      diff <(printf '%s\n' "$listed") <(files) >&2 || true
      exit 1
    fi
    ;;
  *) echo "unknown mode: $mode" >&2; exit 2 ;;
esac
