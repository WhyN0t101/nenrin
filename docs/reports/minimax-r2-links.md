# MiniMax round 2, task 2: link and reference check

Date: 2026-12-06. Branch: chore/docs-minimax. Scope: README.md, AGENTS.md, CLAUDE.md, docs/*.md, docs/briefs/*.md, docs/design/*.md, and crates/**/*.rs for ADR references. Method: every relative Markdown link and every backticked repo path (docs/, crates/, scripts/, benchmarks/, tests/, .github/) was resolved from the folder of the file and tested with the shell `test -e` or glob. ADR numbers were matched against the `## ADR-nnn` headings of docs/06-decisions.md. Section references (§ and "section") were tested only where the target doc is named on the same line. Line numbers after `:` in code paths were stripped before testing; the line numbers themselves were not checked against file length.

Totals: path references tested 471, broken 27, not tested 2. ADR references tested 235, missing 0. Section references 152, tested 99, missing 0, not tested 53.

## 1. Broken paths

Category key: ABBR = abbreviated path (`docs/09` is docs/09-review-and-v0.1-scope.md); TASK1 = file that task 1 of this round is writing; PLANNED = path named in the design doc as a future file; MISSING = no file, no plan found in the docs.

| file:line | reference | what found |
|-----------|-----------|------------|
| README.md:41 | `docs/release-notes-draft.md` | not found. TASK1. Task 1 has not written it yet. |
| AGENTS.md:18 | `docs/release-notes-draft.md` | not found. TASK1. |
| docs/05-ci-windows.md:462 | `docs/release-notes-draft.md` | not found. TASK1. |
| docs/04-testing.md:21 | `docs/flaky.md` | not found. MISSING. |
| docs/04-testing.md:276 | `docs/flaky.md` | not found. MISSING. |
| docs/04-testing.md:371 | `docs/flaky.md` | not found. MISSING. |
| docs/04-testing.md:98 | `tests/e2e.rs` | not found. MISSING. |
| docs/04-testing.md:203 | `tests/fixtures/gen.rs` | not found. MISSING. |
| docs/04-testing.md:225 | `scripts/gen_evtx.ps1` | not found. MISSING. |
| docs/05-ci-windows.md:384 | `scripts/gen_evtx.ps1` | not found. MISSING. |
| docs/05-ci-windows.md:535 | `crates/ingest` | not found. MISSING. No ingest crate in the workspace. |
| docs/05-ci-windows.md:607 | `docs/windows-smoke.md` | not found. MISSING. |
| docs/windows-run-checklist.md:39 | `benchmarks/r1-windows-run.md` | not found. MISSING. benchmarks/ holds r1-app.md, r1-core.md, r1-fix-app.md, r1-fix-core.md. |
| docs/windows-run-checklist.md:39 | `benchmarks/r1-windows-*.png` | glob matches nothing. MISSING. |
| docs/briefs/m2c-brief.md:20 | `benchmarks/m2c-core.md` | not found. MISSING. |
| docs/findings.md:191 | `docs/09` | ABBR. Real file: docs/09-review-and-v0.1-scope.md. |
| docs/briefs/m2c-audit-brief.md:21 | `docs/09` | ABBR. |
| docs/briefs/m2c-brief.md:59 | `docs/09` | ABBR. |
| docs/briefs/m2c-fix-brief.md:24 | `docs/09` | ABBR. |
| docs/briefs/r1-audit-8a-brief.md:22 | `docs/09` | ABBR. |
| docs/briefs/r1-audit-8b-brief.md:22 | `docs/09` | ABBR. |
| docs/briefs/r1b-histogram-grouping-brief.md:3 | `docs/09` | ABBR. |
| docs/design/v0.1-ui.md:587 | `crates/app/src/empty.rs` | not found. PLANNED. No such file in crates/app/src. |
| docs/design/v0.1-ui.md:589 | `crates/app/src/ingest.rs` | not found. PLANNED. |
| docs/design/v0.1-ui.md:589 | `crates/app/src/status.rs` | not found. PLANNED. |
| docs/design/v0.1-ui.md:590 | `crates/app/src/filter_bar.rs` | not found. PLANNED. Real file: filterbar.rs. |
| docs/design/v0.1-ui.md:592 | `crates/app/src/raw_xml.rs` | not found. PLANNED. Real file: rawxml.rs. |

Count by category: TASK1 3, ABBR 7, MISSING 12 (including the glob), PLANNED 5 (of which two are renamed in the real tree: filter_bar.rs is filterbar.rs, raw_xml.rs is rawxml.rs).

## 2. Missing ADRs

none found. All 235 ADR references in the scope (docs and crates/**/*.rs) match a heading `## ADR-001` to `## ADR-033` in docs/06-decisions.md.

## 3. Missing sections

none found. Of the 152 section references, every one that names its target doc or sits in docs/design/v0.1-ui.md resolves to a numbered heading.

Five lines in docs/design/v0.1-ui.md (lines 74, 85, 157, 552 in the first pass) were flagged against docs/09 (for example "section 4.4", "section 5.5", "section 6.2", "section 12"). Those section numbers point to sections of docs/design/v0.1-ui.md itself, which has them (4.4, 5.5, 5.6, 6.2, 12). The flag was a matching error in this check, so they are not counted as missing.

## 4. Not tested

Placeholders (not fixed paths):
- docs/04-testing.md:379 `tests/<area>_<behavior>.rs`
- docs/briefs/m2c-fix-brief.md:37 `docs/reports/m2c-fix-<agent>.md`

Section references with no target doc named on the line (53). Reason: the target file cannot be read from the line, so the reference is not tested. Section references in docs/design/v0.1-ui.md that have no named doc (47) were tested against that file's own headings and all exist, so they are not in this list.

- docs/01-plan.md: 6 §2.1, 6 §4, 208 §7, 269 §2.4, 348 §2.4
- docs/03-tech-stack.md: 9 §2, 9 §3
- docs/05-ci-windows.md: 25 §3.1
- docs/06-decisions.md: 42 §7, 535 §4, 544 §4, 572 §3.3
- docs/07-debate.md: 312 §2, 312 §7, 317 §7
- docs/09-review-and-v0.1-scope.md: 28 §3, 28 §4, 30 §3.3, 31 §2.4, 34 §4, 35 §4, 39 §5, 75 §4, 115 §5, 116 §4.4, 117 §7.6, 118 §4.5, 120 §6.6, 121 §6.4, 122 §5, 123 §7, 123 §2.2, 161 §7, 175 §7, 238 §5, 250 §4
- docs/findings.md: 72 §5
- docs/briefs/m2a-window-brief.md: 7 section 10, 47 section 10, 49 section 6, 50 section 3.2
- docs/briefs/m2b-real-data-brief.md: 47 section 6, 48 section 10
- docs/briefs/m2c-brief.md: 33 section 4, 34 section 5, 46 section 6, 59 section 5
- docs/briefs/m2c-fix-brief.md: 13 section 6
- docs/briefs/r1-fix-brief.md: 46 §3
- docs/briefs/r1-fix2-brief.md: 11 section 6.4
- docs/briefs/r1-release-brief.md: 12 §4, 80 section 6, 105 section 5

Not tested: 2 placeholders and 53 section references, 55 in total.

## Notes

- The three TASK1 misses are the outputs of task 1 (docs/release-notes-draft.md). docs/user-guide.md already exists (71 lines). Re-run this check after task 1 lands.
- Line numbers after `:` in code paths were not checked against file length.
- Nothing was edited except this report. No cargo run. No commit.
