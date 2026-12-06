//! `nenrin-parser`: the worker of ADR-009. Reads one request on stdin, answers on stdout, and
//! exits. All parsing of untrusted bytes happens here, never in the UI process.
//!
//! stdout carries only protocol frames; nothing else may print to it.

use std::io::{self, BufReader, BufWriter, Read, Write};
use std::path::Path;
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use nenrin_core::VERSION;
use nenrin_core::evtx_source::{IngestParams, IngestTick, SourceError, ingest_guarded};
use nenrin_core::hash::EvidenceGuard;
use nenrin_core::host::limits;
use nenrin_core::ipc::{
    IpcError, Request, Response, SourceCheck, read_header, read_request, write_event, write_header,
    write_response,
};
use nenrin_core::model::PARSER_VERSION;
use nenrin_core::raw_xml::{raw_xml, raw_xml_verified};

/// Exit status when the host's pipes fail or the request cannot be read.
const EXIT_PROTOCOL: u8 = 2;
/// Exit status when the memory cap cannot be applied.
const EXIT_LIMIT: u8 = 3;

fn main() -> ExitCode {
    // The host always passes the cap; a worker that cannot tell what it is would run uncapped.
    let Some(bytes) = memory_limit_arg(std::env::args()) else {
        return ExitCode::from(EXIT_LIMIT);
    };
    if limits::apply_self(bytes).is_err() {
        return ExitCode::from(EXIT_LIMIT);
    }
    match serve(io::stdin(), io::stdout().lock()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) => ExitCode::from(EXIT_PROTOCOL),
    }
}

fn memory_limit_arg(args: impl Iterator<Item = String>) -> Option<u64> {
    args.into_iter()
        .find_map(|a| a.strip_prefix("--memory-limit=").map(str::to_owned))
        .and_then(|v| v.parse().ok())
}

fn serve(stdin: impl Read + Send + 'static, stdout: impl Write) -> Result<(), IpcError> {
    let mut input = BufReader::new(stdin);
    let mut out = BufWriter::with_capacity(1 << 18, stdout);
    write_header(&mut out)?;
    write_response(
        &mut out,
        &Response::Hello {
            parser_version: PARSER_VERSION,
            worker_version: VERSION.to_owned(),
        },
    )?;
    out.flush()?;
    read_header(&mut input)?;
    let request = read_request(&mut input)?;
    let cancel = Arc::new(AtomicBool::new(false));
    watch_stdin(input, &cancel);
    match request {
        Request::ParseSource { path, params } => parse(&path, params, &cancel, &mut out)?,
        Request::RawXml {
            path,
            locator,
            recorded,
            check,
        } => {
            let result = match check {
                SourceCheck::SizeAndMtime => raw_xml(&path, &locator, &recorded),
                SourceCheck::Sha256 => raw_xml_verified(&path, &locator, &recorded),
            };
            write_response(
                &mut out,
                &match result {
                    Ok(xml) => Response::RawXmlOk(xml),
                    Err(e) => Response::RawXmlFailed(e),
                },
            )?;
        }
        Request::Cancel => {}
    }
    out.flush()?;
    Ok(())
}

/// Reads the rest of stdin on a thread. `Cancel` stops the parse; the host closing the pipe
/// (it exited or was killed) ends this process at once, so no worker outlives its host.
fn watch_stdin(mut input: BufReader<impl Read + Send + 'static>, cancel: &Arc<AtomicBool>) {
    let cancel = Arc::clone(cancel);
    std::thread::spawn(move || {
        loop {
            match read_request(&mut input) {
                Ok(Request::Cancel) => cancel.store(true, Ordering::Relaxed),
                Ok(_) => {}
                Err(_) => std::process::exit(0),
            }
        }
    });
}

fn parse(
    path: &Path,
    params: IngestParams,
    cancel: &AtomicBool,
    out: &mut BufWriter<impl Write>,
) -> Result<(), IpcError> {
    let guard = match EvidenceGuard::begin(path) {
        Ok(guard) => guard,
        Err(e) => {
            return write_response(out, &Response::SourceFailed(SourceError::Hash(e)));
        }
    };
    write_response(out, &Response::Started(guard.before().clone()))?;
    out.flush()?;
    // The sink and tick cannot return an error: the first write error is parked and stops
    // the ingest at the next chunk.
    let failed: std::cell::RefCell<Option<IpcError>> = std::cell::RefCell::new(None);
    let out = std::cell::RefCell::new(out);
    let result = ingest_guarded(
        guard,
        path,
        params,
        |event| {
            if failed.borrow().is_some() {
                return;
            }
            if let Err(e) = write_event(&mut **out.borrow_mut(), &event) {
                *failed.borrow_mut() = Some(e);
            }
        },
        |tick: IngestTick| {
            if cancel.load(Ordering::Relaxed) || failed.borrow().is_some() {
                return false;
            }
            let mut out = out.borrow_mut();
            let sent = write_response(&mut **out, &Response::Progress(tick));
            let flushed = sent.and_then(|()| out.flush().map_err(IpcError::from));
            match flushed {
                Ok(()) => true,
                Err(e) => {
                    *failed.borrow_mut() = Some(e);
                    false
                }
            }
        },
    );
    if let Some(e) = failed.into_inner() {
        return Err(e);
    }
    let response = match result {
        Ok((report, fingerprint)) => Response::Done {
            report: Box::new(report),
            fingerprint,
        },
        Err(e) => Response::SourceFailed(e),
    };
    write_response(&mut **out.borrow_mut(), &response)
}

#[cfg(test)]
mod tests {
    use super::memory_limit_arg;

    fn args(list: &[&str]) -> impl Iterator<Item = String> {
        list.iter()
            .map(|a| (*a).to_owned())
            .collect::<Vec<_>>()
            .into_iter()
    }

    #[test]
    fn the_cap_is_read_only_from_a_well_formed_argument() {
        assert_eq!(
            memory_limit_arg(args(&["nenrin-parser", "--memory-limit=2097152"])),
            Some(2_097_152)
        );
        assert_eq!(memory_limit_arg(args(&["nenrin-parser"])), None);
        assert_eq!(memory_limit_arg(args(&["x", "--memory-limit="])), None);
        assert_eq!(memory_limit_arg(args(&["x", "--memory-limit=2GiB"])), None);
        assert_eq!(memory_limit_arg(args(&["x", "--memory-limit=-1"])), None);
    }
}
