# 07 — The Ten-Agent Debate

> Historical record. The review in `09-review-and-v0.1-scope.md` narrows the scope
> and corrects several points (ADR-025 to ADR-029). Resolutions C6 (three parsers
> in v1) and C11 (Windows as primary product) are superseded for the first build.

Ten specialist agents argued the design independently. They did not see each
other's papers. After the first round, each was asked the same follow-up:
**state your target-user and data-volume assumptions explicitly, and say which
recommendations would flip if they were different.** That follow-up was the most
useful round: most of the apparent disagreement dissolved once the numbers were
on the table.

This document records the positions, the assumptions, the conflicts, and the
resolutions. The binding output is `06-decisions.md`.

---

## 1. Method

| # | Agent | Lens |
|---|-------|------|
| 1 | GPUI framework expert | API, virtualisation, rendering, Windows backend |
| 2 | Rust performance architect | Data layout, indexes, query engine, memory |
| 3 | Windows platform specialist | Toolchain, GPUI/D3D, paths, packaging, CI |
| 4 | Digital forensics domain expert | Time semantics, EVTX/browser/Plaso, provenance |
| 5 | Parser/ingestion engineer | Crates, hostile input, streaming, fixtures |
| 6 | UX/interaction designer | Layout, filtering, inspector, accessibility |
| 7 | Testing/QA strategist | Pyramid, determinism, fuzzing, CI matrix |
| 8 | CI/CD and release engineer | Workflows, Windows runner, caching, signing |
| 9 | Security/reliability engineer | Threat model, isolation, supply chain, privacy |
| 10 | Red team / devil's advocate | Attack the premise, the framework, the scope |

Round 1: ~900-word position paper each. Round 2: ~200-word assumption addendum
each. No agent was told the others' conclusions.

---

## 2. The assumption matrix

This is the single most important table in the debate. The plan's canonical
profile (`06-decisions.md` §0) is the bold row.

| Agent | Typical events | p95 | Max designed for | RAM assumed | Primary user |
|-------|---------------|-----|------------------|-------------|--------------|
| 1 GPUI | 2–5M | 15M | 50M | 32–64 GB | Deep-dive examiner |
| 2 Perf | 1–2M | 5M | 20M | 32 GB | Deep-dive examiner |
| 3 Windows | 50k–200k | 2M | 10M | 16 GB (RDP/Citrix) | Examiner, no admin |
| 4 Forensics | 200k–1M | 5M | 20M | 32 GB | Examiner/IR consultant |
| 5 Parser | 200k–800k | 5M | 50M | 32 GB | DFIR examiner |
| 6 UX | 500k–1.5M | 5M | 50M | 32 GB | Examiner + secondary SOC |
| 7 Testing | 500k | 5M | 50M | 16–32 GB | Examiner/SOC escalation |
| 8 CI | 50k–200k | 1M | 10M | 16–32 GB | Examiner, air-gapped |
| 9 Security | 200k–2M | 10M | 50M | 32 GB | DFIR examiner/SOC Tier-3 |
| 10 Red team | 500k–2M | 5M | 50M | 16 GB (32 p95) | Examiner/IR consultant |
| **Plan** | **1–3M** | **5M** | **10M** | **16 GB baseline, 32 GB recommended, 8 GB minimum** | **Deep-dive examiner; SOC secondary** |

### What the matrix reveals

1. **The typical case is 0.2–2M events, not 50M.** Almost every agent's "max" is
   a hypothetical multi-host enterprise case. The plan should optimise for 1–3M,
   guarantee 5M, and design a graceful ceiling at 10M. A 50M design would change
   the data layer for a case most users never open.
2. **The RAM disagreement is really a hardware-tier disagreement.** Agents
   assuming 32–64 GB keep everything resident; agents assuming 8–16 GB demand
   mmap and streaming. The plan targets 16 GB baseline and uses mmap-first, which
   satisfies both: 32 GB users get page-cache speed, 8 GB users get bounded RSS.
3. **The SOC-vs-examiner split is a product-mode split, not an architecture
   split.** SOC users want live tail, saved hunts, sub-2s open, and MSI/auto-
   update; examiners want provenance, export manifests, and byte offsets. The
   same core serves both; v1 ships examiner mode and a thin triage preset.
4. **The 50M cases are a v2 trigger, not a v1 requirement.** If real users bring
   50M, the correct response is out-of-core/DuckDB/Parquet or a thin client, not
   more indexes in RAM.

---

## 3. Agent addenda (verbatim-in-substance)

### Agent 1 — GPUI framework expert

**Assumptions.** DFIR examiner in a lab/consulting practice; Windows 11 Pro,
32–64 GB, 8–16 cores, discrete or strong iGPU, 1440p/dual 1080p; deep-dive for
hours-to-days; operator, not buyer. Typical 2–5M events, p95 15M, max 50M;
5–50 files; 30 days typical, 12 months max; 200–400 B/event; ≤8 GB resident,
≤3 min typical ingest.

**Flips.** At ≤500k and 8 GB: drop the columnar snapshot and streaming
machinery, hold `Vec<Event>` in the entity, use a plain variable-height list, skip
debounce. If the buyer is compliance-driven: accessibility becomes blocking and
vendor Zed's table. For SOC: saved filters, tail mode, <2 s cold start, and pin
crates.io 0.2.2 for stability. Above 100M/32 GB: mmap'd Arrow/IPC + on-disk index.

### Agent 2 — Rust performance architect

**Assumptions.** Examiner/responder; Windows 10/11, 32 GB, 8–16 cores, iGPU,
1080p/1440p; lab deep-dive. Typical 1–2M, p95 5M, max 20M; 3–10 sources; 1–30
days; 100–150 B messages; 2–4 GB budget; 5M ingest in 2–5 min, reopen in seconds.

**Flips.** At ≤500k: drop mmap and roaring; re-ingest <10 s, sorted `Vec<u32>` +
bitset. On 8 GB or 20M: message templating, chunked on-disk arena with LRU,
trigram-only text search, 1 GB cap — all mandatory, not v2. For SOC: streaming
append-only ingest, incremental merge, 16 ms budget, saved filters over reopen
caching.

### Agent 3 — Windows platform specialist

**Assumptions.** Trained examiner (3+ years), corporate Windows 10/11 laptop,
16 GB, 8-core, iGPU, 1080p/1440p at 125–150%, often RDP/Citrix, no admin.
Operator, not buyer. Typical 50k–200k, p95 2M, max 10M; 1–5 sources typical,
200 max; 300–800 B/event; ≤4 GB RSS, ≤2 min first view.

**Flips.** At 50M/multi-TB: Arrow/Parquet + DataFusion/DuckDB, virtualised-only
UI. On 8 GB/4 GB Citrix: streaming ingest, read-only mmap, bounded caches,
on-demand text index. For SOC: live tail, auto-update, signed MSI via GPO; drop
installer/PDB/long-path depth. If procurement is the buyer: MSI/signing moves
from optional to blocking.

### Agent 4 — Digital forensics domain expert

**Assumptions.** Examiner/IR consultant; Windows 11, 32 GB, 8–16 cores, iGPU,
1440p; deep-dive over days; operator. Typical 200k–1M, p95 5M, max 20M; 3–10
sources; 1–30 days; ~400 B rendered / ~120 B stored; ≤4 GB; 5M load-and-render
<60 s; sub-second filter.

**Flips.** At ≤500k: drop chunked/columnar complexity; in-memory sort; SQLite
provenance joins suffice. On 8 GB: mmap columns + LRU, on-demand ±N context.
For SOC: saved detections, 1102 banner, one-click pivots over raw-byte
provenance. Above 20M/multi-host: server-side ingest, thin client.

### Agent 5 — Parser/ingestion engineer

**Assumptions.** DFIR examiner in a boutique lab/internal IR; Windows 11, 32 GB,
8–16 cores, iGPU, 1440p; multi-hour deep-dive; not the buyer. Typical 200k–800k,
p95 5M, max 50M; 3–15 files typical, ~40 p95; 1–30 days, 1 year max; 200–600 B
messages; ≤4 GB; ≤90 s per 1M, ≤10 min at 10M.

**Flips.** At 500M/server-scale: drop per-record BLAKE3 and the in-memory
`content_key` map; dedup in SQLite with xxh3. On 8 GB: rayon 8→2 threads, batch
8→2 MiB, token-walk only (no JSON fallback). For SOC (2-min SLA): drop Plaso CSV
and cursor/seek resume; optimise first 10k rendered in 3 s.

### Agent 6 — UX/interaction designer

**Assumptions.** DFIR examiner/IR lead, keyboard-native, 2–5 years; Windows 11,
32 GB, 8–12 cores, iGPU, 1080p–1440p, 100–150%; deep-dive hours-to-days; SOC
secondary; operator. Typical 500k–1.5M, p95 5M, max 50M; 3–15 files, 200 worst;
1–30 days, 90 p95; 300–800 B raw, ~200 B resident; <8 GB at 5M, usable at 10%.

**Flips.** At ≤500k: drop histogram brushing, progressive ingest, and
dim-and-keep; load synchronously, accept a brief blank. On 8 GB: mmap columns,
18 px compact rows, lazy provenance hashes, fewer histogram bins, cut accessible
list mode. For SOC: saved-filter hotkeys and `n/N` over the raw XML tab; a triage
mode that hides facets/provenance.

### Agent 7 — Testing/QA strategist

**Assumptions.** Examiner or SOC escalation analyst; Windows 11, 16 GB (32 GB
deep-dive), 8-core, iGPU, 1080p–1440p, occasionally 4K over RDP; deep-dive
primary, SOC secondary; operator. Typical 500k, p95 5M, max 50M; 5–20 sources,
~50 p95; 30 days typical, 1 year p95, 5 years max; ~400 B raw/200 B normalised;
≤4 GB at p95; 5M ingest ≤60 s, first paint ≤2 s.

**Flips.** On 8 GB/4-core: drop result cache and mmap index, make streaming
mandatory, move the 50M bench to a blocking gate. If max is 500k: drop SQLite for
in-memory `Vec` + arrow, cut virtualisation tests, cut benches to 5. For SOC:
sub-second first paint, saved queries, curated default view over export fidelity.
If operator is buyer: licensing/telemetry/update tests become blocking.

### Agent 8 — CI/CD and release engineer

**Assumptions.** Examiner/responder; Windows 10/11, 16–32 GB, 8-core, iGPU/Modest
dGPU, 1080p; lab or deep-dive, often air-gapped; operator; buyer is lab
manager/security director (MSI/GPO/signing matter). Typical 50k–200k, p95 1M,
max 10M; 1–10 sources, 5–30 files; hours–90 days; 300–800 B; 2–4 GB; ingest
<60 s typical, <5 min p95.

**Flips.** At 10M/>5 GB: drop all-in-memory `Vec<Event>` for mmap/SQLite/Arrow,
streaming ingest, 10M nightly bench. On 8 GB: no WebView, software-rendering
fallback, low-memory smoke. For SOC: sub-2 s open, saved filters, signed
auto-update/MSI. If air-gapped: offline installer primary, no auto-update.

### Agent 9 — Security/reliability engineer

**Assumptions.** DFIR examiner/SOC Tier-3; Windows 11 23H2, 32 GB, 8–16 cores,
iGPU/mid dGPU, 1440p/1080p, corporate-managed (BitLocker, no admin, EDR, egress
firewall); operator; procurement buys site licence. Typical 200k–2M, p95 10M,
max 50M; 1–5 sources typical, 15 p95, 40 max; 30 days p95, 2 years max; 200–400 B
mean, 8 KB tail; 2 GB worker/3 GB UI cap.

**Flips.** At ≤500k: drop the separate parser process; in-process `catch_unwind`
+ 3 GB cap is enough. On 8 GB: mmap segments with a 1.5 GiB budget and eviction.
For SOC: auto-ingest and quarantine-on-failure over blocking integrity checks;
P2 mitigations can slip. If the buyer demands telemetry/crash upload: contractual
fight, not a technical one.

### Agent 10 — Red team

**Assumptions.** Examiner/IR consultant; Windows 11 corporate laptop, 16 GB
(32 GB p95), 8-core, Iris Xe, 1080p/4K external; offline/air-gapped; 1–6 hour
sessions; operator, buyer is lab manager/partner. Typical 500k–2M, p95 5M, max
50M; 3–10 sources; 1–30 days; 150–400 B; ≤4 GB; ≥200k events/s ingest; ≤60 s to
first usable view at 5M.

**Flips.** At ≤500k: GPUI vs egui is irrelevant; plain `Vec` + index beats
DuckDB; infinite scroll acceptable; drop histogram-first. On 8 GB/50M: DuckDB/
Parquet mandatory, reject the in-memory layer. For SOC: live tail, saved hunts,
alerting; drop Plaso/EVTX depth; choose Tauri/Qt for accessibility/IME. For a
GPU-workstation lab: Win32/WinUI or Qt becomes defensible.

---

## 4. Conflicts and resolutions

| # | Conflict | Positions | Resolution | Rationale |
|---|----------|-----------|------------|-----------|
| C1 | Framework | Agent 1: GPUI, pin git rev. Agent 10: reject GPUI sequencing; egui/Tauri/Qt. | **GPUI via `gpui-kit` 0.12, M0 spike, fallback documented** | User requirement; `gpui-kit` removes the "no table" tax; spike is a numeric gate, not faith. Core crates are UI-agnostic so a fallback is real. |
| C2 | Table widget | Agent 1/6/10: GPUI has no table; you will build one. | **`DataTable`/`TableDelegate` from `gpui-kit`** | Verified: virtual scrolling, fixed/resizable columns, sorting, selection, AccessKit, headless UI tests. We own the delegate, not the grid. |
| C3 | Store | Agent 2: in-memory + mmap cache. Agent 10: DuckDB/Parquet. Agent 4/3/9: mmap on 8 GB. | **Mmap-first `.nrn` columnar store; in-memory builder; DuckDB only as a v2 trigger** | 5M/10M fits; mmap solves the 16 GB/8 GB tier; DuckDB adds build/binary/ownership cost for a workload of simple predicates. |
| C4 | Query engine | Agent 2: hand-rolled bitmaps. Agent 10: DuckDB. | **Hand-rolled bitmap plan** | Row-id control, cancellation, facet/histogram integration, Windows build simplicity. Revisit only for joins/aggregations or 50M. |
| C5 | Time | Agent 4: i64 µs. Agent 2: i64 ns. | **i64 ns + range flag; 1601 sentinel → unknown** | Preserves 100 ns EVTX ticks and exact ordering; 1677–2262 covers real events; out-of-range is flagged, not clamped. |
| C6 | Scope | Agent 10: cut to EVTX + Chromium + CSV. Agents 4/5: Plaso matters. | **EVTX + Chromium + Plaso CSV; Firefox v1.1** | Plaso CSV is a CSV preset, not a fifth binary parser; Edge is Chromium; Firefox is additive later. |
| C7 | Windows CI | Agent 10: `cargo check` + nightly is enough. Agents 3/8: real build + launch. | **Real Windows build + headless tests + `--selftest` on every PR; no pixel gate** | Catches linker/manifest/path/cfg bugs immediately; avoids flaky GPU tests. `--smoke-window` non-blocking on PR, required on main. |
| C8 | Parser isolation | Agent 9: mandatory in v1. Agent 2: unnecessary at 500k. | **`ParserHost` trait; in-process early; process worker is a release blocker** | Security invariant without blocking M1. The UI never parses untrusted bytes in a shipped build. |
| C9 | Accessibility | Agent 1/6: GPUI grid semantics are missing. Agent 10: choose Tauri/Qt. | **AccessKit via `gpui-kit` + keyboard-complete + documented limits** | Honest v1: usable without a mouse, not a fully accessible grid. Revisit when upstream adds semantics. |
| C10 | Ingest interactivity | Agent 6: usable at 10% ingest. Agent 8: <60 s to first view. | **v1: progress + preview; full partial-query at v1.1** | Incremental sealed-segment publish is real work; not on the critical path for the examiner's 1–3M case. |
| C11 | Target user | Examiner (most) vs SOC (secondary). | **Examiner-first; SOC triage preset in v1.1** | Provenance/export are the differentiators; SOC wants live tail and MSI, which are a mode, not a rewrite. |
| C12 | Data volume | Typical 50k–5M; max 10M–50M. | **Optimise 1–3M, guarantee 5M, design ceiling 10M** | The typical case is small; 50M is a v2 out-of-core/thin-client decision. |
| C13 | RAM | 8 GB minimum vs 32–64 GB assumed. | **16 GB baseline; 8 GB degraded mode; 32 GB recommended** | mmap-first + caps + no WebView; 8 GB runs with a lower row cache and text index. |
| C14 | Packaging | Agent 3: Inno + static CRT. Agent 8: MSI for procurement. Agent 10: signing matters. | **Zip + per-user Inno Setup in v1; WiX MSI if procurement requires; signing budgeted** | Operator-first install without admin; MSI is an enterprise follow-up, not a v1 blocker. |
| C15 | Telemetry | Agent 9: none. Agent 3/8: buyer may demand it. | **None in v1; any future telemetry is opt-in and separately audited** | Air-gapped evidence handling is a feature. |

---

## 5. What changed because of the debate

These are the concrete changes adopted after round 1 and the assumption
addenda:

1. **`gpui-kit` instead of raw `gpui` / a git rev.** The table, AccessKit, and
   headless tests are real; the exact `gpui-pre 0.3.15` pin is verifiable.
2. **Mmap-first store instead of pure in-memory.** The 8–16 GB tier and the
   50M hypothetical both pointed the same way; the `.nrn` file is now central.
3. **i64 nanoseconds with a range flag instead of micros.** Preserves 100 ns
   EVTX ticks; the domain agent's micros concern is handled by the flag.
4. **Scope cut to three parsers for v1.** Firefox moves to v1.1; Plaso stays as
   CSV. The red team's "five parsers is a research project" is accepted.
5. **Parser worker as a release blocker, not an M1 feature.** The `ParserHost`
   trait keeps early milestones simple without weakening the shipped invariant.
6. **Fixed-row-height table, no inline expansion.** The UX and perf agents
   independently demanded it; scroll-to-time correctness depends on it.
7. **Query AST as the single UI state.** Chips/facets/brushes all emit the same
   clauses; the text and the UI cannot diverge.
8. **Windows real build + headless tests, no pixel gate.** The red team's
   "CI theatre" warning is honoured by not gating pixels; the Windows agents'
   "compile and launch" requirement is honoured by `--selftest`.
9. **Assumption register in `06-decisions.md` §0.** Every future disagreement
   must cite a user/data-volume assumption.
10. **EVTX fixtures generated on Windows CI.** Clean licensing, small repo.
11. **CSV export injection guard, `panic = "unwind"`, read-only evidence.**
    Security invariants moved into the architecture, not a checklist.
12. **Inno Setup + static CRT + no duplicate manifest.** Windows packaging
    details that would otherwise cost days.

---

## 6. Dissent recorded

The red team's full position is not adopted, and that is deliberate. Its
strongest points and the plan's answers:

| Red-team objection | Plan's answer | Residual risk |
|--------------------|---------------|---------------|
| "GPUI is a bet on Zed's roadmap, not your problem." | True; mitigated by `gpui-kit`, exact pin, M0 numeric gate, UI-agnostic core, and a documented egui/custom-list fallback. | A GPUI upgrade can still consume a milestone buffer. |
| "Nobody scrolls 10M rows." | Agreed; the design is query-first with a histogram and time-window brush, not infinite scroll as the primary workflow. | The table still supports full scroll because analysts expect it. |
| "Windows CI is mostly theatre." | Partly agreed: no pixel gate, no GUI test on PR. But compile/link/manifest/headless tests are real and catch real breakage. | `--smoke-window` is non-blocking on PR, so a renderer-only bug can reach main. |
| "Five parsers is a research project." | Accepted: three in v1, Firefox v1.1. | Plaso CSV heterogeneity will still produce edge cases. |
| "In-memory is the wrong default." | Accepted: mmap-first `.nrn`. | The 50M case is out of scope; it needs a different design. |
| "The market is full (Timesketch, Kibana, AXIOM)." | The bet is local-first, sub-50 ms filtering, provenance-as-a-column, and reproducible exports for the individual examiner. | If buyers only want a dashboard, this is a niche tool. |
| "A forensic tool without hashing/provenance invites testimony challenges." | Provenance, hashes, read-only evidence, and export manifests are P0. | Legal review is still recommended before court use. |

**Dissent retained:** Agent 2 would drop mmap/roaring below 500k events; Agent 10
would build the shell in egui and treat GPUI as an experiment. Both are recorded
as valid positions under their assumptions. The plan chooses the 5M/10M target
because the user's brief explicitly asks for millions of events, and because the
mmap design degrades gracefully to 500k.

---

## 7. Decision flips by assumption

Use this table when a real user or case contradicts the plan's profile. It is
the fastest way to reopen the right ADR.

| If this becomes true | Flip | ADR to reopen |
|----------------------|------|---------------|
| Typical case ≤500k, 8 GB laptop | Drop mmap/roaring/text index complexity; in-memory `Vec` + sorted ids; skip histogram brushing/progressive ingest | 004, 006, 007 |
| p95 ≥20M or max ≥50M | Out-of-core columnar or DuckDB/Parquet; thin client/server; 10M+ nightly bench | 006, 007 |
| 8 GB is the primary machine | 1–1.5 GB cap; chunked arena + LRU; 2 rayon threads; 2 MiB batches; no JSON EVTX fallback | 004, 008 |
| SOC triage becomes primary | Live tail, saved hunts, sub-2 s open, triage mode, MSI/auto-update; provenance becomes drill-down | 010, 015, 022 |
| Buyer/procurement becomes primary | MSI/WiX, code signing, GPO, audit logs; accessibility blocking | 021, 022 |
| Air-gapped deployment mandatory | Offline installer primary; no auto-update/telemetry (already true) | 014, 022 |
| GPUI misses M0 by >2× | Pinned `gpui-pre` + custom `uniform_list`, then egui shell over the same core | 001 |
| Query needs joins/aggregations | DuckDB behind the `Query` trait; AST/UI unchanged | 006 |
| Telemetry demanded | Contractual change; opt-in, redacted, separately audited | 014 |

---

## 8. How to use this document

- When you disagree with a decision, first find the assumption it depends on in
  §2 or §7. If your assumption is different, the decision may be right for a
  different product — write an ADR amendment, don't argue in a PR.
- When a beta user reports "it's slow", record their case size, RAM, and source
  mix before changing code. The fix for a 500k/8 GB user is not the fix for a
  5M/32 GB user.
- When a milestone gate fails, check §7 before adding scope. The cheapest
  response is often to narrow the assumption, not to rebuild the layer.
