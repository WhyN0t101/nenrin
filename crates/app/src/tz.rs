//! Display time zone (ADR-027): stored instants stay UTC `i64` ns; only the text changes.
//! The offset comes from an [`OffsetProvider`] so tests use a fixed rule instead of the host zone.

use jiff::{Timestamp, tz::TimeZone};

const NS_PER_SEC: i64 = 1_000_000_000;

/// Which zone the Time column and the time-range fields use.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZoneMode {
    Utc,
    Local,
}

impl ZoneMode {
    /// The other mode.
    pub fn toggled(self) -> Self {
        match self {
            Self::Utc => Self::Local,
            Self::Local => Self::Utc,
        }
    }

    /// Column header and status bar word.
    pub fn label(self) -> &'static str {
        match self {
            Self::Utc => "UTC",
            Self::Local => "Local",
        }
    }
}

/// UTC offset of a display zone at an instant.
pub trait OffsetProvider {
    /// Seconds east of UTC at `utc_secs`.
    fn offset_secs(&self, utc_secs: i64) -> i32;

    /// UTC seconds for wall-clock seconds `local_secs`. In a repeated hour (clocks back) the
    /// earlier instant wins; in a skipped hour (clocks forward) the offset before the gap is used.
    fn utc_from_local(&self, local_secs: i64) -> i64 {
        // A transition moves the offset by hours, so the offsets a day either side bracket it.
        let before = self.offset_secs(local_secs - 86_400);
        let after = self.offset_secs(local_secs + 86_400);
        let valid = |offset: i32| {
            let utc = local_secs - i64::from(offset);
            (self.offset_secs(utc) == offset).then_some(utc)
        };
        match (valid(before), valid(after)) {
            (Some(a), Some(b)) => a.min(b),
            (Some(utc), None) | (None, Some(utc)) => utc,
            (None, None) => local_secs - i64::from(before),
        }
    }
}

/// Plain UTC.
pub struct Utc;

impl OffsetProvider for Utc {
    fn offset_secs(&self, _: i64) -> i32 {
        0
    }
}

/// The host's local zone, DST aware. jiff caches the detected zone for five minutes.
pub struct SystemLocal;

impl OffsetProvider for SystemLocal {
    fn offset_secs(&self, utc_secs: i64) -> i32 {
        // An instant jiff cannot represent, or an undetectable zone, reads as UTC.
        Timestamp::from_second(utc_secs).map_or(0, |at| TimeZone::system().to_offset(at).seconds())
    }
}

/// A constant offset, for tests of display code that must not depend on the host zone.
#[cfg(test)]
pub struct FixedOffset(pub i32);

#[cfg(test)]
impl OffsetProvider for FixedOffset {
    fn offset_secs(&self, _: i64) -> i32 {
        self.0
    }
}

/// The provider for `mode`.
pub fn provider(mode: ZoneMode) -> &'static dyn OffsetProvider {
    match mode {
        ZoneMode::Utc => &Utc,
        ZoneMode::Local => &SystemLocal,
    }
}

/// `ns` shifted to wall-clock nanoseconds of the zone. Saturates at the `i64` limits.
pub fn to_wall_ns(ns: i64, zone: &dyn OffsetProvider) -> i64 {
    let offset = i64::from(zone.offset_secs(ns.div_euclid(NS_PER_SEC)));
    ns.saturating_add(offset * NS_PER_SEC)
}

/// `+02:00` style suffix for the offset in force at `ns`.
pub fn offset_label(ns: i64, zone: &dyn OffsetProvider) -> String {
    let offset = zone.offset_secs(ns.div_euclid(NS_PER_SEC));
    let sign = if offset < 0 { '-' } else { '+' };
    let abs = offset.unsigned_abs();
    format!("{sign}{:02}:{:02}", abs / 3600, abs % 3600 / 60)
}

/// Days since 1970-01-01 of a civil date (Hinnant's algorithm).
fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = i64::from((month + 9) % 12);
    let doy = (153 * mp + 2) / 5 + i64::from(day) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn days_in_month(year: i64, month: u32) -> u32 {
    match month {
        2 if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// Wall-clock nanoseconds since the epoch for `YYYY-MM-DD HH:MM:SS[.fraction]`.
/// The fraction has at most nine digits. `None` for anything else.
pub fn parse_wall_ns(text: &str) -> Option<i64> {
    let text = text.trim();
    let (date, time) = text.split_once([' ', 'T'])?;
    let mut d = date.split('-');
    let (year, month, day) = (d.next()?, d.next()?, d.next()?);
    if d.next().is_some() || year.len() != 4 || month.len() != 2 || day.len() != 2 {
        return None;
    }
    let (year, month, day): (i64, u32, u32) =
        (year.parse().ok()?, month.parse().ok()?, day.parse().ok()?);
    if !(1..=12).contains(&month) || day == 0 || day > days_in_month(year, month) {
        return None;
    }
    let (clock, fraction) = match time.split_once('.') {
        Some((clock, fraction)) => (clock, fraction),
        None => (time, ""),
    };
    let mut t = clock.split(':');
    let (h, m, s) = (t.next()?, t.next()?, t.next()?);
    if t.next().is_some() || [h, m, s].iter().any(|p| p.len() != 2) {
        return None;
    }
    let (h, m, s): (i64, i64, i64) = (h.parse().ok()?, m.parse().ok()?, s.parse().ok()?);
    if h > 23 || m > 59 || s > 59 {
        return None;
    }
    if (time.contains('.') && fraction.is_empty())
        || fraction.len() > 9
        || !fraction.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    let nanos: i64 = if fraction.is_empty() {
        0
    } else {
        format!("{fraction:0<9}").parse().ok()?
    };
    let secs = days_from_civil(year, month, day) * 86_400 + h * 3600 + m * 60 + s;
    secs.checked_mul(NS_PER_SEC)?.checked_add(nanos)
}

/// UTC nanoseconds for a time typed in the display zone, or `None` when the text is invalid.
pub fn parse_in_zone(text: &str, zone: &dyn OffsetProvider) -> Option<i64> {
    let wall = parse_wall_ns(text)?;
    let utc_secs = zone.utc_from_local(wall.div_euclid(NS_PER_SEC));
    utc_secs
        .checked_mul(NS_PER_SEC)?
        .checked_add(wall.rem_euclid(NS_PER_SEC))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// US Eastern rule for 2024: UTC-5, UTC-4 from 2024-03-10 02:00 local (07:00 UTC) to
    /// 2024-11-03 02:00 local (06:00 UTC). Transition dates are from the zone's published rule
    /// (second Sunday of March, first Sunday of November).
    struct Eastern2024;
    const SPRING_UTC: i64 = 1_710_054_000; // 2024-03-10T07:00:00Z
    const AUTUMN_UTC: i64 = 1_730_613_600; // 2024-11-03T06:00:00Z
    impl OffsetProvider for Eastern2024 {
        fn offset_secs(&self, utc_secs: i64) -> i32 {
            if (SPRING_UTC..AUTUMN_UTC).contains(&utc_secs) {
                -4 * 3600
            } else {
                -5 * 3600
            }
        }
    }

    #[test]
    fn the_offset_changes_across_the_spring_transition() {
        // 2024-03-10T06:59:59Z is 01:59:59 EST; one second later it is 03:00:00 EDT.
        let before = (SPRING_UTC - 1) * NS_PER_SEC;
        let after = SPRING_UTC * NS_PER_SEC;
        assert_eq!(offset_label(before, &Eastern2024), "-05:00");
        assert_eq!(offset_label(after, &Eastern2024), "-04:00");
        // 2024-03-10 06:59:59 UTC reads 2024-03-10 01:59:59 wall time.
        assert_eq!(
            to_wall_ns(before, &Eastern2024),
            parse_wall_ns("2024-03-10 01:59:59").expect("valid")
        );
        assert_eq!(
            to_wall_ns(after, &Eastern2024),
            parse_wall_ns("2024-03-10 03:00:00").expect("valid")
        );
    }

    #[test]
    fn local_text_converts_back_to_the_utc_instant_on_both_sides_of_the_transition() {
        // 2024-01-15 12:00:00 EST is 17:00:00Z; 2024-07-15 12:00:00 EDT is 16:00:00Z.
        let jan = parse_in_zone("2024-01-15 12:00:00", &Eastern2024).expect("valid");
        let jul = parse_in_zone("2024-07-15 12:00:00", &Eastern2024).expect("valid");
        assert_eq!(jan, parse_wall_ns("2024-01-15 17:00:00").expect("valid"));
        assert_eq!(jul, parse_wall_ns("2024-07-15 16:00:00").expect("valid"));
    }

    /// Berlin 2024: UTC+2 from 2024-03-31T01:00Z to 2024-10-27T01:00Z, UTC+1 otherwise.
    struct Berlin2024;
    impl OffsetProvider for Berlin2024 {
        fn offset_secs(&self, utc_secs: i64) -> i32 {
            if (1_711_846_800..1_729_990_800).contains(&utc_secs) {
                2 * 3600
            } else {
                3600
            }
        }
    }

    #[test]
    fn typed_time_past_the_i64_limit_after_the_zone_shift_is_rejected_not_wrapped() {
        // Audit 7 F7. i64::MAX ns is 2262-04-11T23:47:16Z. 23:00 wall at UTC-5 is 04:00Z the
        // next day, past the limit; 18:00 wall at UTC-5 is 23:00:00Z, inside it.
        assert_eq!(parse_in_zone("2262-04-11 23:00:00", &Eastern2024), None);
        assert_eq!(
            parse_in_zone("2262-04-11 18:00:00", &Eastern2024),
            Some(9_223_369_200_000_000_000)
        );
    }

    #[test]
    fn a_repeated_hour_east_of_utc_also_resolves_to_the_earlier_instant() {
        // 2024-10-27 02:30 happens twice in Berlin: 00:30Z (CEST) and 01:30Z (CET).
        let ns = parse_in_zone("2024-10-27 02:30:00", &Berlin2024).expect("valid");
        assert_eq!(ns, parse_wall_ns("2024-10-27 00:30:00").expect("valid"));
    }

    #[test]
    fn a_skipped_hour_uses_the_offset_before_the_gap() {
        // 2024-03-10 02:30 does not exist in US Eastern; read with the old offset (UTC-5).
        let ns = parse_in_zone("2024-03-10 02:30:00", &Eastern2024).expect("valid");
        assert_eq!(ns, parse_wall_ns("2024-03-10 07:30:00").expect("valid"));
    }

    #[test]
    fn a_repeated_hour_resolves_to_the_earlier_instant() {
        // 2024-11-03 01:30 happens twice; the first is EDT (05:30Z).
        let ns = parse_in_zone("2024-11-03 01:30:00", &Eastern2024).expect("valid");
        assert_eq!(ns, parse_wall_ns("2024-11-03 05:30:00").expect("valid"));
    }

    #[test]
    fn wall_time_parses_dates_fractions_and_epoch() {
        assert_eq!(parse_wall_ns("1970-01-01 00:00:00"), Some(0));
        assert_eq!(parse_wall_ns("1970-01-01 00:00:01.5"), Some(1_500_000_000));
        // 2024-01-01T00:00:00Z is 1_704_067_200 s after the epoch.
        assert_eq!(
            parse_wall_ns("2024-01-01 00:00:00.1234567"),
            Some(1_704_067_200 * NS_PER_SEC + 123_456_700)
        );
        assert_eq!(parse_wall_ns("1969-12-31 23:59:59"), Some(-NS_PER_SEC));
    }

    #[test]
    fn invalid_wall_time_is_rejected() {
        for bad in [
            "",
            "2024-13-01 00:00:00",
            "2024-02-30 00:00:00",
            "2023-02-29 00:00:00",
            "2024-01-01",
            "2024-01-01 24:00:00",
            "2024-01-01 00:60:00",
            "2024-1-1 00:00:00",
            "2024-01-01 00:00:00.",
            "2024-01-01 00:00:00.1234567891",
            "2024-01-01 00:00:0x",
        ] {
            assert_eq!(parse_wall_ns(bad), None, "{bad:?}");
        }
        assert!(parse_wall_ns("2024-02-29 00:00:00").is_some());
    }

    #[test]
    fn the_system_zone_gives_a_whole_minute_offset_within_a_day() {
        // No host-zone literal: every real zone offset is a whole number of minutes and under 24 h.
        for secs in [0_i64, 1_704_067_200, 1_720_000_000] {
            let offset = SystemLocal.offset_secs(secs);
            assert_eq!(offset % 60, 0, "{offset} s at {secs}");
            assert!(offset.abs() < 24 * 3600, "{offset} s at {secs}");
        }
        // An instant outside jiff's range falls back to UTC instead of failing.
        assert_eq!(SystemLocal.offset_secs(i64::MAX), 0);
    }

    #[test]
    fn utc_is_the_identity() {
        assert_eq!(to_wall_ns(12_345, &Utc), 12_345);
        assert_eq!(offset_label(0, &Utc), "+00:00");
    }

    #[test]
    fn the_wall_shift_saturates_instead_of_wrapping() {
        assert_eq!(
            to_wall_ns(i64::MAX, &Eastern2024),
            i64::MAX - 5 * 3600 * NS_PER_SEC
        );
        struct East;
        impl OffsetProvider for East {
            fn offset_secs(&self, _: i64) -> i32 {
                3600
            }
        }
        assert_eq!(to_wall_ns(i64::MAX, &East), i64::MAX);
    }
}
