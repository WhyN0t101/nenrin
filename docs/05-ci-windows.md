# 05 — CI and Windows

Windows and Omarchy are both first-class targets (ADR-026), and Windows is the platform
the developer does not run daily, so Windows is the gate. But the PR gate must stay cheap:
lint once, test everywhere, package only after merge. Pixels are not gated on a
GPU-less runner; compile, parse, query, and headless UI behaviour are.

**Budgets:** warm PR ≤ 15 min, hard fail 25 min; nightly 30–45 min; release
25–35 min.

> **v0.1 as built (2026-12-06, read from `.github/workflows/`).** Three workflows
> exist, all with actions pinned by SHA and the tag in a comment, all with
> `permissions: contents: read` at workflow level:
>
> | Workflow | Trigger | Jobs |
> |---|---|---|
> | `ci.yml` | `push` on `main` and `integrate/**`, `pull_request`, `workflow_dispatch` | `lint` (Ubuntu: `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`), `test` (Ubuntu and Windows: fetch samples with `--strict`, `cargo test --workspace --locked`), `deny` (Ubuntu, `cargo-deny`) |
> | `perf.yml` | `workflow_dispatch` only | `store-scale` on Ubuntu and Windows: the 5M `store_scale` test with the peak RSS printed |
> | `release.yml` | `push` on tags `v*`, `workflow_dispatch` (dry run) | `build` (Ubuntu and Windows release builds of `nenrin-app` and `nenrin-parser`, packaged by `scripts/release-package.sh`), `sums` (`scripts/release-sums.sh`), `draft` (tags only: creates a **draft** GitHub release) |
>
> Not built: `nightly.yml`, an `msrv` job, a `package` job on `main`, `merge_group`,
> `cargo nextest`, `--selftest`, `--smoke-window`, `--safe-mode`, `.cargo/config.toml`
> with `+crt-static`, signing, an installer, an SBOM, attestation, `CODEOWNERS`,
> Dependabot. The app's only flags are `--bench`, `--synthetic` and `--out`
> (`crates/app/src/main.rs`). The Windows runner details in §3.1 are unverified.

---

## 1. Workflow topology

Three workflows, separate permissions and concurrency. **This is the target
topology; what exists in v0.1 is the table in the note at the top.**

| Workflow | Trigger | Purpose |
|----------|---------|---------|
| `ci.yml` | `pull_request`, `push: main`, `merge_group`, `workflow_dispatch` | fmt → clippy → test matrix → build → package (main only) |
| `nightly.yml` | `schedule: 0 3 * * *`, `workflow_dispatch` | fuzz, benches, coverage, canary images, dependency audit, 5M memory |
| `release.yml` | `push: tags: v*` | version check → release build → sign → installer → SBOM → attest → GitHub Release |

```
ci.yml
fmt (ubuntu, 1 min)
 ├─> clippy (ubuntu)
 ├─> test (ubuntu)
 ├─> test (windows)
 ├─> deny (ubuntu)
 └─> msrv (ubuntu)
        └─> package (windows, main only, needs test+clippy)

nightly.yml: fuzz · bench · coverage · windows-2022/2025 canary · 5M memory · evtx fixtures
release.yml: tag → verify version → build → sign → installer → sbom → attest → release
```

`fail-fast: false` everywhere: a Windows failure must not hide a Linux failure.
Never cancel `main` or tag runs; a cancelled main run leaves the commit's status
ambiguous.

---

## 2. `ci.yml` (sketch)

Action versions are pinned to full commit SHAs in the real file; the tags below
are for readability. `permissions: contents: read` at workflow level.

```yaml
name: ci
on:
  push: { branches: [main] }
  pull_request:
  merge_group:
  workflow_dispatch:

permissions:
  contents: read

concurrency:
  group: ci-${{ github.ref }}
  cancel-in-progress: ${{ github.event_name == 'pull_request' }}

env:
  CARGO_TERM_COLOR: always
  CARGO_INCREMENTAL: "0"
  CARGO_PROFILE_DEV_DEBUG: "0"
  CARGO_PROFILE_TEST_DEBUG: "0"
  RUST_BACKTRACE: "1"

jobs:
  fmt:
    runs-on: ubuntu-latest
    timeout-minutes: 5
    steps:
      - uses: actions/checkout@<sha>          # v5
        with: { persist-credentials: false }
      - uses: dtolnay/rust-toolchain@<sha>    # 1.100.1
        with: { toolchain: "1.100.1", components: rustfmt }
      - run: cargo fmt --all -- --check

  clippy:
    needs: fmt
    runs-on: ubuntu-latest
    timeout-minutes: 20
    steps:
      - uses: actions/checkout@<sha>
        with: { persist-credentials: false }
      - uses: dtolnay/rust-toolchain@<sha>
        with: { toolchain: "1.100.1", components: clippy }
      - uses: Swatinem/rust-cache@<sha>       # v2
        with:
          key: clippy-linux
          save-if: ${{ github.ref == 'refs/heads/main' }}
      - run: cargo clippy --workspace --all-targets --locked -- -D warnings

  test:
    needs: fmt
    strategy:
      fail-fast: false
      matrix:
        os: [ubuntu-latest, windows-latest]
    runs-on: ${{ matrix.os }}
    timeout-minutes: 30
    steps:
      - uses: actions/checkout@<sha>
        with: { persist-credentials: false }
      - uses: dtolnay/rust-toolchain@<sha>
        with: { toolchain: "1.100.1", components: "clippy,rustfmt" }
      - uses: taiki-e/install-action@<sha>    # v2
        with: { tool: cargo-nextest }
      - uses: Swatinem/rust-cache@<sha>
        with:
          key: test-${{ matrix.os }}
          save-if: ${{ github.ref == 'refs/heads/main' }}
      - if: runner.os == 'Linux'
        run: |
          sudo apt-get update
          sudo apt-get install -y --no-install-recommends \
            pkg-config cmake clang mold \
            libx11-dev libx11-xcb-dev libxcb1-dev libxcb-randr0-dev \
            libxcb-shape0-dev libxcb-xfixes0-dev libxcb-composite0-dev \
            libxcb-damage0-dev libxcb-res0-dev libxcb-shm0-dev \
            libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev \
            libfontconfig1-dev libfreetype-dev libegl1-mesa-dev \
            libgles2-mesa-dev libvulkan-dev libvulkan1 mesa-vulkan-drivers \
            libgbm-dev libdrm-dev libzstd-dev
      - if: runner.os == 'Windows'
        run: git config --global core.longpaths true
      - name: Test
        run: cargo nextest run --workspace --all-targets --locked --profile ci
      - name: Doc tests (Linux)
        if: runner.os == 'Linux'
        run: cargo test --workspace --locked --doc

  deny:
    needs: fmt
    runs-on: ubuntu-latest
    timeout-minutes: 10
    steps:
      - uses: actions/checkout@<sha>
        with: { persist-credentials: false }
      - uses: EmbarkStudios/cargo-deny-action@<sha>   # v2
        with: { command: check }

  msrv:
    needs: fmt
    runs-on: ubuntu-latest
    timeout-minutes: 15
    steps:
      - uses: actions/checkout@<sha>
        with: { persist-credentials: false }
      - uses: dtolnay/rust-toolchain@<sha>
        with: { toolchain: "1.92.0" }   # floor, verified at M0; raise when deps require
      - uses: Swatinem/rust-cache@<sha>
        with: { key: msrv-linux }
      - run: cargo check --workspace --locked

  package:
    if: github.ref == 'refs/heads/main' && github.event_name == 'push'
    needs: [test, clippy]
    runs-on: windows-latest
    timeout-minutes: 35
    steps:
      - uses: actions/checkout@<sha>
        with: { persist-credentials: false }
      - uses: dtolnay/rust-toolchain@<sha>
        with: { toolchain: "1.100.1" }
      - uses: Swatinem/rust-cache@<sha>
        with: { key: package-windows, save-if: false }
      - run: cargo build --release --locked
      - name: Smoke (headless)
        run: .\target\release\nenrin.exe --selftest
      - name: Package zip
        shell: pwsh
        run: ./xtask.ps1 dist-zip
      - uses: actions/upload-artifact@<sha>   # v5
        with:
          name: nenrin-windows-main
          path: dist/**
          if-no-files-found: error
          retention-days: 14
```

Notes:

- Clippy is Linux-only on PRs; the Windows **test** job compiles every crate, so
  `#[cfg(windows)]` type errors still fail the PR. Windows-only clippy lints run
  nightly. **v0.1 as built:** the Windows job runs `cargo test`, which compiles
  and links the app and the worker, but no clippy runs on Windows at all.
- `--all-targets` catches benches/examples rot.
- `RUSTFLAGS` is not set in CI: `.cargo/config.toml` owns `+crt-static` for the
  Windows target. Setting `RUSTFLAGS` would override it. **v0.1 as built:** there
  is no `.cargo/config.toml`, so the static CRT is not set anywhere.
- `cargo nextest` gives JUnit output, per-test timeouts, and no test-order
  surprises. **v0.1 as built:** CI uses `cargo test`.

---

## 3. Windows job specifics

### 3.1 Image

As of **2026-11-30**, `windows-latest` is Windows Server 2025
(`win25/20261124.341`): VS 2022 17.14, MSVC 14.44/14.52, Windows SDK
10.0.26100, Rust 1.100.0, LLVM 20.1.8, Inno Setup 6.7.1, WiX 3.14.1, CMake
3.31. **Visual Studio 2027 is available; VS 2026 labels begin deprecation in
December 2026.** Treat image drift as a real dependency:

- PR: `windows-latest` (as requested; catches drift early).
- Release: pin `windows-2025` so a release never rides an image change.
- Nightly: canary on `windows-2025` + `windows-2022`; report, don't block.
- The `D:` drive moves to **ReFS** from 2026-11-30. ReFS has no 8.3 short names;
  any script assuming `PROGRA~1` breaks. Use full paths.

### 3.2 Toolchain and linker

- MSVC target only: `x86_64-pc-windows-msvc`. No GNU, no 32-bit, no ARM64 in v1.
- `link.exe` for release (PDB fidelity). `lld-link` is a dev-only speedup; do not
  put a different linker in CI than in the shipped binary.
- `+crt-static`: no VC++ redistributable, no DLL boundary allocation. No plugin
  DLLs, no `cdylib`.
- `debug = 1` in release; upload the `.pdb` as a separate `-symbols` artifact.
- `CARGO_INCREMENTAL=0`; `CARGO_PROFILE_DEV_DEBUG=0` / `TEST_DEBUG=0` cuts link
  time and PDB size dramatically.

### 3.3 GPUI manifest and resources

GPUI's `windows-manifest` feature embeds the DPI-aware, `asInvoker`,
Common-Controls-v6 manifest via `embed-resource`. **Do not embed a second
manifest** in your own `build.rs`; that produces
`CVT1100: duplicate resource. type:MANIFEST`.

Embed only `ICON` and `VERSIONINFO` in a separate `.rc`:

```
1 ICON "assets/icons/nenrin.ico"
1 VERSIONINFO
FILEVERSION 0,1,0,0
PRODUCTVERSION 0,1,0,0
...
```

Assert the result in CI:

```powershell
ilammy/msvc-dev-cmd@v1      # puts dumpbin/mt on PATH
dumpbin /headers .\target\release\nenrin.exe | findstr /C:"subsystem"
mt.exe -inputresource:.\target\release\nenrin.exe`;#1 -out:man.txt
findstr /C:"PerMonitorV2" man.txt
findstr /C:"asInvoker" man.txt
```

`#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]` keeps the
release binary GUI-only; debug builds keep the console for logs.

### 3.4 Launch smoke

`--selftest` is headless and required on every PR: it parses a fixture, builds a
store, runs a query, exports, and exits non-zero on failure. It does **not** open
a window.

`--smoke-window` is a separate job:

- PR: non-blocking (a GUI session on a hosted runner can be flaky).
- `main`: required.
- Release: run on a clean Windows 11 VM manually.

```powershell
$env:GPUI_DISABLE_DIRECT_COMPOSITION = "1"   # WARP / RDP-safe path
.\target\release\nenrin.exe --smoke-window --timeout 5
```

If the renderer cannot initialise, `--smoke-window` exits with a typed error and
writes the adapter name to the log. This is the canary for D3D/DComp breakage.

### 3.5 Long paths, CRLF, Defender

- `git config --global core.longpaths true`; manifest is long-path aware; test a
  300-character fixture path.
- `core.autocrlf=false`; `.gitattributes` enforces LF; snapshots normalize CRLF.
- You cannot exclude `target/` from Defender on hosted runners (tamper
  protection). Accept the 20–40% I/O penalty; don't fight it.
- Job timeouts and `nextest` `slow-timeout` prevent a hung GUI test from burning
  six hours.

---

## 4. Nightly

```yaml
name: nightly
on:
  schedule: [{ cron: "0 3 * * *" }]
  workflow_dispatch:

permissions: { contents: read }

jobs:
  fuzz:
    runs-on: ubuntu-latest
    timeout-minutes: 45
    strategy:
      fail-fast: false
      matrix:
        target: [evtx_chunk, evtx_record, csv_record, sqlite_header, query_parse, path_sanitize]
    steps:
      - uses: actions/checkout@<sha>
      - uses: dtolnay/rust-toolchain@<sha>
        with: { toolchain: nightly, components: llvm-tools }
      - uses: taiki-e/install-action@<sha>
        with: { tool: cargo-fuzz }
      - run: cargo fuzz run ${{ matrix.target }} -- -max_total_time=300 -rss_limit_mb=2048
      - uses: actions/upload-artifact@<sha>
        if: failure()
        with: { name: fuzz-${{ matrix.target }}, path: fuzz/artifacts/** }

  bench:
    runs-on: ubuntu-latest
    timeout-minutes: 40
    steps:
      - uses: actions/checkout@<sha>
      - uses: dtolnay/rust-toolchain@<sha>
        with: { toolchain: "1.100.1" }
      - uses: taiki-e/install-action@<sha>
        with: { tool: cargo-criterion }
      - run: cargo bench --workspace --locked -- --save-baseline main
      # trend comparison, alert at >2x; never fail the build

  coverage:
    strategy:
      matrix: { os: [ubuntu-latest, windows-latest] }
    runs-on: ${{ matrix.os }}
    timeout-minutes: 25
    steps:
      - uses: actions/checkout@<sha>
      - uses: dtolnay/rust-toolchain@<sha>
        with: { toolchain: "1.100.1", components: llvm-tools }
      - uses: taiki-e/install-action@<sha>
        with: { tool: cargo-llvm-cov }
      - run: cargo llvm-cov --workspace --locked --lcov --output-path lcov.info
      - uses: actions/upload-artifact@<sha>
        with: { name: coverage-${{ matrix.os }}, path: lcov.info }

  canary:
    strategy:
      fail-fast: false
      matrix: { os: [windows-2025, windows-2022] }
    runs-on: ${{ matrix.os }}
    timeout-minutes: 40
    steps:
      - uses: actions/checkout@<sha>
      - uses: dtolnay/rust-toolchain@<sha>
        with: { toolchain: "1.100.1" }
      - run: cargo build --release --locked
      - run: .\target\release\nenrin.exe --selftest

  audit:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@<sha>
      - uses: EmbarkStudios/cargo-deny-action@<sha>
        with: { command: check }
      - run: cargo outdated --exit-code 1 --ignore ...   # optional, report only
```

Nightly also runs `PROPTEST_CASES=1024`, the 5M-event `dhat` memory test, and the
weekly EVTX fixture generation (`scripts/gen_evtx.ps1` on `windows-latest`).

---

## 5. Release

```yaml
name: release
on:
  push:
    tags: ["v*"]

permissions:
  contents: write
  id-token: write
  attestations: write

jobs:
  build:
    runs-on: windows-2025
    timeout-minutes: 45
    steps:
      - uses: actions/checkout@<sha>
        with: { persist-credentials: false }
      - uses: dtolnay/rust-toolchain@<sha>
        with: { toolchain: "1.100.1" }
      - name: Verify tag matches Cargo.toml
        shell: pwsh
        run: |
          $v = (cargo metadata --no-deps --format-version 1 | ConvertFrom-Json).
               packages | Where-Object name -eq "nenrin-app" | Select-Object -First 1 -Expand version
          if ("v$v" -ne "${{ github.ref_name }}") { throw "tag ${{ github.ref_name }} != v$v" }
      - run: cargo build --release --locked
      - name: Sign (if certificate configured)
        if: vars.SIGNING_ENABLED == 'true'
        run: ./scripts/sign.ps1 target/release/nenrin.exe
      - name: Installer
        shell: pwsh
        run: |
          & "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe" installer\nenrin.iss
      - name: SBOM
        run: cargo cyclonedx --format json --output target/sbom.cdx.json
      - name: Checksums
        shell: pwsh
        run: Get-FileHash dist\* -Algorithm SHA256 | Format-Table -AutoSize | Out-File dist\SHA256SUMS.txt
      - uses: actions/attest-build-provenance@<sha>   # v2
        with:
          subject-path: "dist/*"
      - uses: softprops/action-gh-release@<sha>       # v2
        with:
          files: dist/**
          generate_release_notes: true
```

Artifacts:

```
nenrin-<ver>-x64.zip              # exe, LICENSE, README, THIRD_PARTY
nenrin-<ver>-x64-setup.exe        # Inno Setup, per-user
nenrin-<ver>-x64-symbols.zip      # PDB
SHA256SUMS.txt
sbom.cdx.json
```

Signing: Azure Trusted Signing (~$10/month, OIDC federated, no secret) is the
preferred path; it needs verifiable organisation history. OV/EV certificates cost
$200–600/year and require an HSM/cloud signing. Start the paperwork in M2; if it
is not ready, ship unsigned with a documented SmartScreen warning rather than
delaying the release indefinitely.

**v0.1 as built (`.github/workflows/release.yml`, `scripts/release-package.sh`,
`scripts/release-sums.sh`).** A tag `v*` builds `nenrin-app` and `nenrin-parser`
in release mode on Ubuntu and Windows with `--locked`, packages each platform
into a zip or tar.gz with README, LICENSE and NOTICE, puts the debug files
(`.dwp`, `.pdb`) into a separate `-debug` archive, writes `SHA256SUMS` over all
archives, re-checks it, and creates a **draft** GitHub release. A
`workflow_dispatch` run stops after the checksums. Nothing signs, installs,
attests or publishes; the tag is not compared with the `Cargo.toml` version.
The artifacts of `v0.1.0` are listed in `docs/release-notes-draft.md`.

---

## 6. Caching

- Start with `Swatinem/rust-cache` only. It caches `~/.cargo/registry`,
  `~/.cargo/git`, and `target`, keyed by lockfile, rustc, profile, and flags.
- Save only from `main`; PRs restore the closest `main` cache via prefix
  fallback. This keeps PR runs from evicting the 10 GB repo cache.
- One feature set per job. A second `cargo` invocation with different features
  recompiles GPUI from scratch and doubles the job.
- Add `sccache` only if cold builds exceed ~20 minutes. On Windows, sccache has a
  history of stale-object/PDB corruption; key on `sccache --version` + `rustc
  -vV` and purge on every toolchain bump. Do not cache release `target/`.
- Never cache `dist/`.

---

## 7. Security hardening

- Pin every action to a full commit SHA with a version comment.
- `permissions: contents: read` by default; elevate only in `release`.
- `persist-credentials: false` on checkout; never `pull_request_target` with PR
  code.
- `actions/dependency-review-action` on PRs (fails new high-severity deps).
- `cargo-deny` on PR + nightly (advisories, bans, licenses, sources).
- Dependabot/Renovate weekly, grouped; majors manual.
- Secret scanning + push protection (free on public repos).
- SBOM + build provenance on every release.
- Reproducible build: `--locked`, `SOURCE_DATE_EPOCH`, `--remap-path-prefix`;
  compare hashes before signing.

---

## 8. Failure playbook

| Symptom | Cause | Fix |
|---------|-------|-----|
| `CVT1100 duplicate resource MANIFEST` | own `build.rs` embeds a manifest | remove it; GPUI owns the manifest |
| `LNK1102` / `C1060` OOM | link.exe + PDB + parallel codegen on 16 GB | `CARGO_BUILD_JOBS=2` for release, `debug=0` in CI, keep `link.exe` |
| Disk full mid-link | 8–15 GB `target` + PDBs | clean before release; don't cache release target |
| `path too long` / `LNK1327` | 260-char paths in the dep tree | `core.longpaths`, long-path manifest, short workspace |
| Snapshots differ only by CRLF | `autocrlf=true` on Windows | `.gitattributes` LF + `core.autocrlf=false` + normalize |
| Random `LNK2019` / stale objects | sccache or target-cache poisoning | purge cache, bump key, `CARGO_INCREMENTAL=0` |
| `link.exe` not found under bash | Git's `link` shadows MSVC | use pwsh, or fix PATH order |
| GUI test hangs | session 0 / no GPU | headless tests only; `--smoke-window` non-blocking |
| `os error 32` on cleanup | open mmap/SQLite handle | drop handles before delete/rename; retry with backoff |
| Installer works locally, fails in CI | missing Inno Setup path | call `ISCC.exe` by full path; assert `if-no-files-found: error` |
| ReFS `D:` breaks a script | no 8.3 short names | use full paths; never `PROGRA~1` |

---

## 9. Branch protection and merge queue

Required checks on `main` (target). **v0.1 as built:** `main` has no branch
protection rule (checked with the GitHub API on 2026-12-06), so nothing is
enforced by the host; the jobs that exist and that the merge rule in `AGENTS.md`
refers to are:

- `lint` (format and clippy on Ubuntu)
- `deny`
- `test (ubuntu-latest)`
- `test (windows-latest)`

The target list also had separate `fmt`, `clippy` and `msrv` jobs.

Also:

- Require a pull request, linear history, and conversation resolution.
- Enable the merge queue (`merge_group` trigger already present) so a stale PR
  cannot land on a newer main.
- No direct pushes, including admins (or a documented break-glass process).
- `CODEOWNERS` for `crates/core`, `crates/ingest`, `.github/workflows`,
  `installer/`.
- A green Windows job is non-negotiable; a red Windows job blocks merge even if
  Linux is green.

---

## 10. Cost and time

| Scenario | Time | Notes |
|----------|------|-------|
| Warm PR | 13–15 min | fmt + max(clippy, Linux test, Windows test) |
| Cold PR | 22–28 min | acceptable, cache warms |
| Nightly | 30–45 min | fuzz + bench + coverage + canary |
| Release | 25–35 min | build + sign + installer + SBOM |

Public repo: standard runners are free; the constraint is wall clock and the
20-job concurrency cap. Private repo: ~$0.30/PR at 300 PRs/month ≈ $90/month —
cheaper than one escaped Windows regression.

---

## 11. Local parity

A Linux `cargo check` proves nothing about Windows. Before pushing a
Windows-touching change:

```bash
rustup target add x86_64-pc-windows-msvc
cargo install --locked cargo-xwin

cargo xwin check --workspace --all-targets --target x86_64-pc-windows-msvc
cargo xwin clippy --workspace --all-targets --target x86_64-pc-windows-msvc -- -D warnings
```

`cargo-xwin` downloads the MSVC CRT + Windows SDK (implicit EULA acceptance),
uses `clang-cl`/`lld-link`, and catches ~80% of Windows breakage: `cfg(windows)`
types, missing `windows` crate features, `HWND` mismatches, path API misuse. It
cannot catch D3D/DComp init, DPI, font fallback, mandatory locking,
delete-on-open, installer, or manifest. CI must do those.

`just` recipes (optional but recommended):

```make
check:      cargo fmt --check && cargo clippy --workspace --all-targets -- -D warnings && cargo nextest run --workspace
win-check:  cargo xwin check --workspace --all-targets --target x86_64-pc-windows-msvc
test:       cargo nextest run --workspace --all-targets
bench:      cargo bench --workspace
dist:       cargo xtask dist
```

---

## 12. First-commit checklist

**v0.1 as built:** done are the toolchain pin, `.gitattributes`, `ci.yml`,
`release.yml`, `perf.yml`, `deny.toml` and the Windows checklist
(`docs/windows-run-checklist.md`, not yet run). Not done: `.cargo/config.toml`,
`nightly.yml`, `rustfmt.toml`, `clippy.toml`, `CODEOWNERS`, Dependabot, the
installer, the icon and version resource, `--selftest`, branch protection.

- [ ] `.gitattributes` with `* text=auto eol=lf`, `*.evtx binary`, `*.nrn binary`
- [ ] `rust-toolchain.toml` pinned to 1.100.1
- [ ] `.cargo/config.toml` with `+crt-static` for the MSVC target
- [ ] `ci.yml` with fmt, clippy, Linux + Windows test, deny, msrv
- [ ] `nightly.yml` and `release.yml`
- [ ] `deny.toml` license allowlist and ban list
- [ ] `rustfmt.toml`, `clippy.toml`
- [ ] `CODEOWNERS`, Dependabot/Renovate config
- [ ] `installer/nenrin.iss` placeholder and icon/version `.rc`
- [ ] A trivial `nenrin-app --selftest` that compiles and exits 0 on Windows
- [ ] Branch protection with `test (windows-latest)` required
- [ ] `docs/windows-smoke.md` manual checklist
