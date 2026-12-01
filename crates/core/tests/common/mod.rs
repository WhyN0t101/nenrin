//! Shared helpers for integration tests.
#![allow(dead_code)]

use std::path::PathBuf;

use nenrin_core::evtx_source::{IngestParams, ingest_to_vec};
use nenrin_core::model::{Event, SourceReport};

fn repo_tests_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests")
}

/// Locates a sample: committed fixtures first, then the fetched `tests/samples/`.
/// A missing sample skips locally with a visible message and fails in CI (`CI` is set).
pub fn sample(name: &str) -> Option<PathBuf> {
    let tests = repo_tests_dir();
    for dir in ["fixtures/evtx", "samples"] {
        let path = tests.join(dir).join(name);
        if path.is_file() {
            return Some(path);
        }
    }
    assert!(
        std::env::var_os("CI").is_none(),
        "sample {name} missing in CI; run scripts/fetch-samples.sh"
    );
    eprintln!("SKIPPED: sample {name} not found; run scripts/fetch-samples.sh");
    None
}

pub fn ingest(name: &str) -> Option<(Vec<Event>, SourceReport)> {
    let path = sample(name)?;
    Some(ingest_to_vec(&path, IngestParams::default()).expect("ingest"))
}

pub fn ndjson(events: &[Event]) -> String {
    let mut out = String::new();
    for e in events {
        out.push_str(&serde_json::to_string(e).expect("serialise"));
        out.push('\n');
    }
    out
}

pub mod synth {
    use nenrin_core::model::{Event, EventFlags, Locator, PARSER_VERSION, Provenance, Severity};
    use nenrin_core::time::{Instant, TsPrecision, TsStatus};

    /// Small deterministic xorshift generator.
    pub struct Rng(pub u64);

    impl Rng {
        pub fn next(&mut self) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0
        }

        pub fn below(&mut self, n: u64) -> u64 {
            self.next() % n.max(1)
        }

        pub fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
            &items[self.below(items.len() as u64) as usize]
        }
    }

    pub const CHANNELS: [&str; 3] = ["Security", "System", "Microsoft-Windows-Sysmon/Operational"];
    pub const PROVIDERS: [&str; 4] = ["Auditing", "Kernel", "Sysmon", "Service Control Manager"];
    pub const HOSTS: [&str; 5] = ["WEB-01", "DC-01", "ws-7", "HÔTE-É", "db"];
    pub const WORDS: [&str; 8] = [
        "logon",
        "FAILED",
        "Admin",
        "ünïcode",
        "ÇA",
        "cmd.exe",
        "x",
        "straße",
    ];
    pub const CODES: [u32; 6] = [4624, 4625, 4688, 1, 7036, 0];

    fn maybe<T: Clone>(rng: &mut Rng, items: &[T]) -> Option<T> {
        (rng.below(8) != 0).then(|| rng.pick(items).clone())
    }

    pub fn events(seed: u64, n: usize) -> Vec<Event> {
        let mut rng = Rng(seed | 1);
        (0..n)
            .map(|i| {
                // Few distinct timestamps so ties and range edges are common.
                let (ts, status) = match rng.below(10) {
                    0 => (i64::MIN, TsStatus::Unknown),
                    1 => (i64::MIN, TsStatus::OutOfRange),
                    _ => (rng.below(200) as i64 * 1_000, TsStatus::Ok),
                };
                let message = (0..rng.below(5))
                    .map(|_| *rng.pick(&WORDS))
                    .collect::<Vec<_>>()
                    .join(" ");
                Event {
                    ts: Instant {
                        ts_utc_ns: ts,
                        precision: TsPrecision::Ns100,
                        status,
                    },
                    ts_raw: i as u64,
                    tz_offset_min: Some(0),
                    event_code: maybe(&mut rng, &CODES),
                    provider: maybe(&mut rng, &PROVIDERS.map(String::from)),
                    channel: maybe(&mut rng, &CHANNELS.map(String::from)),
                    host: maybe(&mut rng, &HOSTS.map(String::from)),
                    user: maybe(&mut rng, &["alice".to_string(), "bob".to_string()]),
                    domain: None,
                    level: maybe(&mut rng, &[0_u8, 1, 2, 3, 4, 5, 255]),
                    severity: Severity::Unknown,
                    message,
                    provenance: Provenance {
                        source_id: [0; 16],
                        source_ix: (i % 3) as u16,
                        locator: Locator {
                            chunk_index: 0,
                            event_record_id: i as u64,
                        },
                        ingest_run: 0,
                        parser_version: PARSER_VERSION,
                        flags: EventFlags::default(),
                    },
                }
            })
            .collect()
    }
}
