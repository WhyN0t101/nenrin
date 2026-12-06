# MiniMax round 2, task 5: test-gap list

Scope: every `pub fn` in `crates/core/src/**/*.rs` (84 distinct names, read with `grep -rhn "pub fn"`). For each name I grepped the whole workspace (`crates/`) and marked hits as TEST when they sit in a `tests/` folder or after a `#[cfg(test)]` line in the same file. Names with zero TEST hits were traced one level to their callers. Read-only: no code, test or config file was changed, and cargo was not run.

Method limit: the grep is by name. A name shared by several types (`get`, `len`, `new`, `push`, `count`) can show a TEST hit that belongs to another type, so those names were not traced one by one. Gaps hidden behind a shared name are therefore not ruled out.

## Gap list

| Item | file:line | Risk | What a test should check (requirement) | Evidence (grep) |
|------|-----------|------|------------------------------------------|-----------------|
| `limits::Job::new` (Windows) | crates/core/src/host/limits.rs:65 | HIGH | Given a memory cap, the job sets a per-process limit equal to that cap and kills children when the job closes; an OS refusal is returned as `Err`. The cap value must reach the OS unchanged (no silent truncation). | `grep -rn "Job::" crates` gives only crates/core/src/host/mod.rs:131. limits.rs has no `#[cfg(test)]`. The code is `cfg(windows)`, so Linux test runs never compile it. |
| `host::default_worker_path` | crates/core/src/host/mod.rs:68 | HIGH | With no `worker_path` set, the worker is the file `nenrin-parser` (plus the platform executable suffix) in the directory of the running executable. | `grep -rn default_worker_path crates` gives the definition (68) and one caller, `Worker::spawn` at host/mod.rs:128. `ParserMode::Worker` appears in no core test; the only test-side worker spawns set `worker_path: Some(...)` (crates/parser/tests/worker.rs:41, crates/parser/tests/load_gate.rs:50, crates/app/src/loader.rs:113, crates/app/src/rawxml.rs:129). The default path is never resolved under test. |
| `raw_xml::raw_xml_with` (InProcess arms) | crates/core/src/raw_xml.rs:284 | HIGH | In `InProcess` mode the record XML is returned only after the check named by `check` passes (size and mtime, or SHA-256). A mismatch returns the matching `RawXmlError`, and no XML is parsed before the check. | `grep -rn raw_xml_with crates` gives the definition and one caller, crates/app/src/rawxml.rs:46, which always passes `ParserMode::Worker`. The two `InProcess` arms are reached by no test. The Worker arm is covered by the app test at crates/app/src/rawxml.rs:121. The in-process parse of untrusted EVTX is the uncovered path. |
| `limits::apply_self` (reached, not asserted) | crates/core/src/host/limits.rs:19 | HIGH | After `apply_self(bytes)` the process data limit equals `bytes`, and `no_new_privs` is set. A failed `setrlimit` returns `Err`, so the worker exits. | Reached: parser `main` calls it at crates/parser/src/main.rs:33, and the parser tests spawn the binary (`CARGO_BIN_EXE_nenrin-parser` at crates/parser/tests/worker.rs:41 and load_gate.rs:50). Not asserted: `grep -rn "RLIMIT\|no_new_privs\|NoNewPrivs\|Resource::Data" crates` finds no hit outside limits.rs. |
| `limits::Job::assign` (Windows) | crates/core/src/host/limits.rs:93 | MEDIUM | When the child cannot be put in the job, `assign` returns `Err`, and the caller kills the child and reports `WorkerNotFound`. The child must never run without the cap. | `grep -rn "\.assign(" crates` gives only crates/core/src/host/mod.rs:152. The error branch at host/mod.rs:152-155 is not reached by any test. `cfg(windows)` only. |
| `store::RowView::ts_precision` | crates/core/src/store.rs:232 | LOW | Returns the stored precision of the row, and `Unknown` when the column is absent. | `grep -rn ts_precision crates` finds the definition (232), the field (101), and the write in the store build path (333, 398). No caller uses the accessor. Dead-code overlap: task 4 covers this. |

Counts: HIGH 4, MEDIUM 1, LOW 1. Total 6 rows (cap 40 not reached).

## Checked and not listed (reached through a tested caller)

| Item | Reached by | Evidence |
|------|------------|----------|
| `export::format_rfc3339_ns` | `Cells::of` and `filter_fields` in crates/core/src/export.rs; tests check pre-1970, 2020 and 2100 timestamps | crates/core/tests/export.rs:199-201, 229-231, 344 |
| `evtx_source::ingest_path_with`, `ingest_path_fingerprinted`, `ingest_guarded` | `ingest_path` (evtx_source.rs:79), called by evtx_hostile tests | crates/core/tests/evtx_hostile.rs:147, 156; chain evtx_source.rs:79, 84, 96, 110 |
| `store::resolve` | `provider()`, `channel()`, `host()`, `user()`, `domain()` accessors (store.rs:258-278), which tests call | `grep -rn "\.provider()"` gives 3 hits in tests; `.channel()` 2 |
| `store::ts_status` | `Cells::of` in export.rs, reached by export tests | crates/core/tests/export.rs:199-201 (status column) |
| `store::domain` accessor | `row_text` in crates/app/src/data.rs:212, called by the test at data.rs:379 | data.rs:231, 379 |
| `time::has_instant` | export and filter paths, reached by export and store_filter tests | `grep -rn has_instant` lists 12 callers, all in production code under tested callers |

## Notes

- Items with TEST hits are not listed. Several of them are tested only by name (see method limit above).
- Job::new and Job::assign need a Windows run to be exercised. Nothing in this round checked the Windows build.
- The requirements are written from the code's doc comments and the call sites read in this round. They were not checked against the ADR text.

Counts: HIGH 4, MEDIUM 1, LOW 1.
