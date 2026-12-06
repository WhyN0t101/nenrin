# 09 — Review and v0.1 Scope Contract

This document records the review of documents 00–08 against the original brief,
the corrections made, and the scope contract for the first buildable release,
**v0.1**. Where this document and an earlier one disagree, this one wins; the
affected ADRs are superseded in `06-decisions.md` (ADR-025 to ADR-029).

Review date: 2026-11-30.

---

## 1. Verdict

The ten-agent plan is thorough and its forensic and performance reasoning is
sound. It does not match the brief. The brief asks for **one artefact source
(EVTX), a virtualised timeline, and basic filtering, with everything else
deferred**. The plan describes a three-source product with a custom query
language, a memory-mapped case format, a sandboxed parser process, an installer,
signing, SBOM, and a beta programme (~13 weeks, eight crates). The architecture
is kept as the **long-term target**; v0.1 is cut to the brief.

---

## 2. Findings

| # | Finding | Severity | Resolution |
|---|---------|----------|------------|
| F1 | **Scope drift.** Chromium, Plaso CSV, `.nrn` persistence, roaring indexes, query DSL, histogram, parser worker, installer, signing, beta were all in v1. | High | v0.1 contract (§3). Everything else moves to §4 "Deferred", unchanged and still designed. ADR-025. |
| F2 | **Platform framing wrong.** README: "Windows is the product, Linux is dev and CI". The brief targets Omarchy (Arch, Hyprland, Wayland) **and** Windows, developed on Omarchy. Wayland and Hyprland are never mentioned; the Linux dependency list is Debian packages and the CI Linux job assumes X11 libraries only. | High | Both platforms first-class. Native Wayland on Hyprland is an M0 gate. Arch package list added. ADR-026. |
| F3 | **EVTX timezone mapped incorrectly.** 02 §3.3 sets EVTX `tz_status = unknown` while also stating `SystemTime` is UTC. EVTX stores FILETIME in UTC; the UTC instant is known exactly. What is unknown is the *host's local zone*, a different fact. Marking the instant "unknown" would misrepresent the evidence and contradicts the brief ("stored in UTC with the source offset kept"). | High | EVTX: instant is UTC, source offset recorded as `0` with provenance "UTC by format". Host local zone is separate, optional case metadata, never applied silently. ADR-027 supersedes the EVTX parts of ADR-003/023. |
| F4 | **Hash choice inconsistent and non-standard for the domain.** Code design uses BLAKE3; tests (04 §2.4) assert SHA-256; the brief says inputs are hashed. Examiners cite SHA-256 (and MD5 for legacy hash-set matching) in reports. | Medium | SHA-256 is the recorded integrity hash. `blake3` and `xxhash-rust` dropped from v0.1. ADR-028. |
| F5 | **Provenance locator does not exist in the parser.** The plan stores a `record_offset` byte offset and re-renders raw XML "from source file + offset". `evtx 0.15.1` exposes `event_record_id`, `timestamp`, `recovered` and chunk iteration (`into_chunks`, `EvtxChunkData`), not a per-record byte offset. | Medium | Locator for EVTX is `(chunk_index, event_record_id)` plus the file hash. Raw XML is re-rendered by re-parsing that chunk. Verify in the M0 EVTX spike. ADR-028. |
| F6 | **GPUI pin is weaker than it reads.** `gpui-kit` and `gpui-pre` are published by one third-party maintainer (not Zed), `gpui-pre` is a republished Zed snapshot (`a36d485`), both ship weekly (0.12.0 and 0.3.15 on 2026-11-30, created 2026-09-03). An exact `=` pin protects against drift but not against yank, abandonment, or a single account. The brief asked for a pinned *revision*. | Medium | Keep `gpui-kit =0.12.0` as primary. Add `cargo vendor` snapshot of the GPUI family at each pin and name a direct Zed git-rev pin as the explicit fallback before egui. ADR-001 amended below. |
| F7 | **Targets presented as measurements.** README §4: "These are measured, not aspirational." Nothing has been built or measured. The 1.1 GB / 5M estimate, the 50 MB/s EVTX figure, and the CI wall-clock figures are estimates. | Medium | Reworded: budgets are *targets*; each becomes a measured baseline at M0/M1. |
| F8 | **Team-scale process for a solo developer.** CODEOWNERS, merge queue, a 3–5 analyst beta, Azure Trusted Signing, SBOM attestation, 24 h fuzz, 8 GB VM release gate. | Medium | Deferred (§4). Branch protection and required Windows check stay: they cost nothing and the brief asks for Windows CI from the start. |
| F9 | **Workspace is 8 crates; the brief says core + app.** `store`, `query`, `ingest`, `parser`, `cli`, `xtask` add wiring before there is a second consumer. | Medium | v0.1 uses `nenrin-core` (model, time, hashing, EVTX parsing, store, filters) and `nenrin-app`. Modules inside core mirror the future crates so extraction is mechanical. The GPUI-free rule for core is unchanged. ADR-025. |
| F10 | **Environment facts unverified.** Windows runner details (Server 2025 image, VS 2022 17.14, ReFS `D:`, VS 2026 deprecation, Inno Setup 6.7.1) were asserted by agents. | Low | Verified locally: Rust 1.100.1 stable (2026-11-25), `gpui-kit 0.12.0`, `gpui-pre 0.3.15`, `evtx 0.15.1`, `jiff 1.0.3`, `rusqlite 0.43.0`, `roaring 0.12.0`, `blake3 1.8.8`, `rfd 0.18.0`, `windows 0.101.0` exist on crates.io. Runner details are **unverified**; confirm when writing the workflows. |
| F11 | **Rust is not installed on the dev machine** (`rustc`, `cargo` absent). | Low | Setup section in `03-tech-stack.md` §7 now starts with `rustup`. |
| F12 | **Wayland feature coverage.** `gpui-kit`'s own feature list exposes only `x11`; Wayland comes via `gpui-pre-platform`, which enables `wayland` unconditionally. So native Wayland is on with the planned feature set, but nothing in the plan tests it. | Low | Added to M0 gate (§5). |

What was checked and found sound: i64-nanosecond time model and the 1601/1677
handling; struct-of-arrays store; sort permutation instead of physical reorder;
fixed row height; UI-agnostic core; `catch_unwind` over `abort`; CSV formula
guard; evidence never memory-mapped; no telemetry; Windows manifest duplicate
pitfall; ADR discipline.

---

## 3. v0.1 scope contract

**Goal:** open one or more `.evtx` files, normalise them, show them as a fast
virtualised timeline, and let the analyst filter. Nothing else.

### 3.1 In scope

| Area | v0.1 behaviour |
|------|----------------|
| Source | EVTX only (`evtx` crate, in a separate `nenrin-parser` worker process, ADR-009). |
| Evidence handling | Opened read-only; SHA-256 computed streaming before parse and re-checked after; size and mtime recorded and compared. Path, size, modified time and hash shown in the inspector's Provenance tab. |
| Model | One normalised event type with provenance (`source_id`, `chunk_index`, `event_record_id`, parser version, flags incl. `recovered`). |
| Time | `i64` ns UTC; raw FILETIME retained; EVTX source offset `0` recorded as stated by format; display UTC by default, Local as explicit toggle (ADR-023 otherwise unchanged). |
| Store | In-memory struct-of-arrays, interned categoricals, text arena, time-sort permutation. No on-disk case file. Re-ingest on open. |
| Timeline | `DataTable` virtualised, fixed row height, frozen time column, sort by time (asc/desc), selection, copy row. |
| Filtering | Time range; event ID; channel; provider; computer; user; level; free-text substring over message. AND across fields, OR within a field. Result count and filter latency in the status bar. |
| Histogram | Density strip over the rows the filter matches without its time range; brush sets the From and To fields; `Clear range` and Escape clear them. |
| Inspector | Fields, Provenance and Raw XML tabs (Raw XML on demand from the source chunk), four pivots, and a Groups tab with counts and click-to-filter. |
| Export | The rows shown, in the order shown, as CSV or JSONL, with a manifest beside the file (ADR-018, NEN-027 C1 and C2). |
| Partial success | Corrupt chunk or record becomes a counted issue, never a panic and never a dropped file. |
| Platforms | Omarchy (native Wayland, Hyprland) and Windows 10/11 x64. |
| CI | `ubuntu-latest` and `windows-latest`: fmt, clippy, `cargo-deny`, tests; the Windows test job builds and tests the whole workspace, app and worker included. |
| Tests | Unit and property tests for time conversion; golden NDJSON for EVTX fixtures; malformed-file tests; hash/read-only test; filter oracle test against a naive scan. |

### 3.2 Out of scope for v0.1 (not designed away, only deferred)

See §4. v0.1 is a **development build**, labelled "not for casework". It must
not be used on live evidence: the parser isolation of ADR-009 exists, the fuzz
gates of `04-testing.md` §7 do not.

### 3.3 Workspace

```
nenrin/
├── Cargo.toml                 # workspace
├── rust-toolchain.toml        # 1.100.1
├── crates/
│   ├── core/                  # nenrin-core: model, time, hash, evtx, store, filter  (no GPUI)
│   ├── parser/                # nenrin-parser: the worker process (no GPUI)
│   └── app/                   # nenrin-app: GPUI front end
├── tests/fixtures/            # small EVTX files + MANIFEST.toml (SHA-256, origin, licence)
└── .github/workflows/         # ci.yml, perf.yml, release.yml
```

Core module layout (each is a future crate boundary):
`model`, `time`, `hash`, `evtx_source`, `store`, `filter`, `histogram`, `group`,
`pivot`, `ipc`, `host`, `export`, `raw_xml`, `load`. Issues live in `model`.

### 3.4 Dependencies for v0.1

`gpui-kit` (pinned, §ADR-001), `evtx`, `sha2`, `serde`, `serde_json`,
`thiserror`, `rustc-hash`, `rayon`, `memchr`; `jiff` in the app only (display
zone); `rustix` on Linux and `windows-sys` on Windows for the worker's limits.
Dev: `proptest`, `insta`, `tempfile`.
Not used in v0.1, re-add on first real need: `blake3`, `xxhash-rust`, `roaring`,
`memmap2`, `bytemuck`, `crc32c`, `rusqlite`, `csv`, `encoding_rs`,
`crossbeam-channel`, `postcard`, `clap`, `walkdir`, `zip`, `libc`,
`parking_lot`, `regex`, `unicode-segmentation`, `smallvec`, `bitflags`,
`anyhow`, `tracing`, `rfd`, `criterion`.

---

## 4. Deferred, in recommended order

| Order | Item | Where it is already designed |
|-------|------|------------------------------|
| 1 | Query bar with the DSL; chips as views of the AST | 02 §5, ADR-010 |
| 2 | Roaring indexes and token index (only if scan filtering misses the budget at 5M) | 02 §4.4, ADR-006 |
| 3 | Density histogram and brush — **shipped in R1b** (histogram, brush, inspector pivots, one-column grouping) | 02 §7.6 |
| 4 | `.nrn` memory-mapped case file | 02 §4.5, ADR-007 |
| 5 | CLI (`ingest`, `query`, `export`) — **export with manifest shipped in R1**; the CLI stays deferred | 08 NEN-016, NEN-027 |
| 6 | Parser worker process — **shipped in R1** (`nenrin-parser`, ADR-009) | 02 §6.6, ADR-009 |
| 7 | Chromium history, then Plaso CSV, then Firefox | 02 §6.4–6.5, ADR-015 |
| 8 | Packaging: portable zip, installer, signing, SBOM, attestation | 05 §5, ADR-022 |
| 9 | Fuzzing at scale, beta programme, annotations, encrypted case files | 04 §7, 01 §2.2 |

Rule for promoting an item: a measured need (a budget missed) or a concrete
requirement, recorded as an ADR amendment. Not because it is already designed.

**Amendment (owner, 2026-12-05).** Item 5 is promoted in part: export of the current filtered set to CSV and JSONL with a manifest (NEN-027, first two stages) ships in the release round, after audit 7 F6 and before the light theme. The CLI and deep XML search stay deferred. The density histogram with brush, inspector pivots and one-column grouping (counts and click-to-filter) were promoted into the same round by the owner on 2026-12-05 (ADR-025 amendment); session and process keys and multi-row selection stay deferred.

**Status note (2026-12-06).** Item 6 shipped with the release round: the app loads and re-reads Raw XML through `nenrin-parser` and never parses in-process (ADR-025 amendment). The light theme shipped in the same round.

---

## 5. Status and milestones (updated 2026-12-06)

This table is the single place for the project's state. Each round has a brief in `docs/briefs/`, agent reports in `docs/reports/`, an audit in `docs/audits/` and its findings in `docs/findings.md`.

| Round | Outcome | State |
|-------|---------|-------|
| M0 | Workspace, CI on Linux and Windows, GPUI 5M-row spike on native Wayland, EVTX core (time, SHA-256, model, parser, hostile files) | done (`9893536`) |
| M1 | In-memory store, time order, scan filters with an oracle test; truncated-file fix; approved UI design plan | done (`8043655`) |
| M2a | Shell, themes, bundled fonts, polished table on synthetic rows; core loader | done (`94d8728`) |
| M2b | Real `.evtx` files in the window (slice U2), Message header fix, test conformance | done (`e12de1c`); measured on the owner's screen: 60 Hz with no dropped frames, first paint 0.35 s, 101 MiB for `security.evtx` |
| Lean pass and test audit | Dead code and duplication cut; 10 weak or trivial tests removed, 13 rewritten to spec values; release binary 238 MB to 45 MB (ADR-033) | done (`0d0cd73`) |
| P1 performance | Text search, EVTX parse speed, sort-flip selection, 5M memory, startup; measured before and after | done (audit 6, no blocker; text search 5M 1.1 s to 37 ms, flip in µs, 60 Hz at 1M (5M load-to-table unmeasured, P1-W1); `benchmarks/p1-*.md`) |
| **M2c** | Filter bar (U3), user attribution (ADR-032), inspector with Raw XML (U4, U5), non-EVTX file keeps the previous state, Local time zone | done (audit 7 no blocker; window runs in `benchmarks/m2c-window.md`) |
| **R1 (release)** | Parser worker (`nenrin-parser`, ADR-009), export C1+C2, audit 7 carry-over, light theme (U6), release workflow, tag. Brief `docs/briefs/r1-release-brief.md` | done except the owner's Windows run (U7): audits 8a and 8b found no blocker, the fix round is merged, tag `v0.1.0` is on `c500ef3`; `docs/windows-run-checklist.md` has not been run |
| **R1b** | Time histogram with brush, inspector pivots, Groups tab | done (audit 8a; merged into R1) |

Gates that stay in force: filter p50 under 50 ms at 5M; frame interval within 1.5x the refresh interval with no dropped frames; peak RSS under 1.5 GiB at 5M; no panic on hostile input; evidence unchanged after every load.

---

## 6. Owner decisions (2026-11-30)

| Question | Decision |
|----------|----------|
| GPUI source | `gpui-kit =0.12.0` first; Zed git-rev fallback only if the M0 gate fails (ADR-029). |
| Licence | Private, proprietary, all rights reserved (ADR-030). |
| MD5 | Not computed in v0.1. |
| Real EVTX corpus | None available. Public samples, §7 (ADR-031). |

---

## 7. Test data

No real case data exists, so the corpus is public samples plus synthetic scale
data. Candidates were checked against GitHub on 2026-11-30.

### 7.1 Sources

| Source | Licence (repo level) | Use | Handling |
|--------|----------------------|-----|----------|
| `omerbenamram/evtx` `samples/` @ `93fd7e0451` | MIT or Apache-2.0 | **Primary.** Parser's own regression files: `security.evtx` (2.1 MB), `sysmon.evtx`, `system.evtx`, `Application.evtx`, `new-user-security.evtx` (68 KB), `security_big_sample.evtx` (30 MB). Also hostile cases: `sample_with_a_bad_chunk_magic.evtx`, `2-system-Security-dirty.evtx`, `Application_no_crc32.evtx`, `security_bad_string_cache.evtx`, `sample-with-zero-data-size-event.evtx`, `sample-with-irregular-bool-values.evtx`. | Small files (< 100 KB) committed with attribution in `NOTICE`; larger files fetched. |
| `mdecrevoisier/EVTX-to-MITRE-Attack` @ `474856008f` | CC0-1.0 | **Realistic security content.** 293 EVTX files, 78 MB, largest 9.3 MB, grouped by ATT&CK tactic (logons, process creation, persistence, lateral movement). Feeds the analyst scenarios in 01 §7. | Fetched, not committed. |
| `sbousseaden/EVTX-ATTACK-SAMPLES` | GPL-3.0 | Optional extra attack variety. | **Never committed.** Fetched into the ignored directory for local testing only, so GPL terms never attach to the repository. |
| `Yamato-Security/hayabusa-sample-evtx` | none stated | Optional. | Do not use: no licence means no rights. |

Caveats: the per-file origin of the `omerbenamram/evtx` samples is not
documented, so the repo licence is assumed to cover them. This is acceptable for
a private project that does not redistribute them; record it in `NOTICE`.

### 7.2 Layout and fetching

```
tests/
├── fixtures/evtx/            # committed: small files only, + MANIFEST.toml
├── samples/                  # gitignored: fetched, big and third-party-licensed files
└── samples.lock              # file name, upstream repo, commit SHA, SHA-256, licence
scripts/fetch-samples.sh      # and .ps1 for Windows; verify SHA-256 against samples.lock
```

`fetch-samples` downloads at a **pinned commit SHA**, verifies SHA-256 against
`samples.lock`, and refuses on mismatch. The first run records the hashes
(trust on first use); review them once. CI fetches the same set with a cache keyed
on `samples.lock`. Tests that need an absent sample are skipped locally with a
visible message and fail in CI.

### 7.3 Scale data

No public EVTX has millions of events. Performance and memory tests use:

1. **Replicated ingest:** parse `security_big_sample.evtx` once, then append its
   normalised events N times with distinct `source_ix` and shifted timestamps to
   reach 1M and 5M rows. Exercises the store, filters and table with realistic
   field shapes and cardinality.
2. **Synthetic generator** (seeded `ChaCha8Rng`): controls cardinality
   (hosts, users, event IDs) for the filter-oracle tests and the M0 table spike.
3. EVTX parser throughput is measured on real files only and reported per MB.
   A multi-GB file is a post-v0.1 concern (generated on Windows with
   `wevtutil` if needed, ADR-024's method).

### 7.4 Which sample proves what

| Behaviour | Sample |
|-----------|--------|
| Normal Security fields (4624/4625/4688) | `security.evtx`, mdecrevoisier logon folders |
| Sysmon fields | `sysmon.evtx` |
| Golden file, tiny | `new-user-security.evtx`, `Security_short_selected.evtx` |
| Corrupt chunk magic: partial success | `sample_with_a_bad_chunk_magic.evtx` |
| Dirty log flag | `2-system-Security-dirty.evtx` |
| Checksum failure | `Application_no_crc32.evtx` |
| Parser edge cases | `security_bad_string_cache.evtx`, `sample-with-zero-data-size-event.evtx`, `sample-with-irregular-bool-values.evtx` |
| Throughput and RSS | `security_big_sample.evtx` |
| Timeline realism, multi-file merge | mdecrevoisier APT-steps folder |

---

## 8. Development order

Vertical slices, each ending in something runnable and checked. The riskiest
item (GPUI table) starts first and in parallel with the pure-Rust core, because a
failed gate changes the framework, not the core.

| Slice | Work | Done when |
|-------|------|-----------|
| S0 | Install `rustup`; workspace with `core` and `app`; `rust-toolchain.toml`; `ci.yml` (fmt, clippy, tests on Ubuntu and Windows, `cargo-deny`); `fetch-samples` and `samples.lock` | CI green on both OSes with an empty test |
| S1 (parallel A) | GPUI window with a `DataTable` of 5M synthetic rows (M0 spike); native Wayland on Hyprland, then Windows | Numbers recorded in `benchmarks/m0-table.md`; gate in §5 passes or the fallback is invoked |
| S2 (parallel B) | `core`: time conversion, SHA-256, model and flags. Tests first: FILETIME edges, 1601 sentinel, out-of-range, property round-trip | Unit and property tests green on both OSes |
| S3 | EVTX source: `tests/fixtures` small files to events; golden NDJSON with `insta`; locator `(chunk_index, event_record_id)` confirmed | Goldens reviewed and committed |
| S4 | Hostile samples: bad chunk, dirty, no CRC; issue reporting; `catch_unwind` per chunk; evidence hash and mtime unchanged | No panic; partial success counts asserted |
| S5 | Store: interning, arena, time permutation, sort; filters; oracle test against a naive scan; replicated 1M/5M generator | Filter 1M < 60 ms; oracle matches |
| S6 | Wire core into the table: open-file dialog, background ingest with progress, status bar | Open `security.evtx` and scroll |
| S7 | Filter UI: time range, event ID, channel, provider, computer, level, text; latency in status bar | 5M filter p50 < 50 ms |
| S8 | Inspector: Fields, Provenance, Raw XML; UTC/Local toggle | Raw XML matches `evtx` output for the same record |
| S9 | Wayland and Windows smoke checklists; README for setup, run, test; tag v0.1 | Both checklists pass (the Windows checklist is `docs/windows-run-checklist.md`; it has not been run yet) |

Rules while building: tests precede the code they cover; one slice per branch
(`type/short-description`); a slice does not start until the previous gate it
depends on is recorded; no item from §4 starts before S9.
