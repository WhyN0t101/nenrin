# Nenrin v0.1.0 release notes (draft)

Nenrin is a forensic timeline viewer for Windows Event Log (`.evtx`) files. v0.1.0 is a development build, labelled "not for casework" in the window. It ships for Linux (x86_64) and Windows (x86_64).

## What it does

- Opens one or more `.evtx` files read-only and shows them as one timeline in a virtual table (`docs/user-guide.md`).
- Records the SHA-256, size and modification time of each file before parsing and compares them after. A file that changed fails the load (`README.md`, forensic principles).
- Parses in a separate `nenrin-parser` process with a 2 GiB memory cap. If the process dies, its source is kept as partial and counted as an issue; the app stays open (`docs/06-decisions.md`, ADR-009).
- Filters by time range, event ID, level, channel, provider, computer, user and message text. Fields combine with AND across fields and OR inside one field.
- Shows a histogram strip above the table. Dragging on it sets the From and To fields.
- Inspector tabs: Fields, Provenance, Raw XML, and Groups (counts per column with click-to-filter). Four pivots start a filter from one event.
- Exports the rows shown, in the order shown, as CSV or JSONL with a manifest beside the file.
- Shows time in UTC or local time (`Ctrl+Shift+T`) and has a dark and a light theme (`Ctrl+Shift+L`).
- Makes no network request, sends no telemetry and has no update check.

## Measured

- Peak memory with 5 million rows: 1,412 MiB on Linux in three release readings (`benchmarks/r1-fix-app.md`). The gate is 1,536 MiB. The `perf` workflow read 1,428 MiB on Linux and 1,441 MiB on Windows; those figures come from the workflow runs, not from a file in this repository.
- The filter gate is 50 ms at 5 million rows (`docs/09-review-and-v0.1-scope.md`).

## Known limits

- The Windows 11 hand run has not been done. The Windows build passed CI, including the test that checks the worker's Job Object, but nobody has run the app on Windows (`docs/windows-run-checklist.md`).
- Several window checks were skipped for this release: the fix for the Groups level label and the zone toggle, same-user pivot on an event without a user, the Provenance size and locator labels, Verify hash on a missing file, a 1M-row set, and local time on the final build (`docs/findings.md`, "Window run 2026-12-06").
- Text search over 5 million rows took about 240 ms on a GitHub runner. That is a runner figure and is not confirmed as a regression (`docs/findings.md`).
- Counting groups for a column with very many distinct values is slow. This is accepted and logged (`docs/findings.md`).
- The worker contains crashes and memory use. It is not a sandbox: it keeps the user's file and network rights (`docs/02-architecture.md`, section 6.6).
- Only EVTX is supported. There is no query language, no case file and no command-line export.
