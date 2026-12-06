//! Export of the filtered rows: CSV safety (ADR-018), time honesty (ADR-027), the manifest and
//! the file-system rules. Expected values are literals from the brief and the ADRs.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, UNIX_EPOCH};

use nenrin_core::export::{
    ExportError, ExportRequest, ExportSource, Format, csv_cell, export, manifest_path,
};
use nenrin_core::filter::{Filter, SortDir};
use nenrin_core::hash::Fingerprint;
use nenrin_core::model::{
    Event, EventFlags, IssueCode, Locator, PARSER_VERSION, Provenance, Severity, SourceReport,
    SourceStatus,
};
use nenrin_core::store::{Store, StoreBuilder};
use nenrin_core::time::{Instant, TsPrecision, TsStatus};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

const SRC: &str = "/evidence/a.evtx";

fn event(i: u64, ts: i64, status: TsStatus, ts_raw: u64, message: &str) -> Event {
    Event {
        ts: Instant {
            ts_utc_ns: ts,
            precision: TsPrecision::Ns100,
            status,
        },
        ts_raw,
        tz_offset_min: Some(0),
        event_code: None,
        provider: None,
        channel: None,
        host: None,
        user: None,
        domain: None,
        level: None,
        severity: Severity::Unknown,
        message: message.to_owned(),
        provenance: Provenance {
            source_id: [0; 16],
            source_ix: 0,
            locator: Locator {
                chunk_index: 0,
                event_record_id: 10 + i,
            },
            ingest_run: 0,
            parser_version: PARSER_VERSION,
            flags: EventFlags::default(),
        },
    }
}

fn store_of(events: &[Event]) -> Store {
    let mut builder = StoreBuilder::new();
    for e in events {
        builder.push(e).expect("push");
    }
    builder.build()
}

/// Five rows: three dated (out of file order), one unknown time, one out of range.
fn five_rows() -> Store {
    let mut full = event(
        0,
        1_577_934_245_123_456_789,
        TsStatus::Ok,
        100,
        "hello, \"world\"",
    );
    full.event_code = Some(4624);
    full.provider = Some("Prov".into());
    full.channel = Some("Security".into());
    full.host = Some("WS".into());
    full.user = Some("alice".into());
    full.level = Some(4);
    store_of(&[
        full,
        event(1, i64::MIN, TsStatus::Unknown, 77, "ünï ✓"),
        event(
            2,
            i64::MIN,
            TsStatus::OutOfRange,
            300_000_000_000_000_000,
            "-1+1",
        ),
        event(3, -500_000_000, TsStatus::Ok, 5, "line1\nline2\u{7}x"),
        event(4, 4_107_542_400_000_000_000, TsStatus::Ok, 9, "@x"),
    ])
}

fn report_with(status: SourceStatus, records_ok: u64, issues: &[(IssueCode, u64)]) -> SourceReport {
    SourceReport {
        source_id: [0; 16],
        source_bytes: 0,
        records_ok,
        records_skipped: 0,
        chunks_ok: 0,
        chunks_skipped: 0,
        chunks_empty: 0,
        issues: Vec::new(),
        issue_counts: issues.iter().copied().collect(),
        status,
    }
}

fn complete() -> &'static SourceReport {
    static R: std::sync::OnceLock<SourceReport> = std::sync::OnceLock::new();
    R.get_or_init(|| report_with(SourceStatus::Complete, 5, &[]))
}

fn fingerprint() -> Fingerprint {
    Fingerprint {
        size: 4096,
        mtime: Some(UNIX_EPOCH + Duration::from_secs(1_577_934_245)),
        sha256: [0xab; 32],
    }
}

struct Run {
    dir: tempfile::TempDir,
    out: PathBuf,
}

fn export_to_temp(
    store: &Store,
    filter: &Filter,
    dir: SortDir,
    format: Format,
    name: &str,
) -> (Run, nenrin_core::export::ExportOutcome) {
    let tmp = tempfile::tempdir().expect("tempdir");
    let out = tmp.path().join(name);
    let result = store.filter(filter);
    let fp = fingerprint();
    let sources = [ExportSource {
        path: Path::new(SRC),
        fingerprint: &fp,
        report: complete(),
    }];
    let outcome = export(
        &ExportRequest {
            store,
            result: &result,
            filter,
            dir,
            zone: "Europe/Lisbon",
            sources: &sources,
            format,
            output: &out,
            overwrite: false,
        },
        &AtomicBool::new(false),
        &|_, _| {},
    )
    .expect("export");
    (Run { dir: tmp, out }, outcome)
}

#[test]
fn every_formula_prefix_is_neutralised() {
    for (raw, want) in [
        ("=1+1", "'=1+1"),
        ("+1", "'+1"),
        ("-1", "'-1"),
        ("@SUM(A1)", "'@SUM(A1)"),
        ("\t=1", "'=1"),
        ("\r=1", "'=1"),
        ("\u{1}=1", "'=1"),
        ("safe=1", "safe=1"),
    ] {
        assert_eq!(csv_cell(raw), want, "{raw:?}");
    }
}

#[test]
fn csv_quoting_and_control_characters_follow_rfc_4180_and_adr_018() {
    assert_eq!(csv_cell("say \"hi\""), "\"say \"\"hi\"\"\"");
    assert_eq!(csv_cell("a,b"), "\"a,b\"");
    assert_eq!(csv_cell("l1\nl2"), "\"l1\nl2\"");
    assert_eq!(csv_cell("a\u{0}b\u{7}c\u{7f}d"), "abcd");
    assert_eq!(csv_cell("héllo ✓ 日本"), "héllo ✓ 日本");
}

#[test]
fn csv_rows_follow_the_sort_and_never_invent_a_time() {
    let store = five_rows();
    let (run, outcome) = export_to_temp(
        &store,
        &Filter::default(),
        SortDir::Asc,
        Format::Csv,
        "e.csv",
    );
    let text = std::fs::read_to_string(&run.out).expect("read");
    let want = "timestamp_utc,time_status,raw_timestamp,level,event_id,channel,provider,computer,user,message,source_file,record_id\n\
1969-12-31T23:59:59.500000000Z,ok,,,,,,,,\"line1\nline2x\",/evidence/a.evtx,13\n\
2020-01-02T03:04:05.123456789Z,ok,,information,4624,Security,Prov,WS,alice,\"hello, \"\"world\"\"\",/evidence/a.evtx,10\n\
2100-03-01T00:00:00.000000000Z,ok,,,,,,,,'@x,/evidence/a.evtx,14\n\
,unknown,77,,,,,,,ünï ✓,/evidence/a.evtx,11\n\
,out_of_range,300000000000000000,,,,,,,'-1+1,/evidence/a.evtx,12\n";
    assert_eq!(text, want);
    assert_eq!(outcome.rows, 5);

    let (run, _) = export_to_temp(
        &store,
        &Filter::default(),
        SortDir::Desc,
        Format::Csv,
        "d.csv",
    );
    let text = std::fs::read_to_string(&run.out).expect("read");
    let order: Vec<&str> = text
        .lines()
        .filter(|l| {
            l.starts_with("2100")
                || l.starts_with("2020")
                || l.starts_with("1969")
                || l.starts_with(',')
        })
        .map(|l| l.split(',').next().unwrap_or(""))
        .collect();
    // Descending reverses the dated rows; rows without a time stay last.
    assert_eq!(
        order,
        [
            "2100-03-01T00:00:00.000000000Z",
            "2020-01-02T03:04:05.123456789Z",
            "1969-12-31T23:59:59.500000000Z",
            "",
            ""
        ]
    );
}

#[test]
fn jsonl_keeps_raw_values_and_nulls() {
    let store = five_rows();
    let (run, _) = export_to_temp(
        &store,
        &Filter::default(),
        SortDir::Asc,
        Format::Jsonl,
        "e.jsonl",
    );
    let lines: Vec<Value> = std::fs::read_to_string(&run.out)
        .expect("read")
        .lines()
        .map(|l| serde_json::from_str(l).expect("json line"))
        .collect();
    assert_eq!(lines.len(), 5);
    assert_eq!(
        lines[1],
        json!({
            "timestamp_utc": "2020-01-02T03:04:05.123456789Z",
            "time_status": "ok",
            "raw_timestamp": null,
            "level": "information",
            "event_id": 4624,
            "channel": "Security",
            "provider": "Prov",
            "computer": "WS",
            "user": "alice",
            "message": "hello, \"world\"",
            "source_file": SRC,
            "record_id": 10
        })
    );
    assert_eq!(lines[0]["message"], "line1\nline2\u{7}x");
    assert_eq!(lines[2]["message"], "@x");
    assert_eq!(lines[3]["timestamp_utc"], Value::Null);
    assert_eq!(lines[3]["time_status"], "unknown");
    assert_eq!(lines[3]["raw_timestamp"], "77");
    assert_eq!(lines[4]["time_status"], "out_of_range");
}

#[test]
fn an_empty_result_is_a_header_and_a_manifest_with_zero_rows() {
    let store = five_rows();
    let filter = Filter {
        channels: vec!["Nowhere".into()],
        ..Filter::default()
    };
    let (run, outcome) = export_to_temp(&store, &filter, SortDir::Asc, Format::Csv, "none.csv");
    let text = std::fs::read_to_string(&run.out).expect("read");
    assert_eq!(text.lines().count(), 1);
    let manifest: Value =
        serde_json::from_str(&std::fs::read_to_string(&outcome.manifest).expect("manifest"))
            .expect("json");
    assert_eq!(manifest["row_count"], 0);
}

#[test]
fn the_manifest_records_the_export_and_its_hash_matches_the_file() {
    let store = five_rows();
    let filter = Filter {
        time_range: Some((-1_000_000_000, 4_107_542_400_000_000_000)),
        event_codes: vec![4624],
        text: Some("world".into()),
        ..Filter::default()
    };
    let (run, outcome) = export_to_temp(&store, &filter, SortDir::Desc, Format::Csv, "m.csv");
    assert_eq!(outcome.manifest, run.dir.path().join("m.csv.manifest.json"));
    assert_eq!(manifest_path(&run.out), outcome.manifest);

    let bytes = std::fs::read(&run.out).expect("read");
    let independent: String = Sha256::digest(&bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let manifest: Value =
        serde_json::from_str(&std::fs::read_to_string(&outcome.manifest).expect("manifest"))
            .expect("json");
    assert_eq!(manifest["output"]["sha256"], independent);
    assert_eq!(manifest["output"]["file"], "m.csv");
    // One data row: the line count minus the header, since no cell holds a newline here.
    let data_rows = String::from_utf8(bytes).expect("utf8").lines().count() - 1;
    assert_eq!(manifest["row_count"], data_rows);
    assert_eq!(manifest["row_count"], 1);
    assert_eq!(manifest["sort"], "descending");
    assert_eq!(manifest["display_zone"], "Europe/Lisbon");
    assert_eq!(manifest["format"], "csv");
    assert_eq!(manifest["tool"]["name"], "nenrin");
    assert_eq!(manifest["parser"]["parser_version"], PARSER_VERSION);
    assert_eq!(
        manifest["sources"][0],
        json!({
            "index": 0,
            "path": SRC,
            "size": 4096,
            "mtime_utc": "2020-01-02T03:04:05Z",
            "sha256": "ab".repeat(32),
            "status": "complete",
            "records_ok": 5,
            "records_skipped": 0,
            "issue_counts": {}
        })
    );
    assert_eq!(
        manifest["filter"],
        json!([
            {"field": "time_range", "values": ["1969-12-31T23:59:59.000000000Z", "2100-03-01T00:00:00.000000000Z"]},
            {"field": "event_id", "values": [4624]},
            {"field": "message_contains", "values": ["world"]}
        ])
    );
    assert!(
        manifest["exported_at_utc"]
            .as_str()
            .is_some_and(|t| t.ends_with('Z'))
    );
}

#[test]
fn an_output_that_is_an_input_is_refused_and_the_input_is_untouched() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let evidence = tmp.path().join("a.evtx");
    std::fs::write(&evidence, b"evidence bytes").expect("write");
    let store = five_rows();
    let result = store.filter(&Filter::default());
    let fp = fingerprint();
    let sources = [ExportSource {
        path: &evidence,
        fingerprint: &fp,
        report: complete(),
    }];
    let err = export(
        &ExportRequest {
            store: &store,
            result: &result,
            filter: &Filter::default(),
            dir: SortDir::Asc,
            zone: "UTC",
            sources: &sources,
            format: Format::Csv,
            output: &evidence,
            overwrite: true,
        },
        &AtomicBool::new(false),
        &|_, _| {},
    )
    .expect_err("must refuse");
    assert!(matches!(err, ExportError::OutputIsInput(_)));
    assert_eq!(std::fs::read(&evidence).expect("read"), b"evidence bytes");
    assert_eq!(std::fs::read_dir(tmp.path()).expect("dir").count(), 1);
}

#[test]
fn an_existing_output_is_kept_unless_overwrite_is_given() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let out = tmp.path().join("e.csv");
    std::fs::write(&out, b"old").expect("write");
    let store = five_rows();
    let result = store.filter(&Filter::default());
    let fp = fingerprint();
    let sources = [ExportSource {
        path: Path::new(SRC),
        fingerprint: &fp,
        report: complete(),
    }];
    let go = |overwrite| {
        export(
            &ExportRequest {
                store: &store,
                result: &result,
                filter: &Filter::default(),
                dir: SortDir::Asc,
                zone: "UTC",
                sources: &sources,
                format: Format::Csv,
                output: &out,
                overwrite,
            },
            &AtomicBool::new(false),
            &|_, _| {},
        )
    };
    assert!(matches!(go(false), Err(ExportError::Exists(_))));
    assert_eq!(std::fs::read(&out).expect("read"), b"old");
    go(true).expect("overwrite");
    assert!(
        std::fs::read_to_string(&out)
            .expect("read")
            .starts_with("timestamp_utc,")
    );
}

#[test]
fn a_cancelled_export_leaves_no_file_at_all() {
    let events: Vec<Event> = (0..10_000)
        .map(|i| event(i, i as i64, TsStatus::Ok, i, "x"))
        .collect();
    let store = store_of(&events);
    let result = store.filter(&Filter::default());
    let fp = fingerprint();
    let sources = [ExportSource {
        path: Path::new(SRC),
        fingerprint: &fp,
        report: complete(),
    }];
    let tmp = tempfile::tempdir().expect("tempdir");
    let out = tmp.path().join("c.csv");
    let cancel = AtomicBool::new(false);
    let err = export(
        &ExportRequest {
            store: &store,
            result: &result,
            filter: &Filter::default(),
            dir: SortDir::Asc,
            zone: "UTC",
            sources: &sources,
            format: Format::Csv,
            output: &out,
            overwrite: false,
        },
        &cancel,
        // Cancel once the first block of rows is done, so the file exists half written.
        &|done, _| {
            if done >= 4096 {
                cancel.store(true, Ordering::Relaxed);
            }
        },
    )
    .expect_err("cancelled");
    assert!(matches!(err, ExportError::Cancelled));
    assert_eq!(std::fs::read_dir(tmp.path()).expect("dir").count(), 0);
}

#[test]
fn a_failed_write_leaves_no_file() {
    let store = five_rows();
    let result = store.filter(&Filter::default());
    let fp = fingerprint();
    let sources = [ExportSource {
        path: Path::new(SRC),
        fingerprint: &fp,
        report: complete(),
    }];
    let tmp = tempfile::tempdir().expect("tempdir");
    // The folder of the output does not exist.
    let out = tmp.path().join("missing").join("e.csv");
    let err = export(
        &ExportRequest {
            store: &store,
            result: &result,
            filter: &Filter::default(),
            dir: SortDir::Asc,
            zone: "UTC",
            sources: &sources,
            format: Format::Csv,
            output: &out,
            overwrite: false,
        },
        &AtomicBool::new(false),
        &|_, _| {},
    )
    .expect_err("io error");
    assert!(matches!(err, ExportError::Io { .. }));
    assert_eq!(std::fs::read_dir(tmp.path()).expect("dir").count(), 0);
}

#[test]
fn a_manifest_that_would_replace_an_input_is_refused() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let out = tmp.path().join("e.csv");
    let evidence = manifest_path(&out);
    std::fs::write(&evidence, b"evidence bytes").expect("write");
    let store = five_rows();
    let result = store.filter(&Filter::default());
    let fp = fingerprint();
    let sources = [ExportSource {
        path: &evidence,
        fingerprint: &fp,
        report: complete(),
    }];
    let err = export(
        &ExportRequest {
            store: &store,
            result: &result,
            filter: &Filter::default(),
            dir: SortDir::Asc,
            zone: "UTC",
            sources: &sources,
            format: Format::Csv,
            output: &out,
            overwrite: true,
        },
        &AtomicBool::new(false),
        &|_, _| {},
    )
    .expect_err("must refuse");
    assert!(matches!(err, ExportError::OutputIsInput(_)));
    assert_eq!(std::fs::read(&evidence).expect("read"), b"evidence bytes");
    assert!(!out.exists());
}

/// Runs an export of five rows to `out`; `progress` runs while the export is under way.
fn export_five(
    out: &Path,
    overwrite: bool,
    progress: &dyn Fn(u64, u64),
) -> Result<nenrin_core::export::ExportOutcome, ExportError> {
    let store = five_rows();
    let result = store.filter(&Filter::default());
    let fp = fingerprint();
    let sources = [ExportSource {
        path: Path::new(SRC),
        fingerprint: &fp,
        report: complete(),
    }];
    export(
        &ExportRequest {
            store: &store,
            result: &result,
            filter: &Filter::default(),
            dir: SortDir::Asc,
            zone: "UTC",
            sources: &sources,
            format: Format::Csv,
            output: out,
            overwrite,
        },
        &AtomicBool::new(false),
        progress,
    )
}

#[test]
fn a_file_that_appears_while_the_export_runs_is_not_replaced() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let out = tmp.path().join("e.csv");
    let manifest = manifest_path(&out);
    // The user saves a file with this name after the export started.
    let appear = |_: u64, _: u64| {
        if !out.exists() {
            std::fs::write(&out, b"saved meanwhile").expect("write");
        }
    };
    assert!(matches!(
        export_five(&out, false, &appear),
        Err(ExportError::Exists(_))
    ));
    assert_eq!(std::fs::read(&out).expect("read"), b"saved meanwhile");
    assert!(!manifest.exists(), "no manifest for an export that failed");
    // The same for a manifest that appears: the output must not be left behind either.
    std::fs::remove_file(&out).expect("remove");
    let appear_manifest = |_: u64, _: u64| {
        if !manifest.exists() {
            std::fs::write(&manifest, b"saved meanwhile").expect("write");
        }
    };
    assert!(matches!(
        export_five(&out, false, &appear_manifest),
        Err(ExportError::Exists(_))
    ));
    assert_eq!(std::fs::read(&manifest).expect("read"), b"saved meanwhile");
    assert!(!out.exists(), "no output for an export that failed");
    let names: Vec<_> = std::fs::read_dir(tmp.path())
        .expect("dir")
        .map(|e| e.expect("entry").file_name())
        .collect();
    assert_eq!(names.len(), 1, "no temporary file left: {names:?}");
}

#[test]
fn a_temporary_name_that_is_taken_is_never_written_into() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let out = tmp.path().join("e.csv");
    // The temporary name is `.<name>.<pid>.tmp` beside the output.
    let taken = tmp
        .path()
        .join(format!(".e.csv.{}.tmp", std::process::id()));
    std::fs::write(&taken, b"someone else's file").expect("write");
    assert!(matches!(
        export_five(&out, false, &|_, _| {}),
        Err(ExportError::Io { .. })
    ));
    assert_eq!(std::fs::read(&taken).expect("read"), b"someone else's file");
    assert!(!out.exists());
}

#[test]
fn bidirectional_controls_are_stripped_from_csv_cells_only() {
    // U+200E, U+200F, U+202A..U+202E and U+2066..U+2069 are removed; their neighbours stay.
    for c in [
        '\u{200E}', '\u{200F}', '\u{202A}', '\u{202B}', '\u{202C}', '\u{202D}', '\u{202E}',
        '\u{2066}', '\u{2067}', '\u{2068}', '\u{2069}',
    ] {
        assert_eq!(csv_cell(&format!("a{c}b")), "ab", "U+{:04X}", u32::from(c));
    }
    // The next code points on both sides of the ranges are not bidirectional controls.
    for c in [
        '\u{200D}', '\u{2010}', '\u{2029}', '\u{202F}', '\u{2065}', '\u{206A}',
    ] {
        assert_eq!(
            csv_cell(&format!("a{c}b")),
            format!("a{c}b"),
            "U+{:04X}",
            u32::from(c)
        );
    }
    // A control in front of a formula start does not hide it.
    assert_eq!(csv_cell("\u{202E}=1"), "'=1");
    // JSONL keeps the raw value.
    let store = {
        let mut b = StoreBuilder::new();
        b.push(&event(0, 0, TsStatus::Ok, 0, "x\u{202E}y"))
            .expect("push");
        b.build()
    };
    let (run, _) = export_to_temp(
        &store,
        &Filter::default(),
        SortDir::Asc,
        Format::Jsonl,
        "b.jsonl",
    );
    let line: Value = serde_json::from_str(std::fs::read_to_string(&run.out).expect("read").trim())
        .expect("json");
    assert_eq!(line["message"], "x\u{202E}y");
}

#[test]
fn the_manifest_shows_which_source_is_partial_and_why() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let out = tmp.path().join("p.csv");
    let store = five_rows();
    let result = store.filter(&Filter::default());
    let fp = fingerprint();
    let partial = report_with(
        SourceStatus::Partial,
        3,
        &[(IssueCode::WorkerCrashed, 1), (IssueCode::ChunkInvalid, 2)],
    );
    let sources = [
        ExportSource {
            path: Path::new(SRC),
            fingerprint: &fp,
            report: &partial,
        },
        ExportSource {
            path: Path::new("/evidence/b.evtx"),
            fingerprint: &fp,
            report: complete(),
        },
    ];
    let outcome = export(
        &ExportRequest {
            store: &store,
            result: &result,
            filter: &Filter::default(),
            dir: SortDir::Asc,
            zone: "UTC",
            sources: &sources,
            format: Format::Csv,
            output: &out,
            overwrite: false,
        },
        &AtomicBool::new(false),
        &|_, _| {},
    )
    .expect("export");
    let manifest: Value =
        serde_json::from_str(&std::fs::read_to_string(&outcome.manifest).expect("manifest"))
            .expect("json");
    let first = &manifest["sources"][0];
    assert_eq!(first["status"], "partial");
    assert_eq!(first["records_ok"], 3);
    assert_eq!(first["records_skipped"], 0);
    assert_eq!(
        first["issue_counts"],
        json!({"ChunkInvalid": 2, "WorkerCrashed": 1})
    );
    let second = &manifest["sources"][1];
    assert_eq!(second["status"], "complete");
    assert_eq!(second["issue_counts"], json!({}));
}
