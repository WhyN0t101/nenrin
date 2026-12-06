# 03 — Tech Stack

Versions are the ones verified on crates.io / the Zed workspace on **2026-11-30**.
Caret requirements are allowed for stable crates; the **GPUI family is pinned
exactly** because its API moves with Zed's snapshots. `Cargo.lock` is committed
and CI uses `--locked` everywhere.

> **v0.1 as built (checked against `Cargo.toml`, `crates/*/Cargo.toml`,
> `rust-toolchain.toml`, `deny.toml` on 2026-12-06).** The tables in §2 and §3
> are the target set. What v0.1 actually depends on:
>
> | Crate | Where | Version and features |
> |---|---|---|
> | `gpui-kit` | app | `=0.12.0`, `default-features = false`, features `gpui-pre`, `component`, `assets`, `x11`; no dev-dependency and no `test-support` |
> | `jiff` | app | `0.2`, features `std`, `tz-system`, `tzdb-zoneinfo`, `tzdb-bundle-platform` (display zone only) |
> | `evtx` | core | `0.15.1`, `default-features = false`, feature `multithreading` |
> | `sha2` | core | `0.11` |
> | `serde` | core | `1`, feature `derive` |
> | `serde_json` | core | `1`, feature `preserve_order` |
> | `thiserror` | core | `2` |
> | `memchr` | core | `2` |
> | `rustc-hash` | core | `2` |
> | `rayon` | core | `1.12` |
> | `rustix` | core, Linux only | `1.1`, features `std`, `process`, `thread` (worker memory cap, `no_new_privs`) |
> | `windows-sys` | core, Windows only | `0.61`, features `Win32_Foundation`, `Win32_Security`, `Win32_System_JobObjects`, `Win32_System_Threading` (Job Object) |
> | dev | core | `insta 1`, `proptest 1`, `tempfile 3` |
>
> Not in v0.1, so every row below that names them is target design: `rfd`,
> `dunce`, `blake3`, `xxhash-rust`, `bitflags`, `smallvec`, `roaring`, `memmap2`,
> `bytemuck`, `crc32c`, `parking_lot`, `regex`, `unicode-segmentation`, `csv`,
> `rusqlite`, `encoding_rs`, `crossbeam-channel`, `postcard`, `clap`, `anyhow`,
> `tracing`, `tracing-subscriber`, `tracing-appender`, `walkdir`, `zip`,
> `windows`, `libc`, `criterion`, `iai-callgrind`, `dhat`. The file dialog is
> `gpui-kit`'s own path prompt, so `rfd` was never needed.

---

## 1. Toolchain

| Item | Choice | Notes |
|------|--------|-------|
| Rust | **1.100.1 stable** (2026-11-25) | Pinned in `rust-toolchain.toml`; edition 2024 |
| MSRV | **1.92** floor, verified at M0 | `rfd 0.18` declares 1.92; gpui-pre may raise it. Do not advertise a lower MSRV until a CI job proves it |
| Host dev | Linux x86_64 | X11 + Wayland; Vulkan/GL for GPUI |
| Product target | `x86_64-pc-windows-msvc` | MSVC only; no GNU, no 32-bit |
| CI | `ubuntu-latest`, `windows-latest` | Windows is a required gate, not a canary |
| Windows image | Server 2025, VS 2022 17.14, SDK 10.0.26100, Inno Setup 6.7.1 | `windows-latest` as of 2026-11-30; pin `windows-2025` for releases. **Unverified:** these runner details were asserted by agents and never checked (see `docs/findings.md`, standing items) |
| Linker | MSVC `link.exe` for release | `lld-link` is a dev-only speedup; do not ship a different linker than CI |
| CRT | `+crt-static` | Target. **Not set in v0.1:** there is no `.cargo/config.toml` and no `RUSTFLAGS` in the workflows, so the Windows binaries link the dynamic CRT |
| Debug info | `debug = 1` in release, PDB archived | Symbolised crash reports are mandatory for a forensic tool |

`rust-toolchain.toml` (as built):

```toml
[toolchain]
channel = "1.100.1"
profile = "minimal"
components = ["rustfmt", "clippy"]
```

The target list and `llvm-tools` of the sketch below are not in the file.

`rustup target add x86_64-pc-windows-msvc` on Linux enables
`cargo check --target x86_64-pc-windows-msvc`; use `cargo-xwin` for a fuller
local check (see `05-ci-windows.md`).

---

## 2. Runtime dependencies

### 2.1 UI

| Crate | Version | Features | Why |
|-------|---------|----------|-----|
| `gpui-kit` | `=0.12.0` | `gpui-pre`, `component`, `assets`, `x11` | Umbrella for GPUI + `gpui-base` + `gpui-component`; pins `gpui-pre = 0.3.15` exactly; ships `DataTable`, `TableDelegate`, AccessKit, headless UI tests |
| `rfd` | `0.18` | default (`xdg-portal`, `wayland`) | Native open/save dialogs; Windows COM, Linux portal. No GTK dependency |
| `dunce` | `1.0` | — | `canonicalize` without `\\?\` prefixes on Windows |

`gpui-kit` default features are `gpui-pre`, `component`, `assets`, `x11`,
`web-threads`. We disable defaults and select explicitly to avoid the wasm
worker feature and to make the feature set auditable:

```toml
gpui-kit = { version = "=0.12.0", default-features = false,
             features = ["gpui-pre", "component", "assets", "x11"] }
```

The `gpui-pre` family (`gpui-pre 0.3.15`, `gpui-pre-platform 0.3.15`,
`gpui-pre-macros 0.3.15`) is pinned by `gpui-kit` itself. Do **not** add `gpui`
0.2.2 alongside it: that is a different, year-stale snapshot and the types do not
unify.

`test-support` is a dev-only feature:

```toml
[dev-dependencies]
gpui-kit = { version = "=0.12.0", features = ["test-support"] }
```

### 2.2 Domain and storage

| Crate | Version | Features | Why |
|-------|---------|----------|-----|
| `jiff` | `1.0` | `tzdb-bundle-always` | Civil/zoned/timestamp split maps to forensic semantics; bundled tzdb avoids Windows registry drift |
| `sha2` | `0.11` | — | **v0.1:** evidence SHA-256, `source_id`, event UID (ADR-028). 0.11.3 verified on crates.io 2026-11-30 |
| `blake3` | `1.8` | — | Deferred (ADR-028); optional later for speed |
| `xxhash-rust` | `0.8` | `xxh3` | Deferred; cheap content keys for grouping |
| `bitflags` | `2.13` | — | Event flags, parser capabilities |
| `serde` | `1.0` | `derive` | Case manifest, IPC, fixtures |
| `serde_json` | `1.0` | — | Manifest, JSONL export, diagnostics |
| `thiserror` | `2.0` | — | Typed errors at crate boundaries |
| `smallvec` | `1.15` | — | Avoid heap in hot row/column paths |

### 2.3 Store and query

| Crate | Version | Features | Why |
|-------|---------|----------|-----|
| `roaring` | `0.12` | — | Categorical/time intersections; serialized into `.nrn` |
| `memmap2` | `0.9` | — | Read-only mapping of the **case file only**, never evidence |
| `bytemuck` | `1.25` | `derive` | Zero-copy casts of aligned column sections |
| `crc32c` | `0.6` | — | Section integrity in `.nrn` |
| `rustc-hash` | `2.1` | — | `FxHashMap` for interners/token maps |
| `parking_lot` | `0.13` | — | Small, fast locks around the interner/cache; no poisoning |
| `memchr` | `2.8` | — | Substring search, CSV scanning, tokenisation |
| `regex` | `1.13` | — | Candidate-only regex queries; bounded compile |
| `rayon` | `1.12` | — | EVTX chunk parsing, regex candidate scans, token index build |
| `unicode-segmentation` | `1.13` | — | Grapheme-safe truncation and display width |

### 2.4 Ingestion

| Crate | Version | Features | Why |
|-------|---------|----------|-----|
| `evtx` | `0.15.1` | `default-features=false`, `multithreading` | The only maintained EVTX parser; chunk API, no shell-out. `serde_json` is used with `preserve_order` for stable field order |
| `csv` | `1.4` | — | Plaso CSV, RFC 4180, `ByteRecord` |
| `rusqlite` | `0.43` | `bundled`, `limits` | Chromium/Firefox history; bundled SQLite pins the engine on both OSes |
| `encoding_rs` | `0.8` | — | BOM/UTF-16/cp1252 fallback for CSV and text fields |
| `crossbeam-channel` | `0.5` | — | Bounded producer/consumer between reader, parser, and sink |
| `postcard` | `1.2` | `use-std` | Compact framed IPC between the app and the parser worker |

No `tokio`. Cancellation is a tiny `CancelToken` (`Arc<AtomicBool>`) in
`nenrin-core`; the worker is a process, not a task. GPUI supplies its own async
executor.

### 2.5 App, CLI, observability

| Crate | Version | Features | Why |
|-------|---------|----------|-----|
| `clap` | `4.6` | `derive` | CLI: `ingest`, `query`, `export`, `inspect`, `diagnostics` |
| `anyhow` | `1.0` | — | Context at the app/CLI boundary only |
| `tracing` | `0.1` | — | Spans for ingest/query/render |
| `tracing-subscriber` | `0.3` | `env-filter`, `json` | Structured logs |
| `tracing-appender` | `0.2` | — | Rotating file logs |
| `tempfile` | `3.27` | — | Workspace copies of locked SQLite DBs |
| `walkdir` | `2.5` | — | Case folder scanning |
| `zip` | `9.9` | — | Diagnostics bundle only |
| `windows` | `0.101` | `Win32_System_JobObjects`, `Win32_System_Threading`, `Win32_Foundation`, `Win32_Security`, `Win32_System_LibraryLoader`, `Win32_UI_WindowsAndMessaging` | Job objects, process mitigation, high-contrast query |
| `libc` | `0.2` | — | `setrlimit` for the Linux parser worker |

`zip` is used **only** to write the diagnostics bundle, never to read untrusted
archives. If archive import is added later, it gets a separate hardened path.

---

## 3. Dev and test dependencies

| Crate/tool | Version | Purpose |
|------------|---------|---------|
| `proptest` | `1.12` | Parser/time/query invariants |
| `insta` | `1.49` | Golden NDJSON, error messages, plan dumps |
| `criterion` | `0.8` | Wall-clock benchmarks (trend only) |
| `iai-callgrind` | `0.16` | Deterministic instruction-count gate on Linux |
| `dhat` | `0.3` | Heap profiling for 5M-event runs |
| `tempfile` | `3.27` | Fixtures and temp workspaces |
| `cargo-nextest` | latest | Test runner, JUnit output, timeouts |
| `cargo-deny` | latest | Advisories, licenses, bans, sources |
| `cargo-llvm-cov` | latest | Coverage on Linux **and** Windows |
| `cargo-fuzz` | latest | Nightly fuzz targets (Linux) |
| `cargo-machete` | latest | Unused dependency check |
| `typos` | latest | Spell check in CI |

`tarpaulin` is rejected: Linux-only and slower than `llvm-cov`.

**v0.1 as built:** the dev dependencies are `insta`, `proptest` and `tempfile`
in `nenrin-core`. There is no `criterion`, `iai-callgrind` or `dhat` crate, no
`cargo-nextest` (CI runs `cargo test --workspace --locked`), no coverage job, no
fuzz target and no `typos` or `cargo-machete` job. Performance numbers come from
`#[ignore]`d tests and `benchmarks/`.

---

## 4. Build configuration

### 4.1 Workspace `Cargo.toml` (sketch)

**v0.1 as built:** three members (`crates/core`, `crates/parser`, `crates/app`),
no `[workspace.dependencies]` table (each crate names its own), no
`rust-version`, no `repository`, and the workspace clippy lints are only
`dbg_macro = "deny"` and `todo = "deny"`. `nenrin-core` tightens them per crate
with `deny(clippy::unwrap_used, expect_used, indexing_slicing, panic)` outside
tests. The release profile has no `incremental = false`; the dev profile has
`opt-level = 1` and `debug = "line-tables-only"`, and dependencies build at
`opt-level = 3`.

```toml
[workspace]
resolver = "3"
members = ["crates/*", "xtask"]

[workspace.package]
version = "0.1.0"
edition = "2024"
rust-version = "1.92"
license = "LicenseRef-Proprietary"
publish = false
repository = "https://github.com/<org>/nenrin"

[workspace.dependencies]
# UI
gpui-kit = { version = "=0.12.0", default-features = false,
             features = ["gpui-pre", "component", "assets", "x11"] }
rfd = "0.18"
dunce = "1.0"
# Domain
jiff = { version = "1.0", features = ["tzdb-bundle-always"] }
blake3 = "1.8"
xxhash-rust = { version = "0.8", features = ["xxh3"] }
bitflags = "2.13"
serde = { version = "1.0", features = ["derive"] }
serde_json = "1.0"
thiserror = "2.0"
smallvec = "1.15"
# Store/query
roaring = "0.12"
memmap2 = "0.9"
bytemuck = { version = "1.25", features = ["derive"] }
crc32c = "0.6"
rustc-hash = "2.1"
parking_lot = "0.13"
memchr = "2.8"
regex = "1.13"
rayon = "1.12"
unicode-segmentation = "1.13"
# Ingest
evtx = "0.15.1"
csv = "1.4"
rusqlite = { version = "0.43", features = ["bundled", "limits"] }
encoding_rs = "0.8"
crossbeam-channel = "0.5"
postcard = { version = "1.2", features = ["use-std"] }
# App/CLI
clap = { version = "4.6", features = ["derive"] }
anyhow = "1.0"
tracing = "0.1"
tracing-subscriber = { version = "0.3", features = ["env-filter", "json"] }
tracing-appender = "0.2"
tempfile = "3.27"
walkdir = "2.5"
zip = "9.9"

[profile.release]
opt-level = 3
lto = "thin"
codegen-units = 1
panic = "unwind"      # required: parser catch_unwind (ADR-016)
debug = 1             # line tables, kept in a separate file (ADR-033)
split-debuginfo = "packed"
strip = "debuginfo"
incremental = false

[profile.dev]
opt-level = 1
debug = "line-tables-only"   # keeps backtraces, shrinks target/ sharply

[profile.dev.package."*"]
opt-level = 3         # GPUI is unusable unoptimised

[profile.test]
opt-level = 1

[workspace.lints.rust]
unsafe_code = "deny"
unused_must_use = "deny"

[workspace.lints.clippy]
unwrap_used = "warn"
expect_used = "warn"
panic = "warn"
todo = "deny"
dbg_macro = "deny"
```

Parser/store crates tighten the workspace lints locally:

```rust
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic,
        clippy::indexing_slicing)]
```

### 4.2 `.cargo/config.toml`

```toml
[target.x86_64-pc-windows-msvc]
rustflags = ["-C", "target-feature=+crt-static"]

[alias]
xtask = "run --package xtask --"
```

**v0.1 as built:** the repository has no `.cargo/config.toml` and no `xtask`
crate, so neither the static CRT nor the alias exists.

Do **not** set `linker = "lld-link"` globally. If a developer wants it:

```
RUSTFLAGS="-C linker=lld-link" cargo build
```

and never in the release job.

### 4.3 Windows resources

GPUI's `windows-manifest` feature (enabled by default in `gpui-pre`) embeds the
DPI-aware, `asInvoker`, Common-Controls-v6 manifest. **Do not embed a second
manifest.** Add only icon and VERSIONINFO in `build.rs` via `embed-resource 3.0`
with a `.rc` that contains no `MANIFEST` line. The classic
`CVT1100: duplicate resource type:MANIFEST` failure comes from ignoring this.

`#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]` in
`nenrin-app/src/main.rs`; keep the console in debug builds.

---

## 5. Rejected alternatives

| Option | Why rejected | Revisit if |
|--------|--------------|------------|
| `gpui 0.2.2` (crates.io) | A year stale; different API from Zed main; no table; Windows backend older | Never; use the `gpui-pre` family via `gpui-kit` |
| Zed's internal `data_table.rs` | Unpublished, no semver, copied code rots | Only if `gpui-kit` disappears; fork the file with a pinned rev |
| egui/eframe | Immediate mode; weaker text shaping/IME; table exists but less control over 5M-row filtering | GPUI misses the M0 gate by > 2×; then build the UI shell in egui over the same core |
| iced | Mature but you build the table; less dense-text tooling | Same as above |
| Tauri + web grid | WebView2, JS per-row memory, 100 MB+ runtime; accessibility solved but local-first native perf lost | A web deliverable becomes a requirement |
| Qt/QML | Mature tables and accessibility, but LGPL/relink obligations, C++/QML build, heavier deployment | Enterprise procurement demands Qt |
| Win32 `LVS_REPORT` | Excellent Windows virtual list, but Windows-only; kills Linux dev/CI | Product becomes Windows-only forever |
| DataFusion | 40+ crates, planning overhead, owns its memory/row batches; row-id control lost | Query language grows to joins/aggregations over multiple tables |
| DuckDB | C++ amalgamation, long MSVC build, +40 MB, owns the data | Same as DataFusion; also if SQL becomes the user-facing language |
| Polars | +50 MB, heavy compile, lazy-plan machinery not needed | Same |
| SQLite as the event store | Row-store, slow bulk ingest, WAL locking on Windows, no columnar scans | Only for case metadata or annotations |
| sled / redb / LMDB | B-tree/page overhead on 1 GB columnar scans; Windows locking quirks | If write-heavy annotations outgrow a sidecar |
| `chrono` for new code | Civil/zoned conflation invites timezone bugs; `NaiveDateTime` is a trap | Transitive only; do not expose in our APIs |
| `tokio` | No server, no async I/O; GPUI has an executor; worker is a process | A network/team feature is added |
| `anyhow` in libraries | Erases typed parser errors the UI needs | Never; app/CLI only |
| `tarpaulin` | Linux-only | Never; use `llvm-cov` |

---

## 6. Dependency policy

1. **Baseline, then budget.** Record the normal dependency count at M0
   (`cargo tree --edges normal | wc -l`). Fail CI if it grows by more than 10%
   without an ADR. GPUI's graph is already large; a fixed "≤120" would be
   dishonest.
2. **Every direct dependency gets a line in `DEPENDENCIES.md`**: purpose,
   license, why the standard library or an existing crate is insufficient.
3. **No new network crate.** GPUI may pull an HTTP client transitively; we do
   not enable or initialise it. The E2E firewall test proves no outbound
   connection. `cargo-deny` bans direct additions of `reqwest`, `hyper`,
   `curl`, `openssl`, `native-tls`. **v0.1 as built:** `deny.toml` has no such
   ban list (it checks advisories, licences, duplicate versions and sources),
   and the firewall test does not exist; the app makes no network call, which
   was checked by reading the code, not by a test.
4. **Exact pins for the GPUI family.** `gpui-kit` and its `gpui-pre-*` snapshots
   move together. Upgrade only at a milestone boundary, in a dedicated PR, with
   the full Windows + Linux matrix and a 2-day budget.
5. **Caret for stable crates**, `Cargo.lock` committed, `--locked` in CI.
   Renovate/Dependabot groups updates weekly; majors are manual.
6. **License allowlist:** MIT, Apache-2.0, BSD-2/3-Clause, ISC, Unicode-3.0,
   Zlib, OFL-1.1 (fonts). `cargo-deny` enforces it. Project licence is
   proprietary, all rights reserved (ADR-030). **v0.1 as built:** the allowlist
   also carries `0BSD`, `MPL-2.0`, `CC0-1.0` and `BSL-1.0`.
7. **No RC/pre-release dependencies** in the release graph. `postcard 2.0` and
   `smallvec 2.0` are RC at the time of writing; use `1.2` and `1.15`.
8. **Unsafe:** denied in first-party crates. The single exception is
   `nenrin-app::platform_win` (job objects, high contrast), which carries
   `#[allow(unsafe_code)]` at module level and a `// SAFETY:` comment on every
   block. `clippy::undocumented_unsafe_blocks` is denied there. **v0.1 as
   built:** the exception is `crates/core/src/host/limits.rs`, module `job`,
   `#[cfg(windows)]`, with one `// SAFETY:` comment per `unsafe` block.

---

## 7. Platform prerequisites

### Omarchy / Arch (development machine)

Principle: keep the host clean; install only what a failing build demands.

Checked 2026-11-30 on the dev machine (Intel Iris Xe): `base-devel`, `pkgconf`,
`wayland`, `libxkbcommon(-x11)`, `libx11`, `libxcb`, `fontconfig`, `freetype2`,
`vulkan-icd-loader`, `mesa` and `vulkan-intel` are already installed. `rustc` and
`cargo` are not.

```
sudo pacman -S --needed rustup
rustup default stable        # rust-toolchain.toml then selects 1.100.1
```

Everything lives in `~/.rustup` and `~/.cargo`; `rustup self uninstall` removes it.
Note: on 2026-11-30 the owner also installed `cmake`, `clang`, `mold` and `vulkan-headers` before the first GPUI build, so M0 did not establish whether GPUI strictly needs them (to test later by removing them). Add such packages **only** if the first GPUI build reports
that it needs them, and record which one in this section. `mold` and `just` are not
used. Run the app natively under Hyprland and confirm it is not using XWayland
(ADR-026).

### Disk footprint

`target/` is what grows: a debug plus release build of the workspace with GPUI takes about 8 to 11 GB (measured 2026-12-01 to 12-03). Use one shared folder only. Keep it out of the project folder:

```
echo 'export CARGO_TARGET_DIR="$HOME/.cache/nenrin-target"' >> ~/.bashrc
```

The project folder then holds only source, docs and `tests/samples/` (gitignored,
under 100 MB). `cargo clean` or deleting `~/.cache/nenrin-target` reclaims the space;
`rustup self uninstall` removes the toolchain. Dev profile uses
`debug = "line-tables-only"`; the toolchain profile is `minimal`. CI is unaffected
(it uses its own runner disk and cache).

### Linux CI (Ubuntu runner)

```
build-essential pkg-config cmake clang mold
libx11-dev libx11-xcb-dev libxcb1-dev libxcb-randr0-dev libxcb-shape0-dev
libxcb-xfixes0-dev libxcb-composite0-dev libxcb-damage0-dev libxcb-res0-dev
libxcb-shm0-dev libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev
libfontconfig1-dev libfreetype-dev libegl1-mesa-dev libgles2-mesa-dev
libvulkan-dev libvulkan1 mesa-vulkan-drivers libgbm-dev libdrm-dev
libssl-dev libzstd-dev libasound2-dev libpulse-dev libsecret-1-dev
```

`libgtk-3-dev` is **not** needed: `rfd` uses the XDG portal by default.

**v0.1 as built:** the workflows install a shorter list, in the `lint` and
`test` jobs of `ci.yml` and in the Linux `build` job of `release.yml`:
`pkg-config libfontconfig1-dev libfreetype-dev libx11-dev libx11-xcb-dev
libxcb1-dev libxcb-randr0-dev libxcb-shape0-dev libxcb-xfixes0-dev
libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev libvulkan-dev
libegl1-mesa-dev`.

### Windows

Nothing to install beyond Rust + MSVC build tools + Windows SDK; `windows-latest`
has them. For a self-hosted machine: VS 2022 Build Tools with
`Microsoft.VisualStudio.Component.VC.Tools.x86.x64` and the Windows 11 SDK.

### Runtime

- Windows 10 1809+ / Windows 11; D3D feature level 10_1 (WARP works in VMs/RDP).
- Linux: X11 or Wayland, Vulkan or GL; `mesa-vulkan-drivers` for headless tests.
- `GPUI_DISABLE_DIRECT_COMPOSITION=1` is wired to `--safe-mode` for Citrix/RDP
  fallback.

---

## 8. Upgrade cadence

| Dependency | Cadence | Gate |
|------------|---------|------|
| `gpui-kit` / `gpui-pre` | Milestone boundaries only | Full matrix + 5M-row spike + manual Windows smoke |
| `evtx`, `rusqlite`, `jiff` | Monthly | Golden fixtures + fuzz corpus |
| Other stable crates | Weekly grouped PR | Normal CI |
| Rust toolchain | Monthly, after a green nightly | `cargo check` both OSes, clippy, full tests |
| Windows runner image | Nightly canary on `windows-2025`; release pinned | Installer + smoke on a clean VM |

A dependency upgrade that changes a golden file is a **review event**, not an
automatic merge: the diff must be explained in the PR.
