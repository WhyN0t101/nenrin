# M1 brief: in-memory store, filters, and the UI design plan

Status: approved for work. `main` holds M0 (GPUI spike, EVTX core) and the docs reorganisation. Rules in `AGENTS.md` apply to everything here. Scope contract: `docs/09-review-and-v0.1-scope.md`. Follow-ups from the M0 audits are in `docs/briefs/m0-brief.md` under "Carried-over leftovers".

## Goal

Two independent pieces run in parallel. (A) The core agent builds the in-memory event store with a time order, sorting and filters, and fixes the truncated-file bug found by audit 2. (B) A Design agent writes the UI design plan for v0.1, with no code. Nothing else is in scope: no window code, no query language, no indexes beyond what the gates need, no CLI, no export.

## Decisions (made by the owner on 2026-12-01)

1. **Windows open on workspace 3.** No part of this round opens a window; the rule is in `AGENTS.md` for later.
2. **Visual direction starts from the logo** (`docs/logo.svg`): dark tile `#1c1814`, amber `#e8b04b` accent, wood browns. The Design agent proposes; the owner approves before anything is built.
3. **Merging:** the orchestrator fast-forwards `main` after green CI and a clean audit. Agents never push.
4. **Defaults the owner can overturn:** scan-based filtering first (no bitmap indexes) and promote indexes only if the 60 ms gate is missed; new dependencies only `rustc-hash` and `memchr` for the core agent.

## Ground rules

- Measure before claiming. Every number has the command, the machine, and at least three readings. Re-run throughput on an idle machine: say so in the report if the machine was loaded (check `uptime`).
- Test first. Each fix and each new logic path has a test that fails when it is reverted; prove it once locally and say so in the report.
- Core agent: `export CARGO_TARGET_DIR="$HOME/.cache/nenrin-target-core"`; do not build `nenrin-app`. Never create `target/` in the repository.
- No `sudo`, no `pacman`. No new dependency beyond the list above without asking.
- Commits go to your own branch only. Never push.

## Part A: store and filters (agent `core-evtx`)

Files owned: `crates/core/**`, `tests/fixtures/**`, `tests/samples.lock`, `scripts/**`, `NOTICE`.

Do these in order, one logical change per commit.

1. **Truncated and garbage files.**
   - A file cut inside a chunk, or shorter than its header declares, must yield `SourceStatus::Partial` and an issue (new code, for example `TruncatedChunk`), not `Complete`. Add hostile tests that cut `security.evtx` at several points (mid-chunk, at a chunk boundary, header only).
   - When the header is rejected, `chunks_empty` is `0`.
   - In `scripts/fetch-samples.sh`, delete an older copy of the file on a hash mismatch.
2. **Store (`store` module).**
   - Struct-of-arrays columns indexed by a `u32` row id in insertion order: `ts_utc_ns`, `ts_raw`, status and precision, `source_ix`, `chunk_index`, `event_record_id`, `event_code`, `provider`, `channel`, `host`, `user`, `domain`, `level`, `severity`, `flags`.
   - Interned strings (`u32` ids with an "absent" sentinel) for provider, channel, host, user, domain; the message text in one UTF-8 arena with `(offset, len)` per row. Follow `docs/02-architecture.md` section 4 for v0.1 only: no roaring, no `.nrn` file.
   - A builder that appends `Event` values, and read accessors that return a lightweight row view (owned `String` only at the edge). No `unwrap`, `expect` or panicking indexing (the crate denies them).
   - A time order: `Vec<u32>` sorted by `(ts_utc_ns, row_id)`, unknown and out-of-range timestamps last. Ascending and descending display come from the same permutation (iterate it reversed); columns never move.
3. **Filters (`filter` module).**
   - Fields: time range, event code, channel, provider, host (computer), level, and a case-insensitive text substring over the message.
   - Semantics: AND across fields, OR within a field. An empty field means no constraint.
   - Output: the matching row ids in display order plus the count, for either sort direction; a page accessor `rows(range)` for the table.
   - Convert string filters to interned ids once, then scan the columns; the text scan runs over the arena only for rows that survived the cheaper checks. Report the trade-off you chose for case-insensitive search (memory versus speed).
4. **Oracle test.** A naive implementation (iterate every event, apply the same predicate) must return exactly the same ids and order as the store for randomised filters on a seeded dataset (`ChaCha8Rng` or a small deterministic generator; add `rand_chacha` only if you need it and ask first), including empty results and unknown timestamps.
5. **Scale tests.** A helper (integration-test code, not shipped in the library) that parses `security_big_sample.evtx` once and replicates its events to 1M and 5M rows with distinct `source_ix` and shifted timestamps. `#[ignore]` benchmarks print: build time, peak RSS (read `/proc/self/status` `VmHWM`), filter latency for one facet, boolean plus time range, and text search, each at 1M and 5M, three readings each.
6. **Re-run EVTX throughput** (`evtx_throughput`) on an idle machine and report the numbers beside the M0 ones.

Allowed new dependencies: `rustc-hash` (interner), `memchr` (substring search). Ask before `rayon`: promote it only if a gate is missed.

## Part B: UI design plan (agent `design-plan`)

Files owned: `docs/design/**` and `docs/logo-small.svg`. **No code, no builds, no windows.** Read-only on everything else.

Skills: invoke `frontend-design` if available.

Write `docs/design/v0.1-ui.md` as a plan the owner can approve, in full sentences, covering:

1. **Reuse check.** What `gpui-kit` 0.12.0 and `gpui-component` already provide (read the crate sources under `~/.cargo/registry/src/*/gpui-component-*`; do not build): `DataTable`, inputs, selects, tabs, resizable panels, theme and colour tokens, title bar, scrollbars. List what to reuse and what has no counterpart. Classify each UI part as none, minor, component or architectural change.
2. **Layout.** Filter bar, table, inspector, status bar as in `docs/02-architecture.md` section 7.3, cut to v0.1 (no query language, chips or histogram). Dimensions, collapse behaviour, minimum window size.
3. **Table.** The M0 spike showed descenders clipped at 24 px rows. Propose row height and font size that avoid it, column widths per column (time sized to its content), truncation and tooltip behaviour, frozen time column, selection, keyboard map (`j`/`k`, `/`, `Esc`, page keys).
4. **Filter bar.** Controls for each v0.1 filter, how multiple values are entered, the empty-result state, the pending state while a filter runs.
5. **Inspector.** Fields, Provenance and Raw XML tabs; what each shows; the "source file moved" state.
6. **Look.** A palette derived from the logo with dark as default and light as a second theme, contrast ratios computed for text and the severity markers (shape plus text, never colour alone), typography (propose bundled fonts and check their licences are permissive), and the empty state with the logo.
7. **Window chrome on Hyprland.** Hyprland has no server-side decorations; say what the toolkit draws and whether a custom title bar is needed.
8. **Windows and DPI.** Anything that differs at 150% scale or on Windows.
9. **Logo variants.** Write `docs/logo-small.svg`: a simplified mark (three thick rings and the amber ring) that stays legible at 16 to 32 px; list the export commands (`rsvg-convert`, `.ico`) in the document, without generating binaries.
10. **Open decisions for the owner**, each with a recommendation first, and a build order of small UI slices.

Done when the document answers every item, every claim about a crate is traced to a file and line in its source, and anything not checked is listed under "Not verified".

## Targets

- Filter over 1M events, one facet and a time range: under 60 ms (to be measured, then confirmed or revised).
- Peak RSS at 5M events: report it; the plan's target is under 1.5 GB.
- Oracle test: zero differences over at least 1,000 randomised filters.
- No panic on any sample or truncation.

## Rollback

Each part lives on its own branch; failing a gate in one does not affect the other.

## Order of work

A and B run in parallel in separate worktrees. Then: merge both into `integrate/m1`, run the gates, a targeted audit (a comprehensive one if the store changes behaviour in more than one area), and fast-forward `main` after green CI.

## Verification

Local: `cargo fmt --all -- --check`, `cargo clippy -p nenrin-core --all-targets -- -D warnings`, `cargo test -p nenrin-core`. CI runs everything on Linux and Windows after the orchestrator pushes. An independent audit pinned to the merged commit follows.

## Done when

Part A: every item done or deferred with a reason, gates met or the miss reported with numbers, reverts proven. Part B: the document is complete and the owner can approve or change it.

## Carried over from audit 3 (M1)

Owner decision needed before the table slice: **F1, descending order of unknown timestamps.** Today descending is the ascending order reversed, so rows without a valid timestamp come first. Recommendation: descending lists the known rows newest first, then the unknown and out-of-range rows in row order (unknown last in both directions), as the UI plan says. This needs `rows()` to split at the `known` boundary and the oracle's expectation to change.

Core agent, next round (test first):
- [ ] F2: test for the `partial_tail` subtraction in `chunks_empty` (cut `security.evtx` at `HEADER + 30*CHUNK + 29_824`: `chunks_ok=26`, `chunks_skipped=1`, `chunks_empty=4`), and for `declared > whole + partial` in `TruncatedFile`.
- [ ] F3: document that text search uses simple Unicode lowercase, not full case folding (Greek final sigma misses `ΑΣ` against `ΑΣΤΡΟ`; `ß` does not fold to `ss`), or lowercase per `char`.
- [ ] F4: make the row and arena limits parameters so `TooManyRows` and `ArenaFull` can be tested; rename the interner overflow error.
- [ ] F5: `checked_add` in `store.rs` row accessors. F9: `try_reserve_exact` or a doc comment on `with_capacity`.
- [ ] F6: key the "sorts last" rule on `status != Unknown && != OutOfRange` before any source emits `AssumedTz`.
- [ ] F8: the UI trims text filters; the core stays exact.
- [ ] Commit hygiene: dependency justification line in the body (rule 7), subject at most 72 characters.

Design agent: F10 fix three citation lines (`date_picker.rs`, `resizable.rs`, `title_bar.rs`); F11 lighten the dark control line (about `#857458`) or restrict controls to base and chrome surfaces and add the `raised`, `hover` and `selected` pairs to the contrast table.
