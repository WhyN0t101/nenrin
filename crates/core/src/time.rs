//! Time conversion to `i64` nanoseconds UTC (ADR-003, ADR-027). No floats anywhere.

use serde::Serialize;

/// Sentinel stored in `ts_utc_ns` when the instant is unknown or out of range.
pub const UNKNOWN_NS: i64 = i64::MIN;

/// 100 ns ticks between 1601-01-01 and 1970-01-01.
pub const FILETIME_UNIX_EPOCH_TICKS: u64 = 116_444_736_000_000_000;
/// Nanoseconds per FILETIME tick.
pub const NS_PER_TICK: i64 = 100;
/// Microseconds between 1601-01-01 and 1970-01-01.
pub const WINDOWS_EPOCH_OFFSET_MICROS: u64 = FILETIME_UNIX_EPOCH_TICKS / 10;

/// Resolution of the source timestamp. Discriminants are the stored `u8` values.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[repr(u8)]
pub enum TsPrecision {
    Ns100 = 0,
    Micros = 1,
    Millis = 2,
    Seconds = 3,
    Minutes = 4,
    Hours = 5,
    Days = 6,
    Unknown = 7,
}

/// Quality of the instant. Discriminants are the stored `u8` values.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[repr(u8)]
pub enum TsStatus {
    Ok = 0,
    OutOfRange = 1,
    AssumedTz = 2,
    AmbiguousTz = 3,
    Unknown = 4,
}

impl TsStatus {
    /// True when `ts_utc_ns` is a usable instant: `Ok`, `AssumedTz` and `AmbiguousTz`.
    /// `Unknown` and `OutOfRange` rows have none, so the store sorts them last and a time
    /// range never matches them.
    pub fn has_instant(self) -> bool {
        !matches!(self, Self::Unknown | Self::OutOfRange)
    }
}

/// A converted instant. `ts_utc_ns` is a real instant when [`TsStatus::has_instant`] holds
/// (`Ok`, `AssumedTz`, `AmbiguousTz`) and [`UNKNOWN_NS`] for `Unknown` and `OutOfRange`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Instant {
    pub ts_utc_ns: i64,
    pub precision: TsPrecision,
    pub status: TsStatus,
}

impl Instant {
    const UNKNOWN: Self = Self {
        ts_utc_ns: UNKNOWN_NS,
        precision: TsPrecision::Unknown,
        status: TsStatus::Unknown,
    };

    fn out_of_range(precision: TsPrecision) -> Self {
        Self {
            ts_utc_ns: UNKNOWN_NS,
            precision,
            status: TsStatus::OutOfRange,
        }
    }

    fn ok(ts_utc_ns: i64, precision: TsPrecision) -> Self {
        Self {
            ts_utc_ns,
            precision,
            status: TsStatus::Ok,
        }
    }
}

/// Converts a FILETIME (100 ns ticks since 1601-01-01 UTC). Zero is the "no time" sentinel
/// and maps to unknown; values outside the `i64` ns range are flagged, never clamped.
pub fn filetime_to_instant(ticks: u64) -> Instant {
    if ticks == 0 {
        return Instant::UNKNOWN;
    }
    let ns = (i128::from(ticks) - i128::from(FILETIME_UNIX_EPOCH_TICKS)) * i128::from(NS_PER_TICK);
    match i64::try_from(ns) {
        // i64::MIN is reserved for the sentinel, so it cannot be a valid instant.
        Ok(ns) if ns != UNKNOWN_NS => Instant::ok(ns, TsPrecision::Ns100),
        _ => Instant::out_of_range(TsPrecision::Ns100),
    }
}

/// Converts microseconds since 1601-01-01 UTC (Chromium). Exact in integer arithmetic.
pub fn windows_micros_to_instant(micros: u64) -> Instant {
    if micros == 0 {
        return Instant::UNKNOWN;
    }
    let ns = (i128::from(micros) - i128::from(WINDOWS_EPOCH_OFFSET_MICROS)) * 1_000;
    match i64::try_from(ns) {
        Ok(ns) if ns != UNKNOWN_NS => Instant::ok(ns, TsPrecision::Micros),
        _ => Instant::out_of_range(TsPrecision::Micros),
    }
}

/// Inverse of [`filetime_to_instant`] for instants with `Ok` status; `None` otherwise.
pub fn instant_to_filetime(instant: &Instant) -> Option<u64> {
    if instant.status != TsStatus::Ok {
        return None;
    }
    let ticks = i128::from(instant.ts_utc_ns).div_euclid(i128::from(NS_PER_TICK))
        + i128::from(FILETIME_UNIX_EPOCH_TICKS);
    u64::try_from(ticks).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn zero_is_unknown() {
        let i = filetime_to_instant(0);
        assert_eq!(i.status, TsStatus::Unknown);
        assert_eq!(i.ts_utc_ns, UNKNOWN_NS);
    }

    #[test]
    fn unix_epoch_is_zero_ns() {
        let i = filetime_to_instant(FILETIME_UNIX_EPOCH_TICKS);
        assert_eq!(i, Instant::ok(0, TsPrecision::Ns100));
    }

    #[test]
    fn one_tick_is_100_ns() {
        let i = filetime_to_instant(FILETIME_UNIX_EPOCH_TICKS + 1);
        assert_eq!(i.ts_utc_ns, 100);
    }

    #[test]
    fn pre_1677_is_flagged_not_clamped() {
        let i = filetime_to_instant(1);
        assert_eq!(i.status, TsStatus::OutOfRange);
        assert_eq!(i.ts_utc_ns, UNKNOWN_NS);
    }

    #[test]
    fn max_filetime_is_out_of_range() {
        assert_eq!(filetime_to_instant(u64::MAX).status, TsStatus::OutOfRange);
    }

    #[test]
    fn upper_bound_is_exact() {
        // Largest tick count whose ns value still fits in i64.
        let max_ticks = FILETIME_UNIX_EPOCH_TICKS + (i64::MAX / NS_PER_TICK) as u64;
        let ok = filetime_to_instant(max_ticks);
        assert_eq!(ok.status, TsStatus::Ok);
        assert_eq!(ok.ts_utc_ns, (i64::MAX / NS_PER_TICK) * NS_PER_TICK);
        assert_eq!(
            filetime_to_instant(max_ticks + 1).status,
            TsStatus::OutOfRange
        );
    }

    #[test]
    fn chromium_1_34e16_micros_is_exact() {
        // 13_400_000_000_000_000 µs since 1601 exceeds 2^53; f64 would lose it.
        let i = windows_micros_to_instant(13_400_000_000_000_000);
        let expected_unix_s = 13_400_000_000_i64 - 11_644_473_600;
        assert_eq!(i.ts_utc_ns, expected_unix_s * 1_000_000_000);
        assert_eq!(i.precision, TsPrecision::Micros);
        assert_eq!(i.status, TsStatus::Ok);
    }

    #[test]
    fn micros_and_ticks_agree() {
        let micros = 13_400_000_000_123_456_u64;
        assert_eq!(
            windows_micros_to_instant(micros).ts_utc_ns,
            filetime_to_instant(micros * 10).ts_utc_ns
        );
    }

    proptest! {
        #[test]
        fn filetime_never_panics(ticks in any::<u64>()) {
            let i = filetime_to_instant(ticks);
            if i.status != TsStatus::Ok {
                prop_assert_eq!(i.ts_utc_ns, UNKNOWN_NS);
            }
        }

        #[test]
        fn micros_never_panics(micros in any::<u64>()) {
            let _ = windows_micros_to_instant(micros);
        }

        #[test]
        fn filetime_round_trips(ticks in 1_u64..=u64::MAX) {
            let i = filetime_to_instant(ticks);
            if i.status == TsStatus::Ok {
                prop_assert_eq!(instant_to_filetime(&i), Some(ticks));
            } else {
                prop_assert_eq!(instant_to_filetime(&i), None);
            }
        }
    }
}
