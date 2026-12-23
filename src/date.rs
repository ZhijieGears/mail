//! Dates as RFC 5322, 3.3 and 4.3 has them, and as programs write them that do not know it.

use jiff::civil;
use jiff::tz::{Offset, TimeZone};

use crate::checked::uncomment;

const MONTHS: [&str; 12] = [
    "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
];

/// The hours of the names RFC 5322 knows. All others mean nothing by it, and are taken for UTC.
const ZONES: [(&str, i32); 11] = [
    ("EST", -5),
    ("EDT", -4),
    ("CST", -6),
    ("CDT", -5),
    ("MST", -7),
    ("MDT", -6),
    ("PST", -8),
    ("PDT", -7),
    ("GMT", 0),
    ("UTC", 0),
    ("UT", 0),
];

/// `+0800`, `GMT+08:00`, `EST`: seconds. None if there is no such place.
fn offset(word: &str) -> Option<i32> {
    let upper = word.to_ascii_uppercase();
    if let Some(at) = upper.find(['+', '-']) {
        let (name, number) = upper.split_at(at);
        if !matches!(name, "" | "GMT" | "UTC" | "UT") {
            return None;
        }
        let sign = if number.starts_with('-') { -1 } else { 1 };
        let digits: String = number
            .chars()
            .skip(1)
            .filter(|letter| *letter != ':')
            .collect();
        if !digits.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        let (hours, minutes) = match digits.len() {
            1 | 2 => (digits.as_str(), "0"),
            4 => digits.split_at(2),
            _ => return None,
        };
        let (hours, minutes): (i32, i32) = (hours.parse().ok()?, minutes.parse().ok()?);
        // No place on earth is further from Greenwich.
        return (hours <= 14 && minutes < 60).then_some(sign * (hours * 3600 + minutes * 60));
    }
    let known = ZONES.iter().find(|one| one.0 == upper);
    Some(known.map_or(0, |one| one.1 * 3600))
}

/// `09:55:06`; the seconds may be left out, and have a fraction.
fn time(word: &str) -> Option<(i8, i8, i8)> {
    let mut parts = word.split(':');
    let mut next = || parts.next()?.parse::<i8>().ok();
    let (hour, minute) = (next()?, next()?);
    let second = match parts.next() {
        Some(second) => second.split(['.', ',']).next()?.parse::<i8>().ok()?,
        None => 0,
    };
    // A leap second is the one before.
    let second = if second == 60 { 59 } else { second };
    parts.next().is_none().then_some((hour, minute, second))
}

/// The date a value says, none if it does not say all of it.
pub(crate) fn date_of(value: &str) -> Option<jiff::ZonedDateTime> {
    // Comments and space may stand anywhere: `09 (morning) : 55`.
    let value = uncomment(value.get(..500).unwrap_or(value));
    let value: Vec<&str> = value.split(':').map(str::trim).collect();
    let mut value = value.join(":");
    // `2026-03-03T10:00:00Z`.
    if let Some((date, time)) = value.split_once('T')
        && date.len() == 10
        && date.starts_with(|letter: char| letter.is_ascii_digit())
    {
        let time = time.trim_end_matches('Z');
        let zone = time.find(['+', '-']).unwrap_or(time.len());
        let (time, zone) = time.split_at(zone);
        value = format!("{date} {time} {zone}");
    }
    let (mut year, mut month, mut day) = (None, None, None);
    let (mut clock, mut zone, mut half) = (None, None, None);
    for word in value.split(|letter: char| letter.is_whitespace() || letter == ',') {
        let word = word.trim_end_matches('.');
        let lower = word.to_ascii_lowercase();
        let digits = word.bytes().take_while(u8::is_ascii_digit).count();
        if word.is_empty() {
        } else if digits > 0 && word.contains(':') {
            clock = clock.or(Some(time(word)?));
        } else if digits > 0 && word.contains('-') {
            // `3-Mar-2026`, `2026-03-03`.
            let parts: Vec<&str> = word.split('-').collect();
            let [one, two, three] = parts.as_slice() else {
                return None;
            };
            let (first, last) = if one.len() == 4 {
                (three, one)
            } else {
                (one, three)
            };
            (day, year) = (
                Some(first.parse().ok()?),
                Some((last.parse().ok()?, last.len())),
            );
            month = named(&two.to_ascii_lowercase())
                .or_else(|| two.parse().ok().filter(|_| one.len() == 4));
        } else if digits == word.len() {
            if day.is_none() && digits <= 2 {
                day = Some(word.parse().ok()?);
            } else if year.is_none() {
                year = Some((word.parse().ok()?, digits));
            }
        } else if word.starts_with(['+', '-'])
            || clock.is_some() && zone.is_none() && half_day(&lower).is_none()
        {
            zone = zone.or(Some(offset(word)?));
        } else if let Some(late) = half_day(&lower) {
            half = Some(late);
        } else if month.is_none() {
            month = named(&lower);
        }
    }
    let (year, length): (i16, usize) = year?;
    let year = match (length, year) {
        (2, 0..=49) => year + 2000,
        (2 | 3, _) => year + 1900,
        (4, 1900..) => year,
        _ => return None,
    };
    let (mut hour, minute, second) = clock?;
    match half {
        Some(true) if hour < 12 => hour += 12,
        Some(false) if hour == 12 => hour = 0,
        _ => {}
    }
    let date = civil::Date::new(year, month?, day?).ok()?;
    let time = civil::Time::new(hour, minute, second, 0).ok()?;
    let offset = Offset::from_seconds(zone.unwrap_or(0)).ok()?;
    TimeZone::fixed(offset)
        .to_zoned_datetime(date.to_datetime(time))
        .ok()
}

/// Whether it is the later half of the day.
fn half_day(word: &str) -> Option<bool> {
    match word {
        "am" | "a.m" => Some(false),
        "pm" | "p.m" => Some(true),
        _ => None,
    }
}

/// The number of a month by its name, also a long one.
fn named(word: &str) -> Option<i8> {
    let at = MONTHS.iter().position(|month| word.starts_with(month))?;
    i8::try_from(at + 1).ok()
}
