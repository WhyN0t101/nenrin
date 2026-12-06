# Windows run checklist (R1, U7)

Run on a Windows 10/11 x86_64 machine. The `v0.1.0` tag and its GitHub release already exist (2026-12-06), so this run is a check of the shipped build, not a gate before the tag. The build is unsigned: SmartScreen may warn; choose "More info", then "Run anyway". Do not run it on evidence you cannot lose; Nenrin opens files read-only, but keep the original anyway.

Each step has one expected result. If a step fails, stop, note the step number, and continue only with steps that do not depend on it.

## Setup

1. Get the build. Either download `nenrin-v0.1.0-x86_64-windows.zip`, `nenrin-v0.1.0-x86_64-windows-debug.zip` and `SHA256SUMS` from the GitHub release `v0.1.0`, or, for another commit, run the `release` workflow with "Run workflow" and download artifacts `nenrin-x86_64-windows` and `nenrin-SHA256SUMS`. **Expect:** two zip files and `SHA256SUMS`.
2. Verify the hash. In PowerShell: `Get-FileHash .\nenrin-v0.1.0-x86_64-windows.zip -Algorithm SHA256`. **Expect:** the value equals the line for that zip in `SHA256SUMS`.
3. Unzip the non-debug zip into a folder with no spaces, e.g. `C:\nenrin-run`. **Expect:** `nenrin.exe`, `nenrin-parser.exe`, `README.md`, `LICENSE`, `NOTICE` side by side.
4. Get `security_big_sample.evtx` (`scripts/fetch-samples.sh` on any machine, or the URL that `scripts/fetch-samples.sh` builds from the repo, commit and path in `tests/samples.lock`); check SHA-256 is `b3f8498d8a99740f7381518fd332cbb67c0bfed0a5b4320d407e485b3ee682fb`. **Expect:** hash matches.

## Run

5. Double-click `nenrin.exe`. **Expect:** the window opens in the dark theme within 2 s with the empty state; no console window; Task Manager lists `nenrin.exe`.
6. Open `security_big_sample.evtx` with the file picker (`Ctrl+O` or the `Open file…` button; the app has no drag-and-drop). **Expect:** status bar reaches 62,031 events; the table scrolls without visible stutter; `nenrin-parser.exe` appears in Task Manager during the load.
7. Filter: Event ID `4624`, then add text `administrator`. **Expect:** the row count drops each time and the table updates in under half a second; clearing the filters restores 62,031.
8. Select a row, open the inspector. **Expect:** Fields shows the row's values; Provenance names the file, chunk and record id.
9. Open the Raw XML tab for that row. **Expect:** the record's XML text appears; for a file you did not change it shows no mismatch warning.
10. Export the filtered view: `Ctrl+E`, then `Export CSV…`, and pick a new file name. **Expect:** a file is written to the chosen folder with a `.manifest.json` beside it; its row count equals the filtered count; `Get-FileHash` of the original `.evtx` is unchanged from step 4.
11. Switch to the light theme (Ctrl+Shift+L). **Expect:** all panes switch to light; text stays readable in table, filter bar and inspector; Ctrl+Shift+L again returns to dark.

## Failure paths and Job Object

12. Close the app. Start it again and open the sample, then, while the status bar still shows loading, open Task Manager and end `nenrin-parser.exe`. **Expect:** the app stays open and shows the issue "the parser process stopped unexpectedly; the source is partial" in the issues list, with "1 partial source" in the status bar; no crash dialog; the UI still responds.
13. After step 12, open the sample again. **Expect:** it loads normally and a new `nenrin-parser.exe` appears.
14. Start a load of the sample and close the window while it is loading. **Expect:** within 5 s neither `nenrin.exe` nor `nenrin-parser.exe` is listed in Task Manager (Details tab).

15. Job Object, close the app. Open the sample, wait until the load finishes, then close the window with the title-bar close button. **Expect:** within 5 s neither `nenrin.exe` nor `nenrin-parser.exe` is listed in Task Manager (Details tab), and none reappears after 30 s. Repeat once with the load still running; same result.
16. Job Object, kill the app. Open the sample and, while the status bar shows loading, end `nenrin.exe` (not the worker) in Task Manager with "End task" (Details tab, "End process tree" off). **Expect:** `nenrin-parser.exe` disappears from the Details tab within 5 s, because closing the job handle kills the job (`KILL_ON_JOB_CLOSE`).
17. Job Object, kill the worker mid-load, again with attention to the job. Open the sample, end `nenrin-parser.exe` in Task Manager while loading, then open the sample again. **Expect:** the app shows that issue once (step 12), and the second load starts a new `nenrin-parser.exe` that is the only one listed; no stale worker from the first load remains.
18. Spawn-to-assign window (record only, not a pass or fail). The worker is spawned first and assigned to the job right after, so it is unlimited and unkillable-by-job for that short time. Open the sample five times in a row, ending `nenrin.exe` each time at a random moment within 1 s of the open (Task Manager "End task" on `nenrin.exe`). **Expect:** no result is required; record per attempt whether `nenrin-parser.exe` was still listed 5 s later. Any survivor goes to the orchestrator as a finding (audit 8b W8); do not try to fix it here.

## Record and report

Record in a text file: Windows version and build; CPU, RAM, GPU; display refresh rate; artifact run id and commit sha; per step pass or fail; time from double-click to first paint (step 5); time from opening the sample to 62,031 events (step 6); peak working set of `nenrin.exe` and `nenrin-parser.exe` during step 6 (Task Manager, Details tab, add column "Peak working set"); any dialog or log text verbatim; a screenshot for steps 6, 9 and 11; for steps 15 to 18 the Task Manager Details list after each attempt.

Report to the orchestrator: commit the text file and screenshots as `benchmarks/r1-windows-run.md` and `benchmarks/r1-windows-*.png` on `integrate/r1`, or send them to the orchestrator session. A failed step blocks the tag until the orchestrator records it in `docs/findings.md`.
