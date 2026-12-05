# M2c core report

Branch `claude/m2c-core-364c02` (the brief names `feat/m2c-core`; the session worktree branch was used). Nothing pushed.

## Commits

| Commit | Why |
|--------|-----|
| `1c56a2b` ADD: FilterResult::get without per-row allocation | Item 2 (T5, T16). `rows` now calls `get`; old accessors kept for the app. |
| `8e0e1da` ADD: raw XML source and file verification against the recorded fingerprint | Item 3. `crates/core/src/raw_xml.rs`. |
| `6cd05f6` ADD: user filter and facet counts for the filter bar pickers | Orchestrator request (a) and (b). |
| `9c4574b` ADD: per-source fingerprint on Loaded | Orchestrator request (c). |
| `ADD: per-event-id user attribution table (ADR-032)` | Item 1. |
| `ADD: panic payload in chunk panic issues and a record panic test hook` | Item 4 (T1). |
| `TEST: 65,535-source boundary at the loader` | Item 5. |

## API for the app agent

- `FilterResult::get(dir: SortDir, pos: usize) -> Option<u32>` (row ids are `u32`; there is no `RowId` type).
- `nenrin_core::raw_xml::raw_xml(path, &Locator, &Fingerprint) -> Result<String, RawXmlError>`. Checks size, then mtime, against the recorded fingerprint, reads only the named chunk. Variants: `FileMissing`, `Io`, `SizeChanged`, `MtimeChanged`, `ChunkOutOfRange`, `BadChunk`, `RecordNotFound`, `RecordUnreadable`.
- `nenrin_core::raw_xml::verify_source_file(path, &Fingerprint) -> Result<(), VerifyError>`: size first, then SHA-256. Variants `Hash`, `SizeDiffers`, `Sha256Differs`. Mtime is not compared (a copy has its own).
- `Filter.users: Vec<String>` (OR within, AND across, empty = none).
- `Store::{channel_counts, provider_counts, host_counts, user_counts}() -> Vec<(&str, u64)>`, most rows first, ties by name; rows with no value are not counted. Each call scans one column (not cached).
- `Loaded.fingerprints: Vec<Fingerprint>`, parallel to `reports` (size, mtime, SHA-256 as recorded at ingest and confirmed after). New `evtx_source::ingest_path_fingerprinted`; `ingest_path_with` is unchanged for callers.
- `<EventRecordID>` in the XML is not the locator's `event_record_id` (the EVTX record header id): the fixture has locator ids 1..4 and XML ids 111.. . The app must not show one as the other.

## Tests added (all with a break proof; each break was made, seen to fail, reverted)

- `store_filter.rs`: `get_matches_the_naive_order_and_the_page_accessor` (break: ignore Desc branch); `user_filter_is_or_within_and_and_across_fields` (break: remove users from facets); `facet_counts_list_each_value_with_its_rows` (breaks: count +2, sort by name only). Random oracle now includes `users`.
- `raw_xml.rs` (11 tests): success on every fixture record, missing file, size, mtime, chunk out of range (999 and `u32::MAX`), unknown record id, zeroed chunk magic, valid magic with garbage body (no panic), damaged record body (`RecordUnreadable`), verify accept/copy, verify size/SHA/missing. Breaks: size, mtime, range, id match, record-error match, verify size, verify SHA flipped; all fail a test.
- `load.rs`: fingerprints equal `sha256sum`/`stat` of the fixtures (69,632 bytes; hashes from `sha256sum`, not the code), input order (break: insert at front); 65,535 sources load, 65,536 refused (breaks: limit +1 and -1).
- `evtx_source.rs` unit: one test per id in the table (4624, 4625, 4634, 4647, 4648 Target; 1102, 4656, 4657, 4663, 4672, 4688, 4689, 4697-4699, 4702, 4719, 4720, 4722-4726, 4728, 4729, 4732, 4733, 4738, 4740, 4756, 4757, 4767 Subject), plus 4647 with Subject only, group change keeps the member in the message, Subject id never takes the group, unlisted id keeps the old heuristic. Breaks: 4624 and 4647 and 4732 switched, each fallback flipped, heuristic order flipped.
- `panic_in_a_record_...` (hook `PANIC_ON_RECORD`, `cfg(test)` thread-local) and `panic_text_reads_str_string_and_other_payloads`. Breaks: message without payload, `String` downcast removed.

## Golden snapshot `new_user_security`

Only `user` and `domain` changed, on 4 rows: 4728 `None`/`IE8Win7` to `WIN-QALA5Q3KJ43$`/`WORKGROUP`; 4720 `IEUser`/`IE8Win7` to the same; 4732 `Users` and 4732 `Administrators` (Builtin) to the same. Checked two ways: (1) the fixture's own raw XML (printed by `raw_xml`) shows `SubjectUserName=WIN-QALA5Q3KJ43$`, `SubjectDomainName=WORKGROUP`, `SubjectUserSid=S-1-5-18` on those records, and `TargetUserName` is the group (4728, 4732) or the new account (4720); (2) the Windows event definitions as I know them (4720: Subject = account that created, Target = new account; 4728/4732: Subject = who changed, Member and Group separate). I did not re-fetch Microsoft Learn in this session, so (2) is from memory; the per-id literals are in `ACTOR_BY_EVENT_ID` for the owner to confirm. Everything else in the snapshot is byte-identical (diff compared field by field).

## Judgement calls

- The table lists ids beyond the five Target ids and three group ids named in the brief ("Subject for most ids"): 1102, 4656, 4657, 4663, 4672, 4688, 4689, 4697-4699, 4702, 4719, 4720, 4722-4726, 4729, 4733, 4738, 4740, 4757, 4767. Review the list.
- 4647 is listed as Target per ADR-032; the real event has only Subject fields, so a Target id falls back to Subject. A Subject id never falls back to Target (it would put the group in `user`).

## Skipped / not verified

- `benchmarks/m2c-core.md`: not written; no measurement was asked for. Facet counts and the user filter were not timed at 1M rows.
- The panic guard around `chunks.next()` has no test (no way to force a panic there without a fault-injecting input); only the per-record guard is tested.
- `raw_xml` is not tested on a file with a bad chunk checksum, and was not run against the larger fetched samples.
- `AGENTS.md` layout table (new module `raw_xml`) not updated; I do not own that file. Orchestrator: add `raw_xml` to the `crates/core` row.
- `cargo clippy --workspace --all-targets` fails only at `crates/app/src/data.rs:172` (`Loaded` literal lacks `fingerprints`); that is app code. `cargo clippy -p nenrin-core --all-targets -- -D warnings`, `cargo fmt --all -- --check` and `cargo test -p nenrin-core` pass.
