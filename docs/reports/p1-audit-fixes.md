# P1 audit 6 fixes

Base: `3a3b527` (integrate/p1). Branch: `claude/p1-audit-6-5d9095`. Items: A6-01, A6-02,
A6-03, T9 and T11 from `docs/audits/audit-6-p1.md`.

## Commits

| Commit | Item | Reason |
|--------|------|--------|
| `4612c10` TEST: assert level 4 Level cell has no LogAlways tooltip | A6-01 | Break B6 survived: no test checked that a non-zero level gets no LogAlways tooltip. |
| `5b72084` DOCS: remove duplicated doc summary lines | A6-02 | The doc pass in `a3b4d34` left two summaries on 14 items; rustdoc rendered both. |
| `6d5c6f7` DOCS: correct render_td and Severity doc comments | A6-03 | Both docs described the code wrongly (level 0 tooltip; app overrides only level 0). |
| `3962d4b` REFACTOR: name severity marker shape and gap sizes | T9 | The Level width test hard-coded `16.0`; a change to the shape or gap would not reach it. |
| `fe8c791` FIX: detect hard links to an input in the --out guard | T11 | `canonicalize` does not see a hard link, so `--out` could overwrite evidence through a second name (hard rule 1). |

## Changes

- A6-01: new test `level_four_reads_information_without_a_tooltip` in `crates/app/src/table.rs`.
  Literals (`"Information"`, tip `None`) come from the owner decision of 2026-12-04: only level 0 is LogAlways.
- A6-02: removed the older duplicate line in `data.rs` (5), `store.rs` (2), `table.rs` (1),
  `theme.rs` (2), `load.rs` (2) and `model.rs` (1). Where the summaries differed, the line from
  `a3b4d34` was kept (checked with `git blame`). The scan over adjacent `///` lines in `crates/`
  found two more items the audit did not list:
  - `table.rs` `Source::key_at`: the older two-line summary carried a fact the newer one lacks
    ("does not change when the sort direction flips"). Kept the newer summary and moved that fact
    to a second sentence.
  - `evtx_source.rs` `Run::check_truncation`: the newer summary sat below an older "why"
    paragraph. Moved the summary to the top and kept the paragraph.
  All other adjacent `///` pairs found are multi-line paragraphs, not duplicates.
- A6-03: texts as given in the audit.
- T9: `MARKER_SHAPE_PX = 10.0` and `MARKER_GAP_PX = 6.0` in `crates/app/src/severity.rs`, used in
  `marker`; the width test uses their sum.
- T11: `same_file` in `crates/app/src/main.rs` compares `(dev, ino)` under `#[cfg(unix)]` when
  both paths have metadata, then falls back to the canonicalise check. Std only, no new dependency.
  New test `out_may_not_name_a_hard_link_to_an_input` (unix only): temp file plus
  `std::fs::hard_link`; `check_out_path` must return the "--out names an input file" error.

## Break-checks

| Item | Break | Result |
|------|-------|--------|
| A6-01 | `cell`: `if col_ix == COL_LEVEL && row.log_always` to `if col_ix == COL_LEVEL` | new test FAILED; reverted |
| T9 | `MARKER_GAP_PX` set to `40.0` | `level_column_holds_the_widest_word_with_its_shape` FAILED; reverted |
| T11 | inode comparison replaced by a no-op, so the canonicalise check decides | `out_may_not_name_a_hard_link_to_an_input` FAILED; reverted |

No test survived its break.

## Checks

- `cargo fmt --all -- --check`: pass.
- `cargo clippy --workspace --all-targets -- -D warnings`: pass.
- `cargo test --workspace`: pass (app 51 passed, 3 ignored; all core suites pass).

## Skipped and not verified

- No `TWEAK:` line was added, edited or removed; the T9 and T11 TWEAK lines remain for the
  orchestrator.
- The `render_td` doc line is now 118 characters; rustfmt does not wrap comments, so it was left
  as one line.
- T11 does not close the race between the check and the later write; the audit notes this.
- Windows: the inode branch is unix-only; non-unix builds keep the canonicalise check. Not built
  on a non-unix target.
- No window run is needed: no change affects rendering beyond named constants with equal values.
