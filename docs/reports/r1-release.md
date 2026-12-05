# R1 release agent report

Branch `feat/r1-release`, cut from `integrate/r1` (270e7a8).

## Commits

See `git log integrate/r1..feat/r1-release`:

1. `ADD: release workflow and packaging script` — `.github/workflows/release.yml`, `scripts/release-package.sh`. Tag `v*` builds Linux and Windows x86_64 with `--locked`; `workflow_dispatch` is a dry run (no `draft` job, `if: startsWith(github.ref, 'refs/tags/')`). Archives hold `nenrin`, `nenrin-parser`, README, LICENSE, NOTICE. `.dwp` (Linux) and `.pdb` (Windows) go into separate `-debug` archives (ADR-033). `SHA256SUMS` is built in a `sums` job over all archives. The `draft` job is the only one with `contents: write`; it re-checks the sums and runs `gh release create --draft --verify-tag`. Nothing publishes. No signing.
2. `ADD: perf workflow for the 5M store_scale test` — `.github/workflows/perf.yml`, `scripts/perf-run.sh`, `scripts/perf-peak-rss.ps1`. Dispatch only. The test's own RSS print is Linux-only (`/proc`), so Linux uses `/usr/bin/time -v` and Windows polls `PeakWorkingSet64` from PowerShell. The test runs 1M then 5M in one process: the printed peak is the 5M one.
3. `DOCS: add Windows run checklist and R1 release report` — `docs/windows-run-checklist.md`, this file.

## Decisions to check

- `actions/upload-artifact@v4` and `actions/download-artifact@v4` are new versus `ci.yml` (first-party GitHub actions, tag-pinned like `ci.yml`). The brief needs artifacts for the dry run and for passing files between runners; there is no way around them. Say if you want them SHA-pinned or dropped.
- `release.yml` builds `-p nenrin-app -p nenrin-parser`. The package `nenrin-parser` does not exist on this branch; the build fails until `feat/r1-core` is merged. If the core agent names the package differently, change that line.
- Tag and `Cargo.toml` version are not compared (not requested).

## Skipped

Signing, SBOM, installers, Windows ARM, macOS, release publishing, editing `ci.yml`.

## Not verified

- `actionlint` and `shellcheck` are not installed; **not run**. Only YAML parse (Python `yaml`) and `bash -n` were run, all OK.
- Nothing ran on CI or Windows. In particular unverified: the Linux runner has a `dwp` or `llvm-dwp` for `split-debuginfo = "packed"`; the Windows `.pdb` names (`nenrin.pdb`, `nenrin_parser.pdb`, assumed from rustc's `-` to `_` rule); `Compress-Archive` output; `gh release create --verify-tag` on a draft; the test executable lookup in `scripts/perf-run.sh`; the PowerShell peak-RSS poll.
- Break proofs: no Rust code changed, so none apply.

## Pending CI run

Orchestrator, after `feat/r1-core` (with `crates/parser`) and this branch are merged into `integrate/r1`, and `integrate/r1` is pushed:

1. Dry run: GitHub, Actions, `release`, "Run workflow", branch `integrate/r1`. Or `gh workflow run release.yml --ref integrate/r1`. Expect jobs `build` (2), `sums` green; `draft` skipped; artifacts `nenrin-x86_64-linux`, `nenrin-x86_64-windows`, `nenrin-SHA256SUMS`. Download them for the owner's Windows run.
2. Perf: `gh workflow run perf.yml --ref integrate/r1`. Expect both jobs green and a `PEAK RSS` line in each log (gate: under 1.5 GiB at 5M).
3. Tag path (draft creation) is only exercised by pushing a `v*` tag, after the owner's Windows run; then check the draft in the Releases page, and delete the tag and draft if anything is wrong. This path stays unproven until then.
