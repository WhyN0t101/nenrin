//! Nenrin core: event model, time, hashing, EVTX parsing, store and filters.
//! Must never depend on GPUI (ADR-002).

pub mod evtx_source;
pub mod hash;
pub mod model;
pub mod time;

/// Crate version, shown in the app and recorded in exports.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[cfg(test)]
mod tests {
    use super::VERSION;

    #[test]
    fn version_is_set() {
        assert!(!VERSION.is_empty());
    }
}
