//! Deterministic synthetic rows, generated from the row index only.
//! Nothing is stored per row, so 5,000,000 rows cost no memory.

use nenrin_core::model::Severity;

/// Number of rows in the M0 spike table.
pub const ROW_COUNT: usize = 5_000_000;

/// Seed mixed into every row; changing it changes every generated value.
const SEED: u64 = 0x4E45_4E52_494E_0001;

/// 2024-01-01T00:00:00Z as Unix seconds.
const BASE_UNIX_SECS: i64 = 1_704_067_200;

const PROVIDERS: [&str; 6] = [
    "Microsoft-Windows-Security-Auditing",
    "Service Control Manager",
    "Microsoft-Windows-PowerShell",
    "Microsoft-Windows-Eventlog",
    "Microsoft-Windows-Kernel-General",
    "Schannel",
];
const CHANNELS: [&str; 4] = [
    "Security",
    "System",
    "Application",
    "Microsoft-Windows-PowerShell/Operational",
];
const HOSTS: [&str; 8] = [
    "DC01", "DC02", "WS-0142", "WS-0377", "SRV-FILE", "SRV-SQL", "WS-0911", "SRV-WEB",
];
const USERS: [&str; 6] = [
    "NT AUTHORITY\\SYSTEM",
    "CORP\\Administrator",
    "CORP\\svc-backup",
    "CORP\\jdoe",
    "CORP\\asmith",
    "NT AUTHORITY\\NETWORK SERVICE",
];
const EVENT_IDS: [u32; 8] = [4624, 4625, 4634, 4672, 4688, 7036, 1102, 4104];
/// EVTX levels 1 to 5, plus 0 for a missing level.
const LEVELS: [u8; 6] = [4, 4, 4, 3, 2, 5];

/// One table row as the UI shows it, whether it is synthetic or from a loaded store.
pub struct Row {
    pub time: String,
    pub severity: Severity,
    pub event_id: Option<u32>,
    pub provider: String,
    pub channel: String,
    pub computer: String,
    pub user: String,
    pub message: String,
}

/// SplitMix64 finaliser: a fast, well-mixed hash of `x`.
fn mix(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

fn pick<T>(items: &[T], hash: u64) -> &T {
    // The modulo keeps the index below `len`, so `get` cannot miss on non-empty arrays.
    &items[(hash % items.len() as u64) as usize]
}

/// Civil date from days since 1970-01-01 (Hinnant's algorithm).
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

/// Formats Unix seconds plus 100 ns ticks as `YYYY-MM-DD HH:MM:SS.fffffff` (UTC),
/// the 27-character form of the UI plan (section 3.2).
pub fn format_utc(secs: i64, ticks: u32) -> String {
    let (year, month, day) = civil_from_days(secs.div_euclid(86_400));
    let rem = secs.rem_euclid(86_400);
    format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02}:{:02}.{ticks:07}",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    )
}

/// Builds row `ix`. Time grows with the index, so the table reads as a timeline.
pub fn row(ix: usize) -> Row {
    let h = mix(SEED ^ ix as u64);
    let event_id = *pick(&EVENT_IDS, h >> 8);
    let computer = *pick(&HOSTS, h >> 16);
    let user = *pick(&USERS, h >> 24);
    // Row index keeps time strictly increasing; the hash only fills the sub-second part.
    let ticks = (mix(h) % 10_000_000) as u32;
    Row {
        time: format_utc(BASE_UNIX_SECS + ix as i64 * 3, ticks),
        severity: Severity::from_evtx_level(Some(*pick(&LEVELS, h >> 32))),
        event_id: Some(event_id),
        provider: pick(&PROVIDERS, h >> 40).to_string(),
        channel: pick(&CHANNELS, h >> 48).to_string(),
        computer: computer.to_string(),
        user: user.to_string(),
        message: format!("Event {event_id} on {computer} by {user}, record {ix}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_are_deterministic() {
        let (a, b) = (row(1_234_567), row(1_234_567));
        assert_eq!(a.time, b.time);
        assert_eq!(a.message, b.message);
        assert_eq!(a.event_id, b.event_id);
    }

    #[test]
    fn rows_differ_by_index() {
        assert_ne!(row(1).message, row(2).message);
    }

    #[test]
    fn last_row_is_generated() {
        assert!(row(ROW_COUNT - 1).message.contains("4999999"));
    }

    #[test]
    fn time_is_monotonic() {
        assert!(row(10).time < row(11_000).time);
    }

    #[test]
    fn epoch_formats_correctly() {
        assert_eq!(format_utc(0, 0), "1970-01-01 00:00:00.0000000");
        assert_eq!(format_utc(BASE_UNIX_SECS, 5), "2024-01-01 00:00:00.0000005");
        // Leap day.
        assert_eq!(format_utc(1_709_164_800, 0), "2024-02-29 00:00:00.0000000");
    }

    #[test]
    fn time_has_the_width_the_plan_assumes() {
        assert_eq!(row(7).time.len(), 27);
    }
}
