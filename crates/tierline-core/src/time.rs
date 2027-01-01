//! UTC timestamps as seconds since the epoch, without a date crate.

/// Seconds in a day.
pub const DAY: i64 = 86_400;

/// The days from 1970-01-01 to a date of the proleptic Gregorian calendar.
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = year - i64::from(month <= 2);
    let era = year.div_euclid(400);
    let yoe = year.rem_euclid(400);
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// The date of a day count since 1970-01-01, as `(year, month, day)`.
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(month <= 2), month, day)
}

/// A field of digits within a range.
fn field(text: &str, low: i64, high: i64) -> Option<i64> {
    if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    text.parse()
        .ok()
        .filter(|value| (low..=high).contains(value))
}

/// Seconds since midnight UTC of the day a `YYYY-MM-DD` date starts.
#[must_use]
pub fn date(text: &str) -> Option<i64> {
    let mut parts = text.split('-');
    let year = field(parts.next()?, 1, 9999)?;
    let month = field(parts.next()?, 1, 12)?;
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let days = match month {
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => 31,
    };
    let day = field(parts.next()?, 1, days)?;
    parts
        .next()
        .is_none()
        .then(|| days_from_civil(year, month, day) * DAY)
}

/// The seconds a `+02:00` style offset is ahead of UTC.
fn offset(text: &str) -> Option<i64> {
    let (hours, minutes) = text.split_once(':')?;
    Some(field(hours, 0, 23)? * 3600 + field(minutes, 0, 59)? * 60)
}

/// The epoch seconds of an ISO 8601 time: `YYYY-MM-DDTHH:MM:SS`, with an optional fraction (dropped) and an
/// optional `Z` or `+HH:MM`; without a zone it is UTC.
#[must_use]
pub fn timestamp(text: &str) -> Option<i64> {
    let (day, rest) = text.split_once(['T', ' '])?;
    let (clock, ahead) = if let Some(clock) = rest.strip_suffix('Z') {
        (clock, 0)
    } else if let Some((clock, zone)) = rest.split_once('+') {
        (clock, offset(zone)?)
    } else if let Some((clock, zone)) = rest.split_once('-') {
        (clock, -offset(zone)?)
    } else {
        (rest, 0)
    };
    let clock = clock.split_once('.').map_or(clock, |(whole, _)| whole);
    let mut parts = clock.split(':');
    let hour = field(parts.next()?, 0, 23)?;
    let minute = field(parts.next()?, 0, 59)?;
    let second = field(parts.next()?, 0, 60)?;
    if parts.next().is_some() {
        return None;
    }
    Some(date(day)? + hour * 3600 + minute * 60 + second - ahead)
}

/// `YYYY-MM-DD` of an epoch second.
#[must_use]
pub fn day_of(seconds: i64) -> String {
    let (year, month, day) = civil_from_days(seconds.div_euclid(DAY));
    format!("{year:04}-{month:02}-{day:02}")
}

/// `YYYY-MM-DDTHH:MM:SSZ` of an epoch second.
#[must_use]
pub fn iso(seconds: i64) -> String {
    let rest = seconds.rem_euclid(DAY);
    format!(
        "{}T{:02}:{:02}:{:02}Z",
        day_of(seconds),
        rest / 3600,
        rest % 3600 / 60,
        rest % 60
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_day_the_month_does_not_have_is_refused() {
        for text in ["2026-02-31", "2025-02-29", "2100-02-29", "2026-04-31"] {
            assert_eq!(date(text), None, "{text}");
        }
        assert!(date("2024-02-29").is_some() && date("2000-02-29").is_some());
    }

    #[test]
    fn times_round_trip() {
        for text in [
            "1970-01-01T00:00:00Z",
            "2000-02-29T23:59:59Z",
            "2030-12-31T12:00:00Z",
        ] {
            assert_eq!(iso(timestamp(text).unwrap()), text);
        }
        assert_eq!(timestamp("1970-01-02T00:00:00Z"), Some(DAY));
    }

    #[test]
    fn zones_and_fractions_are_read() {
        let utc = timestamp("2030-01-01T10:00:00Z");
        assert_eq!(timestamp("2030-01-01T12:00:00+02:00"), utc);
        assert_eq!(timestamp("2030-01-01T08:00:00.250-02:00"), utc);
        assert_eq!(timestamp("2030-01-01 10:00:00"), utc);
    }

    #[test]
    fn other_text_is_no_time() {
        for text in ["", "2030-01-01", "2030-13-01T00:00:00Z", "yesterday"] {
            assert_eq!(timestamp(text), None, "{text}");
        }
    }
}
