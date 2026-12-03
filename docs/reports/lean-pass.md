# Lean pass (pre-M2c)

Goal: less code and fewer dependencies with identical behaviour. Base: `44f7f1f`.
Target dir: `~/.cache/nenrin-target-lean`.

## 1. Candidates

| # | Where | Category | Evidence | Saves | Risk | Verdict |
|---|-------|----------|----------|-------|------|---------|
| C1 | `crates/core/src/time.rs:13`, `:96-106`, tests `:167-184`, `:195-198` | dead code | `grep -rnw windows_micros_to_instant crates` hits only `time.rs` (definition and its own tests); `WINDOWS_EPOCH_OFFSET_MICROS` only feeds it. Chromium input is out of v0.1 scope (docs/09). | ~35 lines | none: no caller | cut |
| C2 | `crates/core/src/model.rs:20-23` | dead code | `TZ_ASSUMED`, `DUPLICATE`, `LOW_CONFIDENCE`, `LOSSY_ENCODING`: one hit each (the definition). No ADR pins the bit layout; docs/09 says "re-add on first real need". `RECOVERED` (bit 0) and `PARTIAL_PARSE` (bit 1) keep their values. | 4 lines | none | cut |
| C3 | `crates/app/src/data.rs:18-19` | duplication | `NANOS_PER_TICK = 100` repeats `nenrin_core::time::NS_PER_TICK` (same type `i64`, same value). | 2 lines | none | cut |
| C4 | `crates/app/src/table.rs:115-127` vs `:304-314` | duplication | `row_tsv` and `TimelineDelegate::cell` map the same eight columns to the same text (label, id, `single_line` on the message). One `cell_text(row, col_ix)` serves both. | ~8 lines | low: covered by `row_tsv` tests | cut |
| C5 | `crates/app/Cargo.toml` `gpui-kit` feature `assets` | dependency or feature | `cargo tree -p nenrin-app -e normal --target all -i tokio` (also `hyper`, `rustls`, `ring`): all via `gpui-pre-reqwest` <- `gpui-kit-assets`. Without `--target all` the tree prints nothing, so the lead is real but target-gated. The app does use it: `assets.rs:62,66` falls back to `gpui_kit::assets::Assets` for toolkit icons (table sort arrows, scrollbars inside gpui-component). | 1 tree line (measured) | high: missing icons render blank | keep: `gpui-component` itself depends on `gpui-kit-assets`, so the feature flag removes nothing (`--target all` tree 2167 to 2166 lines; `tokio` stays) |
| C6 | root `Cargo.toml` `[profile.release]` | build profile | `debug = 1` is required (crash symbolisation). Measured sizes in section 3 for `strip`/`split-debuginfo` equivalents. | see 3 | medium | proposal only |
| K1 | `time.rs:18-37` `TsPrecision`, `TsStatus` unused variants | dead code? | `Millis`..`Days` have no hits, but discriminants are the stored `u8` values of the column schema (docs/02, ADR-027) and future sources need them. | 6 lines | schema drift | keep |
| K2 | `time.rs:109` `instant_to_filetime` | dead code? | only caller is the `filetime_round_trips` proptest; it is the oracle that proves `filetime_to_instant` exact. | 9 lines | weakens a time test | keep |
| K3 | core test event builders | duplication | `store.rs:372` (unit) and `tests/common/mod.rs:88` (integration) cannot share code across the unit/integration boundary without a new pub test helper in the library. No third copy exists. | 0 | adds API | keep |
| K4 | `rows::row` per cell | perf lead | already cached: `table.rs:255-283` keeps one `Rc<Row>` per row key. Lead is stale. | 0 | none | keep |
| K5 | `table.rs:309-312` literal columns 3-6 | magic numbers | naming them adds four constants; does not reduce code. | 0 | none | keep |
| K6 | `table.rs` ~660 lines | size | no dead code found beyond C4; the rest is one delegate plus its view and tests. | 0 | none | keep |
| K7 | `SourceStatus` variants | dead code? | all three used (`evtx_source.rs:453-457`). Lead is stale. | 0 | none | keep |
| K8 | `StoreBuilder::with_limits` | dead code? | only tests call it, but it is the only way to exercise `StoreLimits` overflow paths (hostile input). | 0 | none | keep |
| K9 | core deps `memchr`, `rustc-hash`, `serde`, `serde_json`, `sha2`, `thiserror` | dependency | each has a `use` in `crates/core/src` (manual machete check). | 0 | none | keep |

## 2. Applied cuts

| Commit | Change | Lines (+/-) | Tests |
|--------|--------|-------------|-------|
| `REMOVE: drop unused EventFlags bits` | C2 | 0/4 | none changed |
| `REFACTOR: reuse core NS_PER_TICK in the app time format` | C3 | 1/3 | none changed; `data.rs` time tests still pass |
| `REFACTOR: share cell text between table cells and row copy` | C4 | 18/21 | none changed. Break proof: `row_tsv` over `0..SPECS.len() - 1` makes `copied_row_has_one_tab_separated_field_per_column` fail; reverted |
| `REMOVE: drop unused Chromium microsecond time conversion` | C1 | 0/38 | deleted `chromium_1_34e16_micros_is_exact`, `micros_and_ticks_agree`, `micros_never_panics`: they cover only the deleted function. FILETIME exactness stays covered by the `filetime_*` tests |

Net on `crates/`: 20 insertions, 66 deletions.

## 3. Measurements (one reading each)

| Metric | Before (`44f7f1f`) | After |
|--------|--------------------|-------|
| `cargo tree -p nenrin-core -e normal \| wc -l` | 124 | 124 |
| `cargo tree -p nenrin-app -e normal \| wc -l` | 1453 | 1453 |
| release `nenrin` bytes | 238,451,304 | 238,464,448 (+13 KB, debug-info noise) |
| release build time | 262 s, clean target dir | 82 s, only workspace crates rebuilt (`cargo clean --release -p nenrin-app -p nenrin-core`); not comparable |
| tests passed | 136 | 133 (3 deleted with C1) |

Binary size is dominated by debug info. Measured with `objcopy` on the before binary:
debug sections alone 191.9 MB; `--strip-debug` 43.0 MB; `--strip-all` 35.2 MB.

## 4. Proposals needing approval

- P1 (profile): `split-debuginfo = "packed"` plus `strip = "debuginfo"` on the shipped binary,
  keeping the separate debug file for symbolisation. Expected shipped size about 43 MB
  (measured equivalent: `objcopy --strip-debug`), with 192 MB of debug data archived per
  release. Crash reports stay symbolisable from the archived file (docs/03 requirement).
  Not applied: root `Cargo.toml` change.

## 5. Could not verify

- No window run: C4 changes how the table builds cell text. Pending window run: open a
  dataset, check the eight columns and Ctrl+C row copy match before/after.
- Build time comparison is not like for like (see section 3).
- C5 checked by `cargo tree` only; no build without the feature.
