# Audit 7: M2c (filter bar, ADR-032, inspector, Local zone)

Scope: `git diff 70969ae..5db40de` (`integrate/m2c`), judged against `docs/briefs/m2c-brief.md`, ADR-027, ADR-028, ADR-032, `docs/design/v0.1-ui.md` and `docs/09`. Read-only: no code changed, no window opened, nothing pushed. Agent reports were treated as claims.

**Verdict: no blocker.** 0 blockers, 0 major, 11 minor (F1 to F11), 6 notes (N1 to N6).

## Checks run

| Check | Result |
|-------|--------|
| `cargo fmt --all -- --check` | pass |
| `cargo clippy --workspace --all-targets -- -D warnings` | pass |
| `cargo test --workspace` (`CARGO_TARGET_DIR=~/.cache/nenrin-target`) | pass, no failures (core 91 lib + integration suites; app 94 tests, 3 ignored) |
| `grep -rn "TWEAK:" crates/` | no output (item 12) |
| Break proofs (item 9) | 14 breaks run, 13 caught, 1 survived (F4); every file restored, `git status` clean |

## Findings

| # | Sev | Where | Finding | Suggested fix |
|---|-----|-------|---------|---------------|
| F1 | minor | `crates/app/src/shell.rs` `run_filter` (early `return` on `Err(errors)`) | `filtering` is set to `true` after 150 ms by a running scan. If the next form change is invalid (bad time or event id), `request_filter` bumps `filter_gen`, `run_filter` returns early, and the old scan's result is dropped by the generation check without clearing `filtering`. The table stays dimmed at 0.6 and the status bar says "Filtering" until the next valid filter. Found by reading; no test covers it (shell has no test of `filter_gen`, debounce or `filtering`). | Set `self.filtering = false` on the invalid-form path, and extract the generation logic into a plain struct so it is unit-testable. |
| F2 | minor | `shell.rs` `run_filter` | Brief B1 says "a newer filter cancels an older one". Only the result is dropped; the scan runs to the end on the background executor. Typing quickly at 1M rows queues several full scans. The code comment admits it. | Pass an `AtomicBool` into the scan, or document the limit in ADR/design. |
| F3 | minor | `crates/core/src/evtx_source.rs` `ACTOR_BY_EVENT_ID` | The table covers the brief's ids plus 24 extras, but siblings with the same field layout fall back to Target-then-Subject, so `user` becomes the group or computer account. Examples: 4727, 4730, 4731, 4734, 4735, 4737 (group created, deleted, changed: `TargetUserName` is the group), 4741 to 4743 (computer account objects), 4754, 4758, 4759. Same defect ADR-032 fixes for 4728/4732, left in the neighbours. | Add the missing group and computer-account ids as Subject, with tests, or note the fallback limit in ADR-032. |
| F4 | minor | `crates/core/src/raw_xml.rs` `raw_xml` | No test for a truncated file (last chunk partly present). Break proof: widening the range check to `end > len + 1_000_000` left all 11 `raw_xml` tests green. Brief item 4 names "truncated file". Behaviour is correct by reading (a partial last chunk returns `ChunkOutOfRange`); it is just untested. | Add a test that truncates a copy of the fixture by one byte, with the matching fingerprint (size updated), and expects `ChunkOutOfRange`. |
| F5 | minor | `raw_xml.rs` + `crates/app/src/rawxml.rs` `map_error` | `RawXmlError::Io` (for example permission denied) is mapped to `MovedReason::Missing`, so the tab says "Source file not found" for a file that exists but cannot be read. | Add a `MovedReason::Unreadable` or show `RawXml::Failed` with the OS message. |
| F6 | minor | `rawxml.rs` `load` / `verify_chosen` | A chosen file is hashed once in `verify_chosen`, then read by `raw_xml` after `adopt_mtime` replaces the recorded mtime with whatever the file has at that moment. A swap between the two steps is not detected (evidence is not modified; only the XML shown could come from another file). The original path is checked by size and mtime only, which matches design 5.4 and ADR-028. | Keep the verified fingerprint (size, mtime from the same `metadata` call as the hash) and pass it to `raw_xml`; or document the window. |
| F7 | minor | `crates/app/src/tz.rs` `parse_in_zone` | `utc_secs * NS_PER_SEC` is unchecked. `parse_wall_ns` guards the wall value, but the zone offset (up to a day) can push the UTC value past `i64::MAX` ns: typing `2262-04-11 23:00:00` in a zone west of UTC overflows (panic in a debug build, wrap to a wrong bound in release). Typed input is untrusted under hard rule 3. Read from code; not run. | `utc_secs.checked_mul(NS_PER_SEC)?.checked_add(...)` and return `None`. Add a test at the limit. |
| F8 | minor | `crates/app/src/data.rs` `row_text` | A row with status `OutOfRange` shows "unknown time" in the Time column (`has_instant()` is false for it). The inspector shows the words and `ts_raw` correctly (`inspector.rs` `time_status_text`), so audit 5 item 6 is closed in the inspector but not in the table cell. | Show "out of range" (or `ts_raw`) in the cell; the status word is already available. |
| F9 | minor | `crates/app/src/theme.rs`, `filterbar.rs`, `shell.rs` | `Palette::field_underline`, `Palette::error_border` and `DIMMED_TABLE_OPACITY` are never read; each has `#[allow(dead_code, reason = "read by the M2c filter bar, not wired yet")]`, now false. The filter bar draws the underline with the `AMBER` constant and the table dims with a literal `0.6`. Design section 6 lists them as the tokens in use. Dark values are right; light theme would not follow the token. | Use the tokens and drop the `allow`s, or remove the tokens and update design section 6. |
| N1 | note | `evtx_source.rs` | 4648 is mapped to Target as the brief says; in the Windows definition Subject is the account that used explicit credentials and Target the account whose credentials were used. Owner decision, kept as specified; worth a line in ADR-032. | None. |
| N2 | note | `tz.rs` `to_wall_ns` | Saturates at `i64::MAX`, so a valid instant within a day of 2262-04-11 shows a clamped wall date in a zone east of UTC. Pinned by a test (`the_wall_shift_saturates_instead_of_wrapping`). Stored values are not touched; this is display only. | Accept, or show the UTC value there. |
| N3 | note | `shell.rs` `toggle_zone` / `FilterBar::set_zone` | Every zone toggle emits `Changed` and rescans the store, even with no time filter set. Correct, wasteful. | Emit only when `from` or `to` is non-empty. |
| N4 | note | `crates/app/Cargo.toml` | `chrono` is not named in the brief (the brief says "any new dependency" is out of scope and "if a tz database is needed, stop and ask"). Approval is recorded only in `docs/reports/m2c-app.md` ("orchestrator-approved"). AGENTS.md rule 7 asks for the orchestrator's approval and a body line; I could not see the commit body. | Orchestrator to confirm the approval is on record. |
| N6 | note | `crates/app/src/form.rs` `a_huge_range_is_refused_before_it_allocates` | Not a defect in the shipped guard: with the guard intact the test passes. With my break (`if false {` in place of the cap check) the test expands `1-4000000000` and allocates without bound (the orchestrator saw it pass 5 GB and stopped it), so it fails by memory exhaustion, not by an assertion. The test proves the cap but is unsafe to run against a regression. | Test the cap on a small bound (for example a `max` parameter of 10 with `1-11`), or run `parse_event_ids` behind a size limit; do not rerun the broken variant unbounded (`ulimit -v 4000000`). |
| N5 | note | `docs/reports/m2c-core.md` | The core agent says its check of the golden snapshot against the Windows definitions was "from memory". See item 2. | None. |

Docs drift:

| # | Sev | Where | Finding | Suggested fix |
|---|-----|-------|---------|---------------|
| F10 | minor | `AGENTS.md` layout table | The `crates/core` row lists no `raw_xml` module (the diff changed only the app row). The core agent said it did not own the file and asked the orchestrator. | Add `raw_xml` to the core row. |
| F11 | minor | `docs/09-review-and-v0.1-scope.md` line 138 | M2c still reads **next**. The brief's "Done when" requires section 5 updated. | Set M2c to done at the merge. |

## Checklist

1. **Brief compliance.** Every in-scope item is present: filter bar (text debounced 150 ms, from/to in zone, level, event id, channel, provider, computer, user, Clear all, empty-result state with per-filter buttons), inspector with Fields, Provenance, Raw XML and the moved state, Local zone toggle, non-EVTX keeps the view, `Drop for LoadHandle`, `FilterResult::get`, T1 hook, 65,535-source test, bench first-frame fields, dark control line. Out of scope: no issues panel work, light theme, Windows or export in the diff. Window-only items (filter at 1M, inspector, window close during load, `--bench` first frame) are pending window runs and were not run. Gaps: F1, F2, F9.
2. **ADR-032.** The table has the five Target ids (4624, 4625, 4634, 4647, 4648), the three group ids as Subject (4728, 4732, 4756), plus 24 extra Subject ids. One test per id, with literals; the test event carries both Subject and Target fields so a swap is visible. Fallback for unlisted ids is unchanged (Target, then Subject, then Sysmon `User`); a test pins it. 4647 (Subject fields only) falls back to Subject; a Subject id never falls back to the group. Snapshot `new_user_security`: only `user` and `domain` changed on the 4 rows (4728, 4720, 4732, 4732) and everything else is byte-identical. Independent source: the snapshot's own `message` field (taken from the fixture record) shows `SubjectUserName=WIN-QALA5Q3KJ43$ SubjectDomainName=WORKGROUP` and a group or new account in `TargetUserName`; together with the Windows event definitions (4720: Subject creates Target; 4728/4732: Subject adds a member to the Target group) the new values are right. I did not re-fetch Microsoft Learn. Findings: F3, N1, N5.
3. **Evidence safety.** The diff has no `OpenOptions`, `File::create`, `fs::write` or `.write(` outside test temp files; `raw_xml` and `verify_source_file` use `File::open` and `fs::metadata` only. `raw_xml` compares size, then mtime (`SizeChanged`, `MtimeChanged`) before reading; `verify_source_file` compares size, then SHA-256, not mtime (a copy has its own). Loader fingerprint is the one confirmed after ingest by `EvidenceGuard::verify`. "Moved" is `FileMissing` or `Io`; "changed" is size or mtime; both map to the design 5.4 states. Break proofs: mtime check removed fails `changed_mtime_is_mtime_changed`; SHA compare removed fails `verify_names_the_difference`. Findings: F5, F6.
4. **Hostile input.** Raw XML: missing file, size, mtime, out-of-range chunk (999 and `u32::MAX`, with `checked_mul`/`checked_add`), unknown record id, zeroed chunk magic, valid magic with garbage body, damaged record body each return a distinct error; the parser call is under `catch_unwind`. No `unwrap`, `expect` or panicking index in non-test code of the diff (grepped added lines; hits are `#[test]` code only). Event id list: caps the range at 10,000 (a break proof shows the cap is what stops `1-4000000000`: the test aborts without it). Time parse rejects bad dates, fractions over 9 digits and extra parts. Gap: truncated file untested (F4); unchecked multiply in typed time (F7).
5. **Time.** `ZoneMode` only changes text; `data.rs` test asserts the stored `ts_utc_ns` is untouched and `unknown time` stays. DST: spring gap, repeated hour (both east and west of UTC) and both-side conversion have tests with transition instants given as literals from the published rules; mutation min to max fails two of them. Out-of-range or unknown: inspector shows `ts_raw` and words (including "before 1677-09-21" and "after 2262-04-11"); table cell says "unknown time" for out-of-range (F8). Saturation note N2. Overflow F7.
6. **Filter correctness.** `users` is OR within, AND across, empty means none (`user_filter_is_or_within_and_and_across_fields`; the random oracle now includes `users`); a constrained field with all-unknown values matches nothing. `FilterResult::get` equals the page accessor in both directions and past the end (`get_matches_the_naive_order_and_the_page_accessor`); `rows` now calls `get`. No `.rows(` or `.page(` call is left in `crates/app/src`. Stale results: the generation check drops results of older requests (read from code; no test). F1, F2.
7. **Concurrency and lifecycle.** `Drop for LoadHandle` calls `cancel`; the test blocks on a loader that exits only after the flag is set, and it fails when `Drop` is emptied (10 s timeout). Non-EVTX open: `Finished::Rejected` sets only `error`, so dataset, filter bar and selection stay (loader tested; the shell branch is a one-line match, untested). Rejection needs an empty store and a failed report, so one good file among junk still loads (tested). A second open during a load cancels the running handle and starts a new one; the old poll task ends when it sees no handle. Window-close cancel is a pending window run. A valid EVTX with zero records replaces the view with an empty table (not tested, acceptable).
8. **Dependency.** `crates/app/Cargo.toml` adds `chrono` with `default-features = false, features = ["clock"]`; `Cargo.lock` adds one line (`"chrono"` under `nenrin-app`) and no package. `crates/core/Cargo.toml` has no GPUI or chrono. See N4.
9. **Tests.** Break proofs I ran (break, then result):

   | # | Break | Test that failed |
   |---|-------|------------------|
   | 1 | 4624 Target to Subject | `target_4624` |
   | 2 | Subject id falls back to Target | `subject_id_without_subject_fields_never_takes_the_group_as_user` |
   | 3 | `String` downcast removed | `panic_text_reads_str_string_and_other_payloads` |
   | 4 | mtime check off | `changed_mtime_is_mtime_changed` |
   | 5 | chunk range widened by 1,000,000 | **none (survived, F4)** |
   | 6 | `get` Desc branch wrong | `get_matches_the_naive_order_and_the_page_accessor` and three more |
   | 7 | `users` removed from the scan | `user_filter_is_or_within_and_and_across_fields` and three more |
   | 8 | SHA compare off | `verify_names_the_difference` |
   | 9 | `Drop for LoadHandle` emptied | `dropping_the_handle_cancels_the_running_load` |
   | 10 | rejection condition inverted | `a_file_that_is_not_evtx_is_rejected_so_the_view_stays` and `one_good_file_among_junk_still_loads` |
   | 11 | repeated hour: earlier to later | `a_repeated_hour_resolves_to_the_earlier_instant` and the Berlin twin |
   | 12 | id range cap off | `a_huge_range_is_refused_before_it_allocates` (fails only by unbounded allocation, N6) |
   | 13 | zone shift removed from the Time cell | `the_time_cell_is_shifted_by_the_zone_offset_and_unknown_stays_unknown` |
   | 14 | dark control line reverted | `control_lines_pass_3_on_raised_hover_and_selected` |

   Expected values are literals from the Windows definitions, the zone rules, the WCAG threshold or `sha256sum`/`stat` of the fixtures (the load test), not read from output. The 65,535 boundary test (`crates/core/tests/load.rs`) was not re-broken by me; the core report claims limit +1 and -1 breaks. Weak spot: shell logic (debounce, stale result, `filtering`, selection reset on load) has no test (F1).
10. **Contrast and tokens.** `contrast` in `theme.rs` is the WCAG 2.x formula `(L1 + 0.05) / (L2 + 0.05)`; the assertions use the literal `3.0`. Reverting the colour to `#7a6a53` fails the test. Control line `#908068` is 3.16 or more on selected per design 6.3, which matches the 3:1 test. Tokens unused: F9.
11. **Docs.** Design doc section 6 values match `theme.rs` (control line, underline, error border, dimmed opacity). `AGENTS.md` app row lists the new modules; core row lacks `raw_xml` (F10). `docs/09` section 5 still says M2c is **next** (F11). `docs/findings.md` rows for T1, T5, T13, T16, F11 and audit 5 items 3 and 6 still read open or scheduled; the AGENTS.md rule is that the merge commit updates them.
12. **TWEAK.** `grep -rn "TWEAK:" crates/` returns nothing. Nothing to judge.
13. **Open ledger items.**
    - Audit 5 item 3 (non-EVTX open destroys the view): closed in code (`Finished::Rejected`, loader tests); shell branch and window behaviour unverified until a window run.
    - Audit 5 item 6 (unknown and out-of-range times): closed for the inspector; the table cell still says "unknown time" for out-of-range (F8), so stays open for the cell.
    - Audit 5 item 11a (65,535 sources): closed (`load.rs` boundary test).
    - T1 (panic payload): closed; `panic_in_a_record_...` uses a `cfg(test)` hook and fails without the payload. The `chunks.next()` guard stays untested (core report, true).
    - T5 and T16 (`FilterResult::get`): closed; `Dataset::id_at` uses `get`.
    - T13 (`Drop for LoadHandle`): closed in code and test; the window-close run is pending.
    - F11 / audit 4 item 16 (dark control line): closed, tested.
    - Stay open: A6-04 (the 1M delta is "unexplained, not caused by the change"; `benchmarks/m2c-app.md`), P1-W1 first-frame numbers (need a window run), A6-07 (out of scope).

## Pending window runs (not done by me)

Filter at 1M; inspector open and Raw XML; window close during a load; `--bench` first frame at 62k and 1M; Local zone on a real DST date. Commands are in `docs/reports/m2c-app.md`.

## Not verified

No window was opened. The Windows event definitions were not re-fetched from Microsoft Learn. The 65,535 break proofs and the `new_user_security` snapshot diff were checked by reading, not re-broken. F1, F7 and F8 come from reading code and were not reproduced by a test.
