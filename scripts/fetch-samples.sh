#!/usr/bin/env bash
# Fetch EVTX samples listed in tests/samples.lock at their pinned commit into tests/samples/.
# Verifies SHA-256 when recorded; on first fetch ('-') prints the hash to paste into the lock.
set -euo pipefail
cd "$(dirname "$0")/.."
mkdir -p tests/samples
status=0
while read -r repo sha path hash _lic; do
  [[ -z "${repo:-}" || "$repo" == \#* ]] && continue
  out="tests/samples/$(basename "$path")"
  curl -fsSL --retry 3 -o "$out" "https://raw.githubusercontent.com/$repo/$sha/$path"
  got=$(sha256sum "$out" | cut -d' ' -f1)
  if [[ "$hash" == "-" ]]; then
    echo "NEW  $path $got"
  elif [[ "$hash" != "$got" ]]; then
    echo "MISMATCH $path expected=$hash got=$got" >&2; rm -f "$out"; status=1
  else
    echo "ok   $path"
  fi
done < tests/samples.lock
exit $status
