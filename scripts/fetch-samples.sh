#!/usr/bin/env bash
# Fetch EVTX samples listed in tests/samples.lock at their pinned commit into tests/samples/.
# Verifies SHA-256 when recorded; on first fetch ('-') prints the hash to paste into the lock.
# --strict (used in CI): a '-' hash is an error, so an unverified file can never pass.
set -euo pipefail
strict=0; [[ "${1:-}" == "--strict" ]] && strict=1
cd "$(dirname "$0")/.."
mkdir -p tests/samples
status=0
while read -r repo sha path hash _lic; do
  [[ -z "${repo:-}" || "$repo" == \#* ]] && continue
  out="tests/samples/$(basename "$path")"
  tmp="$out.part"
  curl -fsSL --retry 3 -o "$tmp" "https://raw.githubusercontent.com/$repo/$sha/$path"
  got=$(sha256sum "$tmp" | cut -d' ' -f1)
  if [[ "$hash" == "-" ]]; then
    echo "NEW  $path $got"
    if [[ $strict == 1 ]]; then echo "STRICT: no recorded hash for $path" >&2; rm -f "$tmp"; status=1; continue; fi
    mv "$tmp" "$out"
  elif [[ "$hash" != "$got" ]]; then
    echo "MISMATCH $path expected=$hash got=$got" >&2; rm -f "$tmp" "$out"; status=1
  else
    mv "$tmp" "$out"
    echo "ok   $path"
  fi
done < tests/samples.lock
exit $status
