# MiniMax round 2: seven bounded tasks

Written 2026-12-06 after the v0.1.0 release. Target tool: OpenCode with MiniMax at high effort. Each block below is one self-contained prompt: paste it into its own OpenCode session, started in the folder named in its first line. The orchestrator checks every report against the code; nothing from these agents is merged on trust.

Order: run task 1 first. Tasks 2 and 3 read what task 1 writes, so start them when task 1 is done. Tasks 4, 5, 6 and 7 are independent and can run at any time next to the others.

| Task | Folder | Branch | Writes |
|------|--------|--------|--------|
| 1 user guide and release notes | `~/Projects/nenrin-docs` | `chore/docs-minimax` | `docs/user-guide.md`, `docs/release-notes-draft.md` |
| 2 link and reference check | `~/Projects/nenrin-docs` | `chore/docs-minimax` | `docs/reports/minimax-r2-links.md` |
| 3 claims against code | `~/Projects/nenrin-docs` | `chore/docs-minimax` | `docs/reports/minimax-r2-claims.md` |
| 4 second opinion on dead code | `~/Projects/nenrin-review` | `chore/review-minimax` | `docs/reports/minimax-r2-deadcode.md` |
| 5 test-gap list | `~/Projects/nenrin-review` | `chore/review-minimax` | `docs/reports/minimax-r2-testgaps.md` |
| 6 hostile-input read of ipc decode | `~/Projects/nenrin-review` | `chore/review-minimax` | `docs/reports/minimax-r2-ipc.md` |
| 7 doc comments for app and parser | `~/Projects/nenrin-comments` | `chore/comments-minimax` | comment lines in `crates/app/src`, `crates/parser/src` |

## Task 1: user guide and release notes

```
Working folder: ~/Projects/nenrin-docs (git worktree, branch chore/docs-minimax). Work only here.

You are a technical writer for Nenrin, a Rust forensic timeline viewer for Windows EVTX files (v0.1.0, released). Write two new files. Every statement of behaviour MUST be backed by the code; you MUST read the code before you write the claim.

Read first: AGENTS.md, README.md, docs/09-review-and-v0.1-scope.md, docs/design/v0.1-ui.md, docs/findings.md, docs/windows-run-checklist.md.

1. docs/user-guide.md, at most 120 lines. Sections: keyboard shortcuts (source: crates/app/src/main.rs and crates/app/src/table.rs), opening files, filter bar, histogram strip and brush, inspector tabs (Fields, Provenance, Raw XML, Groups), pivots, export (CSV and JSONL, manifest), UTC and local time, themes. After each claim put the source file in parentheses, for example (crates/app/src/main.rs). If you cannot find the source for a claim, delete the claim.
2. docs/release-notes-draft.md, at most 80 lines. What v0.1.0 does, then "Known limits": the Windows 11 manual run has not been done; the app is labelled a development build, not for casework; the window checks listed as unverified in docs/findings.md under "Window run 2026-12-06"; text search at 5M rows measured about 240 ms on a GitHub runner; the worker is crash and memory containment, not a sandbox. Take every number from docs/findings.md or benchmarks/; name the file.

Rules: plain English, short sentences, no marketing words, no emoji. Do not change any other file. Do not run cargo. Do not commit. Do not invent a feature, a shortcut or a number.
Done when: both files exist, every behaviour claim cites a file that you opened, and you reply with the two paths and a list of claims you deleted because you found no source.
```

## Task 2: link and reference check (read-only)

```
Working folder: ~/Projects/nenrin-docs (branch chore/docs-minimax). Work only here. This task changes no existing file.

You are a documentation checker for Nenrin. Find broken references and report them.

Checks:
1. Every relative Markdown link and every backticked path that looks like a repo file (docs/..., crates/..., scripts/..., benchmarks/..., tests/...) in README.md, AGENTS.md, CLAUDE.md and docs/*.md, docs/briefs/*.md, docs/design/*.md. For each, test that the file exists in this folder. Use ls or test -e.
2. Every "ADR-nnn" in those files and in crates/**/*.rs: it MUST exist as a heading in docs/06-decisions.md.
3. Every "docs/NN-name.md" section reference of the form "§4" or "section 5": list the ones where the target file has no such section.

Output: write docs/reports/minimax-r2-links.md with three tables (broken paths, missing ADRs, missing sections). Columns: file:line, the reference, what you found. If a check finds nothing, write "none found" and say how many references you tested.
Rules: do not edit anything except that one report. Do not run cargo. Do not commit. Do not guess: a reference you cannot test goes in a list "not tested" with the reason.
Done when: the report exists with the counts, and you reply with the path and the three totals.
```

## Task 3: claims against code (read-only)

```
Working folder: ~/Projects/nenrin-docs (branch chore/docs-minimax). Work only here. This task changes no existing file.

You are a fact checker for Nenrin documentation. Check every concrete claim against the code.

Files to check: README.md, docs/user-guide.md (if it exists now), docs/release-notes-draft.md (if it exists now), docs/windows-run-checklist.md.
A concrete claim is a keyboard shortcut, a command line flag, a command to run, a menu or button name, a file name, a number (sizes, limits, timeouts, row counts), or a statement of what the app does. Skip opinions and history.
For each claim find the code that decides it (crates/app/src, crates/core/src, crates/parser/src, scripts/, .github/workflows/) and open it. Do not rely on another document.

Output: write docs/reports/minimax-r2-claims.md as one table: file:line of the claim, the claim, the code file:line you checked, verdict TRUE, FALSE or UNCLEAR, and for FALSE or UNCLEAR what the code actually says. List the FALSE rows first.
Rules: do not edit anything except that report. Do not run cargo. Do not commit. If you cannot find the deciding code, the verdict is UNCLEAR, never TRUE.
Done when: every claim has a row, and you reply with the path and the counts of TRUE, FALSE and UNCLEAR.
```

## Task 4: second opinion on the dead-code list (read-only)

```
Working folder: ~/Projects/nenrin-review (git worktree, branch chore/review-minimax). Work only here. The report to check is at /home/whoami/Projects/nenrin-comments/docs/reports/minimax-review.md (read it by that absolute path; do not edit it).

You are an independent reviewer. Section 2 of that report lists public items in crates/core/src that it calls dead or unused. For each listed item, re-check it yourself:
1. grep the whole workspace (crates/app, crates/core, crates/parser, tests, benches) for every use of the item; list each hit as file:line and mark it production or test (inside #[cfg(test)] or under a tests/ folder).
2. Check whether the item is part of the documented design that is deferred, not dead: search docs/ for its name and for the feature it belongs to.
3. Give a verdict: DEAD (no use, not in a documented plan), TEST-ONLY, DEFERRED-DESIGN, or WRONG (the report missed a production use).

Output: write docs/reports/minimax-r2-deadcode.md, one row per item: item, file:line, hits, verdict, one-sentence reason. End with a list of items where your verdict differs from the first report.
Rules: do not edit code. Do not run cargo. Do not commit. Do not recommend a deletion; only give verdicts with evidence.
Done when: every item of section 2 has a row, and you reply with the path and the verdict counts.
```

## Task 5: test-gap list (read-only)

```
Working folder: ~/Projects/nenrin-review (branch chore/review-minimax). Work only here.

You are a test reviewer for Nenrin, a Rust forensic viewer. The project rule: every new logic path and every fix has a test; hostile-input paths have a malformed-input test.

Task: list public functions and methods in crates/core/src that no test calls directly or through a caller that a test exercises. A test is a #[test] function inside the crate, or a file under crates/core/tests, crates/parser/tests, or crates/app/src tests that reaches the item.
Method: for each pub fn in crates/core/src/**/*.rs, grep its name across the workspace; mark the hits that sit inside tests. Then trace one level: if the only callers are other functions, check whether those are tested.

Rank the untested items by risk: HIGH = parses or decodes untrusted bytes or paths, does arithmetic on time or sizes, writes files; MEDIUM = pure logic with branches; LOW = getters and trivial wrappers.
Output: write docs/reports/minimax-r2-testgaps.md: a table with item, file:line, risk, what a test should check in one sentence (as a requirement, not as the current output), and the evidence (your grep result). HIGH rows first. Cap the list at the 40 highest-risk items.
Rules: do not write tests. Do not edit code. Do not run cargo. Do not commit. Never write "untested" without a grep result as evidence.
Done when: the report exists, and you reply with the path and the number of HIGH, MEDIUM and LOW rows.
```

## Task 6: hostile-input read of the ipc decoder (read-only)

```
Working folder: ~/Projects/nenrin-review (branch chore/review-minimax). Work only here.

You are a security reviewer. Nenrin runs a worker process (nenrin-parser) that talks to the app over a framed binary protocol. Bytes from the worker are untrusted: a compromised or buggy worker can send anything. Project rule: no panic and no unbounded allocation on hostile input; parser and store code use typed errors, never unwrap, expect, or indexing that can panic.

Read: crates/core/src/ipc.rs (all of it), crates/core/src/host/mod.rs, crates/core/src/host/limits.rs, docs/06-decisions.md ADR-009.

Find, with file:line for each:
1. Every unwrap, expect, panic!, unreachable!, assert!, direct slice or array index, and `as` cast on a value read from the wire.
2. Every arithmetic operation on a wire value (a length, a count, an offset) without checked_ or saturating_.
3. Every allocation (Vec::with_capacity, vec![..; n], String::with_capacity, reserve) whose size comes from a wire value. Say what bounds it (MAX_FRAME, bytes left, a constant) or that nothing does.
4. Every loop whose iteration count comes from a wire value, and what bounds it.

For each finding give: file:line, the code line, the attack in one sentence (the bytes the worker would send and the result), and severity: PANIC, MEMORY, HANG or SAFE (checked and fine). Include SAFE rows only for allocations and loops, so the reader sees what you cleared.
Output: write docs/reports/minimax-r2-ipc.md. Do not suggest fixes beyond one sentence per finding.
Rules: do not edit code. Do not run cargo. Do not commit. Do not claim a panic without naming the exact line and input. If you are not sure, mark it UNSURE and say what you could not verify.
Done when: the report exists, and you reply with the path and the counts per severity.
```

## Task 7: doc comments for app and parser

```
Working folder: ~/Projects/nenrin-comments (git worktree, branch chore/comments-minimax). Work only here.

You are a Rust maintainer. Add a one-line doc comment (///) to every public function, struct, enum, trait and method that has none, in crates/app/src/**/*.rs and crates/parser/src/**/*.rs. The same job was done for crates/core/src in the last commits of this branch; follow the style of those comments (git log -3, git show).

Rules:
- The comment says what the item is for and why it exists, in one line of plain English. Never repeat the name ("Gets the id" is wrong).
- Check the code before you write: read the body and its callers. If you cannot tell what it does, skip it and list it in the report.
- Change comment lines only. Do not change any code, signature, attribute, import, test, or blank line outside the comment you add. No new TODO or TWEAK: lines. Do not edit or remove an existing comment.
- Skip pub(crate) and private items, struct fields, enum variants, and anything under #[cfg(test)].
- After editing run only: cargo fmt --all -- --check. Do not run cargo build, check, clippy or test. If fmt fails, fix the formatting of your comment lines only.
- Commit once: git add the changed files, message "DOCS: add missing doc comments to app and parser items". No co-author or attribution trailer. Do not push.
- Write docs/reports/minimax-r2-comments.md: the list of items you commented (file:line, item), and the list you skipped with the reason. Add it to the same commit.
Done when: git diff main...HEAD shows only added /// lines plus the report, fmt passes, and you reply with the commit hash and the two counts.
```
