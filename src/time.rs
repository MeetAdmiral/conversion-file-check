//! The date and time forms Google lists, for both ways of uploading.

use crate::lists::ZONES;

/// What a cell says about its time zone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Zone {
    /// Seconds east of Greenwich.
    Offset(i64),
    /// A place or a name. The offset depends on the date, so ages are only checked roughly.
    Named,
    Missing,
}

pub struct Moment {
    /// The clock time, counted as if it were UTC.
    pub clock: i64,
    pub zone: Zone,
    /// First and second number of a date with slashes.
    pub slashes: Option<(i64, i64)>,
}

/// Seconds since 1 January 1970, UTC.
///
/// ```
/// assert_eq!(conversion_file_check::unix_time(2026, 12, 27, 12, 0, 0), 1798372800);
/// ```
pub fn unix_time(year: i64, month: i64, day: i64, hour: i64, minute: i64, second: i64) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let year_of_era = y.rem_euclid(400);
    let day_of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    (era * 146_097 + day_of_era - 719_468) * 86_400 + hour * 3600 + minute * 60 + second
}

pub fn is_place(name: &str) -> bool {
    ZONES.binary_search(&name).is_ok()
}

/// `+0530`: a sign and four digits, the only offset form the upload template takes.
pub fn four_digit_offset(s: &str) -> Option<i64> {
    let sign = match s.as_bytes().first()? {
        b'+' => 1,
        b'-' => -1,
        _ => return None,
    };
    let digits = &s[1..];
    if digits.len() != 4 {
        return None;
    }
    let n = number(digits)?;
    let (h, m) = (n / 100, n % 100);
    (h <= 14 && m < 60).then_some(sign * (h * 3600 + m * 60))
}

/// Reads one of the nine forms in Google's upload template.
pub fn upload(s: &str) -> Option<Moment> {
    let (clock, rest, slashes) = date_and_clock(s, false)?;
    let iso = s.as_bytes().get(4) == Some(&b'-');
    let zone = if rest.is_empty() {
        Zone::Missing
    } else if !iso {
        return None;
    } else if let Some(place) = rest.strip_prefix(' ') {
        is_place(place).then_some(Zone::Named)?
    } else {
        Zone::Offset(four_digit_offset(rest)?)
    };
    Some(Moment { clock, zone, slashes })
}

/// Reads the forms Google lists for Data Manager.
pub fn data_manager(s: &str) -> Option<Moment> {
    let (clock, rest, slashes) = date_and_clock(s, true)?;
    let rest = rest.trim();
    let zone = if rest.is_empty() {
        Zone::Missing
    } else if rest == "Z" {
        Zone::Offset(0)
    } else if let Some(offset) = loose_offset(rest.strip_prefix("GMT").unwrap_or(rest)) {
        Zone::Offset(offset)
    } else if is_place(rest) || is_zone_name(rest) {
        Zone::Named
    } else {
        return None;
    };
    Some(Moment { clock, zone, slashes })
}

/// `PST` or `Pacific Standard Time`.
fn is_zone_name(s: &str) -> bool {
    let short = (2..=5).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_uppercase()) && !matches!(s, "AM" | "PM");
    short || (s.ends_with(" Time") && s.chars().all(|c| c.is_alphabetic() || c == ' '))
}

/// `-7`, `-07`, `-07:00`, `-0700`, `-07:00:00`, `-070000`.
fn loose_offset(s: &str) -> Option<i64> {
    let sign = match s.as_bytes().first()? {
        b'+' => 1,
        b'-' => -1,
        _ => return None,
    };
    let digits = s[1..].replace(':', "");
    let n = number(&digits)?;
    let (h, m) = match digits.len() {
        1 | 2 => (n, 0),
        4 => (n / 100, n % 100),
        6 => (n / 10_000, n / 100 % 100),
        _ => return None,
    };
    (h <= 14 && m < 60).then_some(sign * (h * 3600 + m * 60))
}

type Parsed<'a> = (i64, &'a str, Option<(i64, i64)>);

/// Reads the date and the clock, and gives back what follows them.
fn date_and_clock(s: &str, wide: bool) -> Option<Parsed<'_>> {
    if !s.is_ascii() {
        return None;
    }
    let mut slashes = None;
    let iso = s.as_bytes().get(4) == Some(&b'-');
    let (year, month, day, rest) = if iso {
        let rest = s.get(10..)?;
        if s.as_bytes().get(7) != Some(&b'-') || !(rest.starts_with(' ') || rest.starts_with('T')) {
            return None;
        }
        (number(&s[..4])?, number(&s[5..7])?, number(&s[8..10])?, &rest[1..])
    } else if s.split(' ').next()?.contains('/') {
        let (date, rest) = s.split_once(' ')?;
        let mut parts = if wide { date.trim_end_matches(',') } else { date }.split('/');
        let (a, b, y) = (short(parts.next()?)?, short(parts.next()?)?, parts.next()?);
        if y.len() != 4 || parts.next().is_some() {
            return None;
        }
        slashes = Some((a, b));
        (number(y)?, a, b, rest)
    } else if s.as_bytes().first()?.is_ascii_alphabetic() {
        // Dec 20, 2026 and, for Data Manager, December 20, 2026
        let (name, rest) = s.split_once(' ')?;
        let (day, rest) = rest.split_once(',')?;
        let (year, rest) = rest.trim_start().split_once(' ')?;
        (four(year)?, month(name, wide)?, short(day)?, rest)
    } else if wide {
        // 20 December 2026 and 20-Dec-2026
        let mut parts = s.splitn(4, [' ', '-']);
        let (day, name, year) = (parts.next()?, parts.next()?, parts.next()?);
        (four(year)?, month(name, true)?, short(day)?, parts.next()?)
    } else {
        return None;
    };
    if !(1..=12).contains(&month) || day < 1 || day > days_in(year, month) {
        return None;
    }

    let end = rest.find(|c: char| !c.is_ascii_digit() && c != ':').unwrap_or(rest.len());
    let (clock, mut rest) = rest.split_at(end);
    let parts: Vec<&str> = clock.split(':').collect();
    if parts.len() != 3 || parts[1].len() != 2 || parts[2].len() != 2 {
        return None;
    }
    let (mut hour, minute, second) = (short(parts[0])?, number(parts[1])?, number(parts[2])?);
    if wide && (rest.starts_with('.') || rest.starts_with(',')) {
        rest = rest[1..].trim_start_matches(|c: char| c.is_ascii_digit());
    }
    // " AM" on its own, not the start of " America/Los_Angeles".
    let half =
        rest.get(..3).filter(|_| matches!(rest.as_bytes().get(3), None | Some(b' '))).map(str::to_ascii_uppercase);
    if (wide || !iso) && matches!(half.as_deref(), Some(" AM" | " PM")) {
        if !(1..=12).contains(&hour) {
            return None;
        }
        hour = hour % 12 + if half.as_deref() == Some(" PM") { 12 } else { 0 };
        rest = &rest[3..];
    }
    if hour > 23 || minute > 59 || second > 59 {
        return None;
    }
    Some((unix_time(year, month, day, hour, minute, second), rest, slashes))
}

fn number(s: &str) -> Option<i64> {
    (!s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())).then(|| s.parse().ok())?
}

fn short(s: &str) -> Option<i64> {
    (s.len() <= 2).then(|| number(s))?
}

fn four(s: &str) -> Option<i64> {
    (s.len() == 4).then(|| number(s))?
}

fn month(name: &str, full: bool) -> Option<i64> {
    const NAMES: [&str; 12] = [
        "january",
        "february",
        "march",
        "april",
        "may",
        "june",
        "july",
        "august",
        "september",
        "october",
        "november",
        "december",
    ];
    let name = name.to_ascii_lowercase();
    let at = NAMES.iter().position(|m| name == m[..3] || (full && name == *m))?;
    Some(at as i64 + 1)
}

fn days_in(year: i64, month: i64) -> i64 {
    match month {
        2 if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}
