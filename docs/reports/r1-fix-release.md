# R1 fix round: release agent

Branch `feat/r1-fix-release`, cut from `integrate/r1`. Files: `.github/workflows/release.yml`, `scripts/release-sums.sh` (new), `docs/windows-run-checklist.md`, this report. No `uses:` line touched, `ci.yml` and `perf.yml` unchanged, no new action or dependency.

## W10: checksum job

- `scripts/release-sums.sh write|check <dir>`: `write` hashes every file in a flat directory except `SHA256SUMS` itself; `check` runs `sha256sum --check` and then compares the listed names with the directory, so an unlisted file or a listed but missing file fails.
- `sums` job: downloads `nenrin-x86_64-*` (not `nenrin-*`), so the earlier `nenrin-SHA256SUMS` artifact is never fetched into `dist/` on a re-run; the script also skips an existing `SHA256SUMS`. The upload has `overwrite: true` so a re-run replaces the artifact instead of failing on the duplicate name. Both jobs now check out the repo to reach the script (`persist-credentials: false`).
- `draft` job: `Verify checksums` calls `scripts/release-sums.sh check dist`.

### Dry run (scratch dir `/tmp/claude-1000/s/815921058407/scratchpad/dry/dist`, three dummy files, one name with a space)

| Case | Command | Result |
|------|---------|--------|
| write | `release-sums.sh write .` | three hashes printed, rc 0 |
| check | `release-sums.sh check .` | three `OK`, rc 0 |
| re-run with stale `SHA256SUMS` present | `write .` then `check .` | rc 0; `SHA256SUMS` lists no line for itself (count 0) |
| extra unlisted `extra.bin` | `check .` | three `OK`, then `file list differs from SHA256SUMS: > extra.bin`, rc 1 |
| tampered file | `check .` | `nenrin-x-linux.tar.gz: FAILED`, rc 1 |
| listed file removed | `check .` | `FAILED open or read`, rc 1 |
| empty directory | `write ../e` | `no files to hash in ../e`, rc 1 |

`bash -n` passes. Names with a newline are not supported (`xargs -d '\n'`); release names come from `release-package.sh`.

## Windows checklist (W8)

Steps 15 to 18 added under "Failure paths and Job Object": 15 close the app (idle and mid-load) leaves no worker; 16 kill `nenrin.exe` in Task Manager, the worker must vanish (`KILL_ON_JOB_CLOSE`); 17 kill the worker mid-load, then reload; 18 spawn-to-assign window, record only. One **Expect** each. Step 17 overlaps steps 12 and 13 on purpose, to check no stale worker remains.

## Not verified

- `actionlint` and `shellcheck` are not installed: not run. YAML parses (`python3 yaml.safe_load`).
- The workflow change has never run on GitHub: **pending CI run**. The Windows steps were not run.

## Dispatch steps (orchestrator, after merge and SHA pinning)

1. Actions, workflow `release`, "Run workflow" on `integrate/r1` (dry run; `build` and `sums` only).
2. Expect job `sums` green and artifact `nenrin-SHA256SUMS` with no line for itself.
3. Re-run only `sums` ("Re-run job"): expect green again, the artifact replaced, no `nenrin-SHA256SUMS` line inside the file.
4. The `draft` check path runs only on a tag; check `scripts/release-sums.sh check` on the downloaded artifacts locally instead.
