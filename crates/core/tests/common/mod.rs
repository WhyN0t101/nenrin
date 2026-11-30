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
