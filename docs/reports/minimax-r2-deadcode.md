# minimax-r2-deadcode: independent re-check of the dead-code list

Re-checks section 2 of `docs/reports/minimax-review.md` (worktree `/home/whoami/Projects/nenrin-comments`,
branch `chore/comments-minimax`). Read-only: no code edited, no cargo run, no commit.

Checked in `/home/whoami/Projects/nenrin-review`, branch `chore/review-minimax` at `c500ef3`
(`CHORE: bump workspace version to 0.1.0`), which does **not** carry that report's nine doc
comments. Line numbers below are this worktree's. The report's `store.rs` numbers are this
file plus 1 after `Interner::get` (`store.rs:73`) and plus 2 after `RowView::id`
(`store.rs:211`); every other file matches.

Method: `grep -rn` over `crates/`, `tests/`, `benchmarks/`, `scripts/` for each name and for
its neighbours (field, type, error variant, wrapper), then `docs/` for the name and for the
feature it belongs to. A hit is **prod** when it is outside `#[cfg(test)]` and outside a
`tests/` directory, **test** otherwise. `#[cfg(test)]` starts at `store.rs:444`,
`time.rs:104`, `raw_xml.rs:299`, `evtx_source.rs:802`; `crates/core/tests` and
`crates/parser/tests` are test directories. There is no `benches/` directory in any crate and
no code under the root `tests/` (fixtures only).

## Rows

| # | Item | file:line (definition) | Hits | Docs | Verdict | Reason |
|---|---|---|---|---|---|---|
| 1 | `RowView::ts_precision` | `crates/core/src/store.rs:232` | def `store.rs:232`, body `store.rs:233` (prod); **no caller anywhere**; the column it reads is written at `store.rs:101` (field), `333` (reserve), `398` (push) (prod) | `docs/02-architecture.md:102`, `docs/06-decisions.md:146`, `docs/briefs/m1-store-brief.md:35` name the `ts_precision` column; `docs/design/v0.1-ui.md:268` lists the Fields tab (UTC, Local, raw FILETIME, source offset) with no precision field | DEAD | The getter has zero callers in production and in tests, and the approved UI design shows no precision field, so no documented plan reads it. |
| 2 | `Store::order` | `crates/core/src/store.rs:139` | def `store.rs:139`, body `store.rs:140` (prod); callers `store.rs:526`, `543`, `556`, `594` (test); production reads the crate-private field instead: `crates/core/src/filter.rs:239`, `324` (prod, `impl Store` at `filter.rs:200`) | `docs/audits/audit-3-m1.md:108` ("API the brief required and the UI will use"); `docs/briefs/m1-store-brief.md:38` requires the time order but names no `order()`; `docs/09-review-and-v0.1-scope.md` §4 item 5 defers the CLI without naming this API | TEST-ONLY | Every caller is a unit test; the app reads display order through `FilterResult`, and core reads the field directly. |
| 3 | `StoreBuilder::with_capacity` | `crates/core/src/store.rs:324` | def `store.rs:324` (prod); callers `store.rs:592`, `658`, `662` (test), `crates/core/tests/store_scale.rs:53` (test, `#[ignore]`d benchmark); production builds with `StoreBuilder::new()` at `crates/core/src/load.rs:110` | `docs/reports/m1-core-store.md:18` ("test-only code"), `benchmarks/m1-store.md:10` (1.5 GiB gate met only with it), `docs/audits/audit-3-m1.md:39` F9 | TEST-ONLY | Only unit tests and the ignored scale benchmark call it; no production path reserves. |
| 4a | `StoreBuilder::with_limits` | `crates/core/src/store.rs:316` | def `store.rs:316`, body `317` (prod); caller `store.rs:606` in `tiny()` (test) | `docs/reports/lean-pass.md:23` K8 ("keep": only way to exercise the overflow paths), `docs/briefs/m2a-window-brief.md:37` F4, `docs/reports/m2a-core.md:12` | TEST-ONLY | The only caller is the test helper `tiny()`; a documented decision keeps it for the overflow tests. |
| 4b | `StoreLimits` | `crates/core/src/store.rs:32` | def `store.rs:32`, `impl Default` `store.rs:41` (prod); field type `store.rs:306` (prod); enforced on every push `store.rs:367`, `370`, `377`, `382` (prod); parameter `store.rs:316` (prod); `StoreBuilder::new()` `store.rs:311` derives it and `load.rs:110` uses it (prod); tests `store.rs:605`, `611`, `613`, `627`, `629`, `644`, `646` | `docs/reports/lean-pass.md:23`, `docs/audits/audit-4-m2a.md:61` (defaults = format limits), `docs/reports/m2a-core.md:12` | WRONG | The type is used by every production load (default limits in `StoreBuilder::new()` at `load.rs:110`, enforced in `push`), so it does not belong in a dead-code list; the report's own text says "intended, not dead". |
| 5 | `instant_to_filetime` (free function, not an `Instant` method) | `crates/core/src/time.rs:95` | def `time.rs:95` (prod); callers `time.rs:169`, `171` (test, in the `filetime_round_trips` proptest) | `docs/reports/lean-pass.md:17` K2 ("keep": oracle for `filetime_to_instant`), `docs/audits/audit-6-p1.md:91` T4 reject (no non-test caller), `docs/audits/audit-1-m0.md:100` | TEST-ONLY | The only callers are the round-trip property test, and two documents record the decision to keep it as that oracle. |
| 6a | `verify_source_file` | `crates/core/src/raw_xml.rs:263` | def `raw_xml.rs:263` (prod); doc reference `raw_xml.rs:81` (prod comment); callers `crates/core/tests/raw_xml.rs:10` (import), `133`, `135`, `143`, `148`, `152`, `155` (test); the app verifies through `raw_xml_with(..., SourceCheck::Sha256)` at `crates/app/src/rawxml.rs:46`, reaching `raw_xml_verified` (`raw_xml.rs:150`); the "Verify hash" button `crates/app/src/pane.rs:334-341` goes through the same path | `docs/design/v0.1-ui.md:296` ("Verify hash" re-hashes the file at the current path: implemented by `raw_xml_verified`, not by this function), `docs/reports/r1-core.md:30` ("unchanged"), `docs/briefs/r1-release-brief.md:49` F6 (superseded) | TEST-ONLY | Only the core integration test calls it; the documented "Verify hash" and "choose another copy" paths are served by `raw_xml_verified`. |
| 6b | `VerifyError` | `crates/core/src/raw_xml.rs:68` | def `raw_xml.rs:68` (prod); constructed only at `raw_xml.rs:271`, `277` inside `verify_source_file` (prod code of an unused function); matched at `crates/core/tests/raw_xml.rs:10`, `144`, `149`, `153` (test) | `docs/reports/m2c-core.md:21` (variants `Hash`, `SizeDiffers`, `Sha256Differs`) | TEST-ONLY | It is produced and matched only around `verify_source_file`, which has no production caller. |
| 7 | `RawXmlError::ChangedWhileReading` | `crates/core/src/raw_xml.rs:60` | decl `raw_xml.rs:60` (prod); encode arm `crates/core/src/ipc.rs:806` (prod); decode arm `crates/core/src/ipc.rs:851` (prod); app arm `crates/app/src/rawxml.rs:87` (prod); **no constructor** in `crates/core`, `crates/parser`, `crates/app` or any test; the host hands any decoded error to the caller at `crates/core/src/host/mod.rs:585`, decoded at `crates/core/src/ipc.rs:938` | `docs/reports/r1-core.md:31` (variant added with the R1 core round) | WRONG | Nothing in the tree constructs it, but `ipc.rs:851` decodes tag 10 from any peer and `host/mod.rs:585` passes it on, so a worker that is not the honest one can deliver it and the app arm is reachable; "no peer can ever send it" is false. |
| 8 | `ingest_to_vec` | `crates/core/src/evtx_source.rs:138` | def `evtx_source.rs:138` (prod); callers `evtx_source.rs:1005` (test), `raw_xml.rs:302` (import), `311` (test), `crates/core/tests/common/mod.rs:6`, `33`, `crates/core/tests/evtx_golden.rs:6`, `74`, `crates/core/tests/evtx_hostile.rs:8`, `92`, `crates/core/tests/load.rs:10`, `61`, `62`, `253`, `crates/core/tests/store_scale.rs:12`, `89`, `143`, `223`, `crates/parser/tests/worker.rs:9`, `106` (test); production ingests through `ingest_path_fingerprinted` (`load.rs:14`) and `ingest_guarded` (`crates/parser/src/main.rs:17`) | `docs/audits/audit-4-m2a.md:63` (callers "tests") | TEST-ONLY | Every caller is a unit, integration or worker test; both production ingest paths use the streaming entry points. |
| 9 | `load_evtx` | `crates/core/src/load.rs:71` | def `load.rs:71`, doc `70`, body `77` (prod); callers `crates/core/tests/load.rs:14` (import as `load_in_mode`), wrapper `26`, calls `56`, `98`, `110`, `138`, `151`, `169`, `179`, `190`, `204`, `226`, `238`, `244`, `254`, `266`, `306`, `317` (test); the app calls `load_evtx_with` at `crates/app/src/loader.rs:16`, `128`, `288`; `crates/parser/tests/load_gate.rs:11`, `72` and `crates/parser/tests/worker.rs:12`, `117`, `295` use `load_evtx_with` | `docs/briefs/m2b-real-data-brief.md:50` (historical: the app loader was to call it), `docs/audits/audit-5-m2b.md:107`, `docs/audits/audit-6-p1.md:95` (historical), `docs/09-review-and-v0.1-scope.md` §4 item 5 defers the CLI without naming it | TEST-ONLY | Its only user is the core load test through a local wrapper, and no document assigns it to the deferred CLI. |

Verdict counts over the 11 rows (9 numbered items, items 4 and 6 split into two):
DEAD 1, TEST-ONLY 8, DEFERRED-DESIGN 0, WRONG 2.

## Where my verdict differs from the first report

- **Item 4, `StoreLimits` (`store.rs:32`) — WRONG.** It is listed under "Dead or unused code", yet
  production uses it on every load: `StoreBuilder::new()` (`store.rs:311`) derives
  `StoreLimits::default()` (`store.rs:41`), `load.rs:110` builds the store that way, and `push`
  enforces the three limits (`store.rs:367-382`). The report's own text already says "intended,
  not dead"; the item does not belong in the section.
- **Item 7, `RawXmlError::ChangedWhileReading` (`raw_xml.rs:60`) — WRONG in reasoning.** The
  report's evidence that nothing constructs it holds (four hits, no constructor). The conclusion
  "no peer can ever send it" does not: `ipc.rs:938` decodes a `RawXmlFailed` frame with
  `decode_raw_xml_error` (`ipc.rs:851` maps tag 10 to this variant), `host/mod.rs:585` passes the
  decoded error to the caller, and `crates/app/src/rawxml.rs:87` maps it. Any worker that is not
  the honest one can produce it, so the variant is referenced by production on both sides of the
  protocol boundary.
- **Item 5 naming.** `instant_to_filetime` is a free function in `time.rs`, not
  `Instant::instant_to_filetime`; the verdict (TEST-ONLY) is the same.
- Items 1, 2, 3, 4a, 6a, 6b, 8, 9 agree with the report.

## Not verified

- No build, no test run, no clippy: the brief forbids cargo. Verdicts rest on grep, on the
  `#[cfg(test)]` boundaries listed above, and on reading the definitions.
- Reachability of `ChangedWhileReading` from a peer is read from the code path
  (`ipc.rs:938` -> `ipc.rs:851` -> `host/mod.rs:585` -> `crates/app/src/rawxml.rs:87`), not from a
  run.
- `docs/` was searched for each name and for its feature (CLI, inspector Fields tab, Raw XML
  "Verify hash", store limits, time round trip). A plan that exists only in an uncommitted brief
  or in the owner's head cannot be seen from here.
