# R2 security review — IPC and host: hostile worker bytes

Reviewer: minimax (subagent). Branch `chore/review-minimax`, worktree `~/Projects/nenrin-review`.
Scope: `crates/core/src/ipc.rs` (whole file), `crates/core/src/host/mod.rs`,
`crates/core/src/host/limits.rs`, `docs/06-decisions.md` ADR-009.
Threat model: the worker (`nenrin-parser`) is compromised or buggy; every byte it writes to
stdout is attacker-controlled. The host (UI process) must not panic, must not allocate more
than the frame justifies, and must not hang.

Method: read-only. No code edited, no `cargo` run, nothing committed. Every size or bound below
comes from reading the source; nothing was measured. Items I could not settle are marked UNSURE.

## Counts

| Severity | Count |
|----------|-------|
| PANIC | 0 |
| MEMORY | 4 (one of them UNSURE) |
| HANG | 1 |
| SAFE | 26 |

No `unwrap`, `expect`, `panic!`, `unreachable!`, `assert!` or direct slice index exists in the
non-test code of the three files. All such occurrences are inside `#[cfg(test)]` modules
(`ipc.rs:1012, 1015, 1022, 1023, 1025, 1056, 1057, 1092, 1093, 1095, 1101-1250, 1207, 1213`;
`host/mod.rs:637, 647, 652`) and take no wire value. `limits.rs` holds no wire data at all.

---

## 1. Panicking constructs and `as` casts on wire values

| # | Location | Code | Attack / result | Severity |
|---|----------|------|-----------------|----------|
| 1 | `crates/core/src/ipc.rs:118` | `if body.len() != len as usize {` | Worker sends a frame length of `0xFFFFFFFF`; `len` is already rejected at line 112, and `u32 as usize` is widening on every target with a 32-bit or wider `usize`, so no truncation and no panic. | SAFE |
| 2 | `crates/core/src/ipc.rs:264` | `let len = self.u32()? as usize;` | Worker sends a string length of `0xFFFFFFFF`; the cast cannot truncate or panic, and `take` (line 236, `split_at_checked`) turns the impossible length into `IpcError::Malformed`. | SAFE |
| 3 | `crates/core/src/ipc.rs:294` | `let n = self.u32()? as usize;` | Worker sends a count of `0xFFFFFFFF`; same widening cast, and the value is then bounded at line 295 before any use. | SAFE |
| 4 | `crates/core/src/ipc.rs:593` | `let tz_offset_min = d.opt(\|d\| Ok(d.u16()? as i16))?;` | Worker sends `0xFFFF` for the offset: no panic, but the host stores `tz_offset_min = Some(-1)` instead of refusing the value. Data-integrity only, outside the panic/memory/hang classes. | SAFE |
| 5 | `crates/core/src/host/mod.rs:283` | `status.code().map(\|c\| c as u32),` | Worker exits with code `-1`: an `as` cast never panics, and the value is only compared against three constants at line 284. | SAFE |
| 6 | `crates/core/src/host/mod.rs:483` | `RunEnd::Stopped => outcome.unwrap_or(Err(SourceError::Cancelled)),` | `unwrap_or`, not `unwrap`: a worker that stops without a final message yields `Cancelled`, no panic. | SAFE |
| 7 | `crates/core/src/host/mod.rs:600` | `RunEnd::Stopped => outcome.unwrap_or_else(\|\| {` | Same shape for Raw XML: `unwrap_or_else`, no panic. | SAFE |

Every field read goes through `Dec::take` (`ipc.rs:235-242`, `split_at_checked`) or
`Dec::array` (`ipc.rs:243-247`, `try_into` with `map_err`); `read_full` uses
`buf.get_mut(done..)` (`ipc.rs:89`). Enum tags are matched with a rejecting `_` arm or
`.get(usize::from(v))` (`ipc.rs:411-416`). I found no index expression on a wire-derived value.

## 2. Arithmetic on wire values

| # | Location | Code | Attack / result | Severity |
|---|----------|------|-----------------|----------|
| 8 | `crates/core/src/ipc.rs:295` | `if n.saturating_mul(min_item) > self.0.len() {` | Worker sends a count of `0xFFFFFFFF` with a short body: `saturating_mul` cannot overflow, the comparison rejects the count before any allocation. | SAFE |
| 9 | `crates/core/src/ipc.rs:302-308` | `let d = Duration::new(self.u64()?, self.u32()?.min(999_999_999));` then `UNIX_EPOCH.checked_add(d)` / `checked_sub(d)` | Worker sends seconds `u64::MAX` and nanos `0xFFFFFFFF`: nanos are clamped, `Duration::new` cannot panic with nanos below 1e9, and the checked `SystemTime` arithmetic returns `None`, which becomes `IpcError::Malformed`. | SAFE |
| 10 | `crates/core/src/host/mod.rs:448` | `events.set(events.get() + 1);` | The only plain `+` on a wire-derived value: a debug build panics on `u64` overflow, which needs 2^64 event frames, at least 5 bytes each on the wire (about 9.2e19 bytes). Not reachable. | SAFE |

No other arithmetic is performed on a wire value. Lengths are only compared or passed to
`take`; `write_frame` (`ipc.rs:125-128`) uses `u32::try_from` on the encode side.

## 3. Allocations sized by wire values

No `Vec::with_capacity`, `reserve`, `String::with_capacity` or `vec![x; n]` in the three files
takes its size from the wire. Every wire-sized allocation is either a bounded copy of bytes
already in the frame, or a `push` loop bounded by `Dec::count`.

| # | Location | Code | Bound / attack | Severity |
|---|----------|------|----------------|----------|
| 11 | `crates/core/src/ipc.rs:116-117` | `let mut body = Vec::new();` / `r.take(u64::from(len)).read_to_end(&mut body)?;` | Bounded by `MAX_FRAME` (16 MiB), checked at line 112, and the buffer grows only as bytes arrive, so a lying length reserves nothing. Worker sends `len = 16 MiB` and then 16 MiB of zeros: one 16 MiB buffer, then `Malformed` on the fields. | SAFE |
| 12 | `crates/core/src/ipc.rs:268` | `String::from_utf8(self.bytes()?.to_vec())` | Bounded by the bytes left in the frame, so at most 16 MiB per string. Worker sends one `RawXmlOk` with a 16 MiB string: one 16 MiB allocation, no amplification. | SAFE |
| 13 | `crates/core/src/ipc.rs:667-676` | `let mut issues = Vec::new();` / `for _ in 0..n { issues.push(RecordIssue { … }) }` | **Bounded only by `MAX_FRAME`, with amplification.** `d.count(8)` at line 666 allows one issue per 8 wire bytes (severity, code, two flags, empty message length), so a 16 MiB `Done` frame yields about 2,097,151 `RecordIssue` values. Each is at least 48 bytes by field layout (`model.rs:179-185`: two `u8`, `Option<u32>`, `Option<u64>`, `String`), so the host asks for roughly 100 MiB, and `Vec` doubling can hold old and new buffers at once. The 1,000-issue cap (`MAX_STORED_ISSUES`, `evtx_source.rs:37`) is applied only by the in-process parser at `evtx_source.rs:210`; the host never re-applies it. Worker sends one 16 MiB `Done` frame of 8-byte issues: the host allocates about 100 MiB and keeps all of it in `Loaded.reports` (`load.rs:39, 167`). | MEMORY |
| 14 | `crates/core/src/ipc.rs:679-682` | `let mut issue_counts = BTreeMap::new();` / `for _ in 0..n { issue_counts.insert(issue_code_from(d.u8()?)?, d.u64()?); }` | The loop may run about 1.86 M times (16 MiB / 9), but only 15 distinct keys exist (`ISSUE_CODES`, `ipc.rs:385-401`), so duplicates overwrite and the map never exceeds 15 entries. | SAFE |
| 15 | `crates/core/src/ipc.rs:733-742` | `let n = d.count(1)?;` / `let mut changes = Vec::new();` | `count(1)` would allow one entry per byte left, but each byte must be 0, 1 or 2 (lines 736-741), so the loop fails with `Malformed` after at most 3 pushes. | SAFE |
| 16 | `crates/core/src/host/mod.rs:162, 241-248` | `let (tx, rx) = sync_channel(64);` / `batch.push(resp);` / `tx.send(Msg::Batch(std::mem::take(&mut batch)))` | Bounded by `BATCH` (256, line 101) and the channel depth (64), but each `Response` can carry a 16 MiB string (finding 12), so up to 64 x 256 decoded responses can sit in flight. Worker streams 16 MiB event messages faster than the host drains them: the reader thread fills the channel and the host holds hundreds of MiB, in theory 64 x 256 x 16 MiB. The practical ceiling is pipe throughput against the host's drain rate, which I did not measure. | MEMORY |
| 17 | `crates/core/src/host/mod.rs:494-498` | `if let Some((cut, _)) = s.char_indices().nth(MAX_WORKER_CHARS) { s.truncate(cut); }` | `String::truncate` sets the length and keeps the capacity, so a 16 MiB message stays a 16 MiB heap buffer after being cut to 257 characters. For report issues the clamped string is kept in `Loaded.reports` (`load.rs:39`) for the life of the case. Worker sends one `Done` frame with a single 16 MiB issue message: the host retains 16 MiB for a 257-character sentence. Event messages do not retain it, because the store copies only `len` bytes into its arena (`store.rs:413`). | MEMORY |
| 18 | `crates/core/src/host/mod.rs:164` | `BufReader::with_capacity(1 << 18, stdout)` | Constant 256 KiB, not wire-sized. | SAFE |
| 19 | `crates/core/src/ipc.rs:209, 228` | `PathBuf::from(std::ffi::OsStr::from_bytes(b))` | Copies at most the bytes left in the frame, so at most 16 MiB. | SAFE |
| 20 | `crates/core/src/host/mod.rs:553-559` | `issues: vec![RecordIssue { … }]` | One element, constant. | SAFE |
| 21 | `crates/core/src/host/mod.rs:543-544` | `let mut issue_counts = std::collections::BTreeMap::new();` / `issue_counts.insert(failure.code, 1);` | One entry, constant. | SAFE |

## 4. Loops whose iteration count comes from the wire

| # | Location | Code | Bound / attack | Severity |
|---|----------|------|----------------|----------|
| 22 | `crates/core/src/ipc.rs:668` | `for _ in 0..n {` (report issues) | Bounded by `count(8)` at line 666, so at most bytes-left / 8, about 2 M. The loop itself cannot spin; the cost is the allocation in finding 13. | SAFE |
| 23 | `crates/core/src/ipc.rs:680` | `for _ in 0..n {` (issue counts) | Bounded by `count(9)` at line 678; each iteration consumes 9 bytes, so it ends with the frame. | SAFE |
| 24 | `crates/core/src/ipc.rs:735` | `for _ in 0..n {` (changes) | At most 3 iterations before `Malformed` (finding 15). | SAFE |
| 25 | `crates/core/src/host/mod.rs:242` and `crates/core/src/host/mod.rs:327` | `loop {` (reader) / `loop {` (run) | **No total bound.** The number of iterations is the number of frames the worker chooses to send. `SILENCE_TIMEOUT` (60 s, line 109) and `HELLO_TIMEOUT` (10 s, line 104) bound only the gap between messages, and `last_heard` is reset on every batch (line 357). Worker sends one small valid event every 30 s forever: the host keeps reading and inserting rows, and the only stops are the user's cancel flag, end of stream, or the store's limits (`StoreLimits` defaults are `max_rows = u32::MAX - 1` and `max_arena_bytes = u32::MAX`, `store.rs:41-48`). The 2 GiB cap of ADR-009 applies to the worker, not to the host. | HANG |
| 26 | `crates/core/src/host/mod.rs:207-215` | `loop { match self.child.try_wait() { … } }` | Bounded by a 1-second deadline, not by the wire. | SAFE |
| 27 | `crates/core/src/host/mod.rs:462-464` | `for issue in &mut report.issues { clamp(&mut issue.message); }` | Iterates over finding 13's decoded issues, so at most about 2 M, each on an already-bounded string. | SAFE |
| 28 | `crates/core/src/host/mod.rs:495` | `s.char_indices().nth(MAX_WORKER_CHARS)` | Constant 257 (`MAX_MESSAGE_CHARS` 256 + 1, `evtx_source.rs:39`); walks at most 258 characters whatever the string length. | SAFE |
| 29 | `crates/core/src/host/mod.rs:508` | `for text in fields.into_iter().flatten() {` | Fixed array of 5 fields. | SAFE |
| 30 | `crates/core/src/ipc.rs:101-122` with `crates/core/src/host/mod.rs:366-378` | `r.take(u64::from(len)).read_to_end(&mut body)?;` | Worker sends a 16 MiB length and then nothing, or one byte per minute: the reader thread sends no message, `last_heard` goes stale, and the host kills the worker at the silence timeout. A slow drip inside a frame cannot outlive the timeout, because the timeout measures silence, not progress. | SAFE |
| 31 | `crates/core/src/host/mod.rs:229-232` | `// The reader is not joined: a descendant of a hostile worker may hold the pipe open,` | The comment says a descendant can hold the pipe open. After `child.kill()` (line 224) only the direct child dies, so `read_loop` can stay blocked in `read` with its 256 KiB `BufReader` plus any partial frame (up to 16 MiB) and never reach its next `send`. Every such load leaks one thread and one buffer, and the leak accumulates across sources. **UNSURE:** I did not verify that a descendant of the worker survives the kill on this platform, and I did not check whether anything else reaps the process group. | MEMORY |

## Fix notes (one sentence each, non-SAFE findings only)

- Finding 13: apply `MAX_STORED_ISSUES` on the host after `decode_report`, or reserve issues by a constant cap instead of `count(8)`.
- Finding 16: bound the bytes in flight (a byte budget for the channel) rather than only the message count.
- Finding 17: shrink the string after clamping (`shrink_to_fit`), or rebuild it from the cut prefix.
- Finding 25: add a total wall-clock or byte budget per worker run in addition to the silence timeout.
- Finding 31: start the worker in its own process group and kill the group, or join the reader with a deadline.

## Not verified

- No `cargo` run, so no test was executed and no allocation was measured. The `RecordIssue`
  size in finding 13 is derived from the field layout in `model.rs:179-185`, not printed.
- Finding 16's practical ceiling depends on pipe throughput against the host's drain rate, which
  I did not measure.
- Finding 31 depends on a descendant process surviving `Child::kill`, which I did not test.
- `crates/core/src/host/limits.rs` was read in full: it handles no wire data, so it contributes
  no rows. Its only `unwrap_or` (`limits.rs:76`) is on the host's own configured limit.
- The app side (`crates/app`) was not read; how `RawXmlOk` and error paths are held in the UI
  was not checked.
