# minimax-review: doc comments in `nenrin-core` and a read-only review

Branch `chore/comments-minimax`, worktree `/home/whoami/Projects/nenrin-comments`, from `main`.
Two jobs: (1) a one-line doc comment on every public function, struct, enum and trait in
`crates/core/src` that had none, (2) a read-only report with four lists.

No code was changed. The review lists are suggestions only; no `TWEAK:` line was written in
code, and no file outside `crates/core/src/**/*.rs` comment lines and this report was touched.

## 1. Doc comments added

Nine public items had no doc comment. Each got one line saying what it does and why it exists.

| File:line | Item | Comment added |
|---|---|---|
| `crates/core/src/export.rs:50` | `enum Format` | Output format of an export; the analyst picks it, the manifest records it. |
| `crates/core/src/export.rs:90` | `enum ExportError` | Why an export did not finish; a failed or cancelled run leaves no new output or manifest. |
| `crates/core/src/filter.rs:21` | `struct Filter` | The constraints a row must satisfy; built by the filter form or a pivot, taken by every scan and recorded in the export manifest. |
| `crates/core/src/ipc.rs:947` | `fn write_request` | Writes one request as a length-prefixed frame. |
| `crates/core/src/ipc.rs:952` | `fn read_request` | Reads and decodes one request frame; `Eof` when the peer closed the stream between frames. |
| `crates/core/src/ipc.rs:957` | `fn write_response` | Writes one response as a length-prefixed frame. |
| `crates/core/src/ipc.rs:967` | `fn read_response` | Reads and decodes one response frame; `Eof` when the peer closed the stream between frames. |
| `crates/core/src/store.rs:74` | `Interner::get` | Id of `s` when it was interned, otherwise `None`. |
| `crates/core/src/store.rs:212` | `RowView::id` | Row id this view was made from. |

(Line numbers are after the edit; `store.rs:74` and `store.rs:212` are the `pub fn` lines, the
comments sit above them.)

Left alone, with the reason:

- `crates/core/src/store.rs:452` `pub(crate) fn event` is a crate-private test helper, not a
  public item.
- `crates/core/src/evtx_source.rs:154-155` `pub(crate) const FILE_HEADER_BYTES`, `CHUNK_BYTES`
  are crate-private.
- Public struct fields, enum variants, `pub mod` and `pub use` lines are outside the task
  (functions, structs, enums, traits).

How the list was derived: a scan of every `pub fn`, `pub struct`, `pub enum`, `pub trait`,
`pub union` line in `crates/core/src/**/*.rs` whose preceding non-attribute line is not a
`///` line. The scan finds 151 items, 148 of them plain `pub` and 3 `pub(crate)`. Before the
edit 9 plain `pub` items and 1 `pub(crate)` item had no doc comment; after it, 0 and 1.

## 2. Dead or unused code

Evidence method: for every public item in `crates/core/src`, every reference in the workspace
(`crates/app/src`, `crates/parser/src`, `crates/core/tests`, `crates/parser/tests`, `crates/core/src`)
was classified as production or test (inside `#[cfg(test)] mod tests`, or under a `tests/`
directory). "No production caller" means the item is reachable only from tests.

1. `crates/core/src/store.rs:234` `RowView::ts_precision` — evidence: `grep -rn "ts_precision("
   crates` returns only this definition; the column `ts_precision` (`store.rs:102`) is written by
   the builder (`store.rs:335`, `store.rs:400`) and read by this getter, nothing else.
   Suggestion: show the precision in the inspector, or delete the getter.
2. `crates/core/src/store.rs:140` `Store::order` — evidence: `.order()` appears only at
   `store.rs:528`, `545`, `558`, `596`, all inside `#[cfg(test)] mod tests`; the app reads display
   order through `FilterResult::ids/get/rows` (`filter.rs:56`, `61`, `71`).
   Suggestion: delete it, or keep it and say in the doc that it is the unfiltered order for the
   deferred CLI.
3. `crates/core/src/store.rs:326` `StoreBuilder::with_capacity` — evidence: callers are
   `store.rs:594`, `660`, `664` (unit tests) and `crates/core/tests/store_scale.rs:53` (an
   `#[ignore]`d benchmark); `crates/core/src/load.rs:110` uses `StoreBuilder::new()`.
   Suggestion: call it from `load_evtx_with`, which already sums the file sizes at
   `load.rs:88-100`, or mark it test-only.
4. `crates/core/src/store.rs:318` `StoreBuilder::with_limits` and `crates/core/src/store.rs:32`
   `StoreLimits` — evidence: the only caller of `with_limits` is `tiny()` at `store.rs:607-608`
   inside `#[cfg(test)]`; production always uses the defaults (`load.rs:110`). The doc on
   `StoreLimits` already says the lowered limits are for tests, so this is intended, not dead.
   Suggestion: none required; worth knowing that no production path sets a limit.
5. `crates/core/src/time.rs:95` `Instant::instant_to_filetime` — evidence: the only references are
   the property test at `time.rs:169` and `time.rs:171`.
   Suggestion: keep it as the round-trip partner of `filetime_to_instant`, or delete both the
   function and its property.
6. `crates/core/src/raw_xml.rs:263` `verify_source_file` and `crates/core/src/raw_xml.rs:68`
   `VerifyError` — evidence: the only callers are `crates/core/tests/raw_xml.rs:133-155`; the app
   verifies through `raw_xml_with(..., SourceCheck::Sha256)`
   (`crates/app/src/rawxml.rs:46`), which reaches `raw_xml_verified` (`raw_xml.rs:150`).
   Suggestion: delete both, or use `verify_source_file` for the "choose another copy" path.
7. `crates/core/src/raw_xml.rs:60` `RawXmlError::ChangedWhileReading` — evidence:
   `grep -rn ChangedWhileReading crates` gives four lines: the declaration (`raw_xml.rs:60`), the
   IPC encode arm (`ipc.rs:806`), the IPC decode arm (`ipc.rs:851`) and an app match arm
   (`crates/app/src/rawxml.rs:87`). Nothing in `crates/core` or `crates/parser` constructs it, so
   no peer can ever send it.
   Suggestion: construct it in `hash_and_capture` (`raw_xml.rs:204`) when the file grows past the
   recorded size mid-read, or delete the variant, tag `10` and the app arm.
8. `crates/core/src/evtx_source.rs:138` `ingest_to_vec` — evidence: every caller is a test
   (`evtx_source.rs:1005`, `raw_xml.rs:311`, `crates/core/tests/common/mod.rs:33`,
   `crates/core/tests/evtx_golden.rs:74`, `crates/core/tests/evtx_hostile.rs:92`,
   `crates/core/tests/load.rs:61`, `crates/core/tests/store_scale.rs:89`,
   `crates/parser/tests/worker.rs:106`).
   Suggestion: it is fine as a test helper; say that in its doc line or move it behind
   `#[cfg(test)]`.
9. `crates/core/src/load.rs:71` `load_evtx` — evidence: the only user is
   `crates/core/tests/load.rs:14` (imported as `load_in_mode`); the app calls `load_evtx_with`
   (`crates/app/src/loader.rs:128`, `288`) because it passes its own `HostConfig`.
   Suggestion: keep it if the default-config entry point is wanted for the deferred CLI;
   otherwise delete it and let the tests build a `HostConfig`.

Not dead, checked because they looked unused: `IpcError::Io` (`ipc.rs:36`),
`LoadError::Store` (`load.rs:66`) and `VerifyError::Hash` (`raw_xml.rs:70`) are built by
`#[from]` conversions; `HostConfig::default_worker_path` (`host/mod.rs:68`) is passed as a
function value at `host/mod.rs:128`.

## 3. Unused or duplicated dependencies in `Cargo.toml` files

1. `crates/core/Cargo.toml:15` — `evtx = { ..., features = ["multithreading"] }`. Evidence: in
   `evtx 0.15.1` the only rayon user is `chunk_pipeline`
   (`evtx_parser.rs:718`, gated by `#[cfg(feature = "multithreading")]` at `evtx_parser.rs:25`),
   called from `serialized_records` (`evtx_parser.rs:845`) and `rendered_chunks`
   (`evtx_parser.rs:893`). Core uses only `EvtxParser::from_path` (`evtx_source.rs:120`),
   `with_configuration` (`evtx_source.rs:120`), `header()` (`evtx_source.rs:295`, `310`),
   `chunks()` (`evtx_source.rs:241`) and `EvtxChunkData::{number, validate_checksum, parse}`
   (`evtx_source.rs:348`, `383`, `392`); `EvtxParser::chunks()`
   (`evtx_parser.rs:692`) is a plain cursor and never reaches `chunk_pipeline`.
   Suggestion: drop `features = ["multithreading"]` and measure the worker's parse speed before
   and after. Not verified by a build: Cargo files are outside my file list.
2. No unused dependency found. Evidence, one use per dependency:
   `memchr` (`filter.rs:13`), `rustc-hash` (`store.rs:7`, `group.rs:3`), `rayon`
   (`filter.rs:14`), `evtx` (`evtx_source.rs:25-26`), `serde` (`model.rs:5`, `time.rs:3`),
   `serde_json` (`export.rs:19`, `evtx_source.rs:27`), `sha2` (`hash.rs:12`, `export.rs:20`,
   `raw_xml.rs:15`), `thiserror` (nine `#[derive(thiserror::Error)]`), `rustix`
   (`host/limits.rs:20`, `29`), `windows-sys` (`host/limits.rs:50-51`), dev `insta`
   (`crates/core/tests/evtx_golden.rs:21`), dev `proptest` (`time.rs:107`), dev `tempfile`
   (`hash.rs:202`, `crates/core/tests/evtx_hostile.rs:89`); app `jiff`
   (`crates/app/src/tz.rs:4`, `strip.rs:7`), app `gpui-kit` (`crates/app/src/main.rs` module tree);
   `crates/parser/Cargo.toml` has `nenrin-core` only (`crates/parser/src/main.rs:17-21`).
3. No dependency is declared in two of the three `Cargo.toml` files. The duplicated versions in
   `Cargo.lock` are transitive and cannot be fixed in our manifests: `sha2 0.10.9` comes from
   `oo7` via `gpui-pre-linux`, `jiff 1.0.3` from `gpui-base`/`gpui-component`, `rustc-hash 1.1.0`
   from `naga`/`wgpu` (`cargo tree -i` on each).
   Suggestion: none in `Cargo.toml`; a note for the maintainer only.

## 4. Duplicated helpers worth merging

1. `crates/core/src/hash.rs:84` `fingerprint_file` and `crates/core/src/hash.rs:113`
   `fingerprint_file_until` — evidence: both open the file, take `metadata()`, build a `Sha256`,
   a `1 << 20` buffer and accumulate `size`; about 20 lines are the same. The differences are the
   `cancel` check and the cap at the size seen at open.
   Suggestion: one private pass taking `cancel: Option<&AtomicBool>`; `fingerprint_file` calls it
   with `None`.
2. `crates/core/src/hash.rs:85` and `crates/core/src/hash.rs:117` — the same `io_err` closure in
   both functions.
   Suggestion: one private helper shaped like `io_at` (`export.rs:149`).
3. `crates/core/src/export.rs:512` `format_secs` and `crates/app/src/rows.rs:73`
   `civil_from_days` with `crates/app/src/rows.rs:88` `format_utc` — evidence: the same Hinnant
   civil-date arithmetic in core and in the app; the outputs differ only in the separator (`T` vs
   space) and the digits (9 vs 7).
   Suggestion: move `civil_from_days`, or one formatter with a separator and a precision, into
   `nenrin_core::time` and call it from both.
4. `crates/core/src/time.rs:82` `filetime_to_instant` and `crates/app/src/inspector.rs:106`
   `out_of_range_text` — evidence: the app repeats the
   `(i128::from(ticks) - FILETIME_UNIX_EPOCH_TICKS) * NS_PER_TICK` arithmetic to decide on which
   side of the `i64` range a FILETIME falls.
   Suggestion: a core helper that answers the range side, so the constants and the arithmetic
   exist once.
5. `crates/app/src/data.rs:33` `NANOS_PER_SEC` and `crates/app/src/tz.rs:6` `NS_PER_SEC` — the same
   constant under two names in one crate.
   Suggestion: one `pub(crate) const`.
6. The fixture path builder, same body in five test modules:
   `crates/app/src/exporter.rs:196`, `crates/app/src/loader.rs:177`,
   `crates/app/src/rawxml.rs:103`, `crates/core/src/evtx_source.rs:995`,
   `crates/core/src/raw_xml.rs:305`.
   Suggestion: one `#[cfg(test)]` helper per crate.
7. The poll-until-finished loop (600 tries, 50 ms apart) in four app tests:
   `crates/app/src/exporter.rs:201`, `crates/app/src/exporter.rs:219`,
   `crates/app/src/loader.rs:183`, `crates/app/src/rawxml.rs:109`.
   Suggestion: one `wait_until` helper; a failing test also pays 30 s per loop.
8. `crates/core/src/raw_xml.rs:56` and `:58` against `crates/core/src/raw_xml.rs:72` and `:74` —
   `SizeDiffers` and `Sha256Differs` exist in `RawXmlError` and in `VerifyError` with the same
   messages; `SizeChanged` (`raw_xml.rs:34`) and `SizeDiffers` (`raw_xml.rs:56`) both mean "the
   size is not the recorded one".
   Suggestion: one variant set; `VerifyError` goes away with item 6 of the dead-code list.

Deliberately not merged: `simple_lowercase` (`crates/core/src/filter.rs:87`) and `lower`
(`crates/core/tests/store_filter.rs:21`) are the same expression, but the test copy is the
independent oracle of the filter test and should stay separate.

## 5. Improvement ideas for the maintainer to mark with `TWEAK`

1. `crates/core/src/load.rs:110` — production builds the store with `StoreBuilder::new()` and
   default limits, and `with_capacity` (`store.rs:326`) has no production caller, so every
   column grows by doubling during a load. `load_evtx_with` already knows the total bytes
   (`load.rs:88-100`). Measure the peak RSS of the 5M load with and without a reservation before
   adopting.
2. `crates/core/src/store.rs:32` — `StoreLimits` is enforced on every `push`
   (`store.rs:372-384`) but only ever holds the format limits (`u32` rows and arena offsets), so
   a runaway load ends in the allocator, not in a typed `StoreError::TooManyRows`/`ArenaFull`.
   A cap derived from the 1.5 GiB gate would need an owner decision and a measurement.
3. `crates/core/src/raw_xml.rs:204` — a file that grows while it is read reports `SizeDiffers`;
   `ChangedWhileReading` (`raw_xml.rs:60`) is the precise variant and is never produced (see
   dead-code item 7).
4. `crates/core/src/export.rs:512` and `crates/app/src/rows.rs:73` — two copies of the date
   arithmetic that can drift apart (see duplicated helpers item 3).
5. `crates/app/src/inspector.rs:106` — the FILETIME range arithmetic duplicated from
   `crates/core/src/time.rs:82` (see duplicated helpers item 4).
6. `crates/core/src/store.rs:234` — `ts_precision` is stored per row and never shown; the
   Provenance tab could show it from data that already exists.
7. `crates/core/Cargo.toml:15` — the `multithreading` feature of `evtx` looks unused by core's
   code path (see dependencies item 1); a smaller worker binary and one rayon fewer is worth a
   measurement.
8. `crates/app/src/exporter.rs:201`, `:219`, `crates/app/src/loader.rs:183`,
   `crates/app/src/rawxml.rs:109` — the sleeping poll loops make a failing app test cost up to
   30 s each.

## 6. What was skipped and what was not verified

- No window run: this task touched comments and a report only.
- Nothing in `crates/app`, `crates/parser`, tests, Cargo files, scripts or `.github` was changed;
  app files are cited read-only.
- Item 1 of the dependency list and items 1, 2 and 7 of the improvement list need a build or a
  measurement that my file list forbids, so they are unverified suggestions.
- No test was added: comments only, and the review is read-only.
- The two `pub(crate)` items without a doc comment (`store.rs:452`, `evtx_source.rs:154-155`) were
  left as they are; they are not public items.

## 7. Commits

| Commit | Message | Reason |
|---|---|---|
| `ebcedd3` | `DOCS: add missing doc comments to public core items` | The nine doc comments of section 1; comments only. |
| `2ec3ae0` | `DOCS: add minimax review report` | This report. |
| (this commit) | `DOCS: list commits in minimax review report` | The table above; AGENTS.md asks a report to list its commits. |

Tests added: none, because nothing but comments and a report changed.

## 8. Command outputs

All three ran in `/home/whoami/Projects/nenrin-comments` with
`export CARGO_TARGET_DIR="$HOME/.cache/nenrin-target"`.

`cargo fmt --all -- --check`:

```
FMT_OK
```

(no diff output; exit status 0)

`cargo clippy --workspace --all-targets -- -D warnings` (last lines):

```
    Checking gpui-pre-platform v0.3.15
    Checking gpui-kit v0.12.0
    Checking nenrin-app v0.1.0 (/home/whoami/Projects/nenrin-comments/crates/app)
    Finished `dev` profile [optimized + debuginfo] target(s) in 3m 57s
CLIPPY_EXIT=0
```

`ulimit -v 12000000; timeout 900 cargo test -p nenrin-core` (test result lines, exit status 0):

```
     Running unittests src/lib.rs
running 126 tests
test result: ok. 126 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.03s
     Running tests/evtx_golden.rs
running 6 tests
test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s
     Running tests/evtx_hostile.rs
running 15 tests
test result: ok. 15 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s
     Running tests/evtx_out_of_range.rs
running 1 test
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
     Running tests/evtx_throughput.rs
running 1 test
test result: ok. 0 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 0.00s
     Running tests/export.rs
running 15 tests
test result: ok. 15 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s
     Running tests/histogram_group_pivot.rs
running 22 tests
test result: ok. 22 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.06s
     Running tests/load.rs
running 14 tests
test result: ok. 14 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.56s
     Running tests/raw_xml.rs
running 12 tests
test result: ok. 12 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
     Running tests/store_filter.rs
running 15 tests
test result: ok. 15 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.84s
     Running tests/store_scale.rs
running 3 tests
test result: ok. 0 passed; 0 failed; 3 ignored; 0 measured; 0 filtered out; finished in 0.00s
   Doc-tests nenrin_core
running 0 tests
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
TEST_EXIT=0
```

`git diff` on the code files: 10 added lines, all of them `///` comment lines; no code line was
added, removed or reformatted.

```
 crates/core/src/export.rs | 2 ++
 crates/core/src/filter.rs | 2 ++
 crates/core/src/ipc.rs    | 4 ++++
 crates/core/src/store.rs  | 2 ++
 4 files changed, 10 insertions(+)
```
