# r1-fu-core: no-new-privileges for the worker

## Commits

- `FIX: set no_new_privs in the worker before it reads a request` (audit 8b W7; owner approved the `rustix` `thread` feature, see `r1-fix-core.md`).

## Change

- `crates/core/Cargo.toml`: `rustix` features `["std", "process"]` become `["std", "process", "thread"]`. No other dependency or feature. `cargo tree -d` lists no duplicate `rustix`; 1.1.6 stays.
- `crates/core/src/host/limits.rs`: `apply_self` (Linux) calls `rustix::thread::set_no_new_privs(true)` after the memory cap. A failure returns the `io::Error`; the worker already maps any `apply_self` error to exit status 3 before it reads any input.
- `Cargo.lock`: no change. Features are not recorded in the lock file, so the diff stat is empty (`git diff --stat Cargo.lock`: nothing).

## Test

`parser/tests/worker.rs::the_worker_runs_with_no_new_privileges` (Linux only): spawns the real worker, waits for its header (sent after start-up), reads `NoNewPrivs:` from `/proc/<pid>/status` of the live process and expects `1`.

## Break proof

`set_no_new_privs(true)` changed to `false`: the test fails (assertion on the flag). Call restored; test passes.

## Checks

fmt, `clippy --workspace --all-targets -D warnings` and `cargo test --workspace` pass.

## Not verified

Windows: no change (`apply_self` is a no-op there; the Job Object stays the containment). Not built or run on Windows.
