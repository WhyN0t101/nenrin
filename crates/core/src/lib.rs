//! Nenrin core: event model, time, hashing, EVTX parsing, store and filters.
//! Must never depend on GPUI (ADR-002).
// No panic on hostile input: enforced by tool for non-test code.
#![cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::indexing_slicing,
        clippy::panic
    )
)]

pub mod evtx_source;
pub mod export;
pub mod filter;
pub mod group;
pub mod hash;
pub mod histogram;
pub mod host;
pub mod ipc;
pub mod load;
pub mod model;
pub mod pivot;
pub mod raw_xml;
pub mod store;
pub mod time;

/// Crate version, shown in the app and recorded in exports.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
