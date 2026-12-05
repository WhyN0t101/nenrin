#!/usr/bin/env bash
# Package release binaries and debug files into dist/. Usage: release-package.sh x86_64-linux|x86_64-windows
# Reads REF_NAME and IS_TAG ("true" on a tag build) from the environment. Run from any directory.
set -euo pipefail
target="${1:?usage: release-package.sh <target>}"
cd "$(dirname "$0")/.."

if [[ "${IS_TAG:-false}" == "true" ]]; then
  version="${REF_NAME:?REF_NAME missing}"
else
  version="dry-$(git rev-parse --short=12 HEAD)"
fi
name="nenrin-$version-$target"
rel=target/release
rm -rf dist stage
mkdir -p dist "stage/$name"

case "$target" in
  x86_64-linux)   exe="";     dbg=(nenrin.dwp nenrin-parser.dwp) ;;
  # rustc names a pdb after the crate, with '-' turned into '_'.
  x86_64-windows) exe=".exe"; dbg=(nenrin.pdb nenrin_parser.pdb) ;;
  *) echo "unknown target $target" >&2; exit 2 ;;
esac

# A missing binary or debug file must fail the build, not ship a release that cannot be symbolised.
for f in "nenrin$exe" "nenrin-parser$exe" "${dbg[@]}"; do
  [[ -s "$rel/$f" ]] || { echo "missing build output: $rel/$f" >&2; exit 1; }
done
cp "$rel/nenrin$exe" "$rel/nenrin-parser$exe" README.md LICENSE NOTICE "stage/$name/"

mkdir -p "stage/$name-debug"
for f in "${dbg[@]}"; do cp "$rel/$f" "stage/$name-debug/"; done

if [[ "$target" == x86_64-linux ]]; then
  tar -C stage -czf "dist/$name.tar.gz" "$name"
  tar -C stage -czf "dist/$name-debug.tar.gz" "$name-debug"
else
  # Git Bash has no zip; PowerShell's Compress-Archive is on every Windows runner.
  powershell -NoProfile -Command "Compress-Archive -Path 'stage/$name' -DestinationPath 'dist/$name.zip'; Compress-Archive -Path 'stage/$name-debug' -DestinationPath 'dist/$name-debug.zip'"
fi
ls -l dist
