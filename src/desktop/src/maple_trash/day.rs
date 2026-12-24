//! The calendar day a trash marker records, in UTC as every stack writes it.
use std::{
    fmt,
    time::{SystemTime, UNIX_EPOCH},
};

const SECONDS: u64 = 86_400;
const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

const LONG_MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];
const WEEKDAYS: [&str; 7] = [
    "Thursday",
    "Friday",
    "Saturday",
    "Sunday",
    "Monday",
    "Tuesday",
    "Wednesday",
];

/// Days since 1970-01-01.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Day(i64);

impl Day {
    pub(crate) fn of(time: SystemTime) -> Self {
        let days = time
            .duration_since(UNIX_EPOCH)
            .map_or(0, |since| since.as_secs() / SECONDS);
        Self(i64::try_from(days).unwrap_or(i64::MAX))
    }

    pub(crate) fn of_seconds(seconds: i64) -> Self {
        Self(seconds.div_euclid(SECONDS as i64))
    }

    /// `Saturday 7 March`, as the browse grid heads a day's photos.
    pub(crate) fn long(self) -> String {
        let (_, month, day) = self.civil();
        let named = |names: &[&'static str], index: i64| {
            usize::try_from(index)
                .ok()
                .and_then(|index| names.get(index))
                .copied()
                .unwrap_or_default()
        };
        format!(
            "{} {day} {}",
            named(&WEEKDAYS, self.0.rem_euclid(7)),
            named(&LONG_MONTHS, month - 1)
        )
    }

    /// `sat 7` and `March`, as the day gutter beside a day's photos names it.
    pub(crate) fn gutter(self) -> (String, &'static str) {
        let (_, month, day) = self.civil();
        let weekday = usize::try_from(self.0.rem_euclid(7))
            .ok()
            .and_then(|index| WEEKDAYS.get(index))
            .map_or(String::new(), |name| name[..3].to_lowercase());
        let month = usize::try_from(month - 1)
            .ok()
            .and_then(|index| LONG_MONTHS.get(index))
            .copied()
            .unwrap_or_default();
        (format!("{weekday} {day}"), month)
    }

    pub(crate) fn today() -> Self {
        Self::of(SystemTime::now())
    }

    pub(crate) fn days_until(self, later: Day) -> i64 {
        later.0 - self.0
    }

    /// `YYYY-MM-DD`, and nothing that is not a real date.
    pub(crate) fn parse(text: &str) -> Option<Self> {
        let digits = |part: &str, length: usize| {
            (part.len() == length && part.bytes().all(|byte| byte.is_ascii_digit()))
                .then(|| part.parse::<i64>().ok())
                .flatten()
        };
        let mut parts = text.split('-');
        let year = digits(parts.next()?, 4)?;
        let month = digits(parts.next()?, 2)?;
        let day = digits(parts.next()?, 2)?;
        if parts.next().is_some() {
            return None;
        }
        let shifted_year = if month <= 2 { year - 1 } else { year };
        let era = shifted_year.div_euclid(400);
        let year_of_era = shifted_year.rem_euclid(400);
        let shifted_month = if month > 2 { month - 3 } else { month + 9 };
        let day_of_year = (153 * shifted_month + 2) / 5 + day - 1;
        let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
        let parsed = Self(era * 146_097 + day_of_era - 719_468);
        (parsed.civil() == (year, month, day)).then_some(parsed)
    }

    fn civil(self) -> (i64, i64, i64) {
        let shifted = self.0 + 719_468;
        let era = shifted.div_euclid(146_097);
        let day_of_era = shifted.rem_euclid(146_097);
        let year_of_era =
            (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
        let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
        let shifted_month = (5 * day_of_year + 2) / 153;
        let day = day_of_year - (153 * shifted_month + 2) / 5 + 1;
        let month = if shifted_month < 10 {
            shifted_month + 3
        } else {
            shifted_month - 9
        };
        let year = year_of_era + era * 400 + i64::from(month <= 2);
        (year, month, day)
    }

    /// `2 Dec`, as the list view's Changed column words it.
    pub(crate) fn short(self) -> String {
        let (_, month, day) = self.civil();
        let name = usize::try_from(month - 1)
            .ok()
            .and_then(|index| MONTHS.get(index))
            .copied()
            .unwrap_or_default();
        format!("{day} {name}")
    }

    /// `7–8 Mar`, with years only when the two days fall in different ones.
    pub(crate) fn span(self, last: Day) -> String {
        let ((year, month, day), (last_year, last_month, _)) = (self.civil(), last.civil());
        if self == last {
            self.short()
        } else if year != last_year {
            format!(
                "{} {year} \u{2013} {} {last_year}",
                self.short(),
                last.short()
            )
        } else if month != last_month {
            format!("{} \u{2013} {}", self.short(), last.short())
        } else {
            format!("{day}\u{2013}{}", last.short())
        }
    }

    /// `Dec 17, 2026`, as the Mac's Trash sheet words it.
    pub(crate) fn label(self) -> String {
        let (year, month, day) = self.civil();
        let name = usize::try_from(month - 1)
            .ok()
            .and_then(|index| MONTHS.get(index))
            .copied()
            .unwrap_or_default();
        format!("{name} {day}, {year}")
    }
}

impl fmt::Display for Day {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (year, month, day) = self.civil();
        write!(f, "{year:04}-{month:02}-{day:02}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn a_day_reads_back_as_it_was_written() {
        for text in ["1970-01-01", "2024-02-29", "2026-12-17", "2000-12-31"] {
            assert_eq!(Day::parse(text).unwrap().to_string(), text);
        }
        assert_eq!(Day::parse("1970-01-01"), Some(Day(0)));
        assert_eq!(Day::parse("2026-12-17").unwrap().label(), "Dec 17, 2026");
        assert_eq!(Day::parse("2026-03-07").unwrap().long(), "Saturday 7 March");
        assert_eq!(Day::of_seconds(-1).to_string(), "1969-12-31");
    }

    #[test]
    fn a_span_names_a_month_or_year_once_when_both_days_share_it() {
        let span = |first, last| Day::parse(first).unwrap().span(Day::parse(last).unwrap());
        assert_eq!(span("2026-03-07", "2026-03-07"), "7 Mar");
        assert_eq!(span("2026-03-07", "2026-03-08"), "7\u{2013}8 Mar");
        assert_eq!(span("2026-03-30", "2026-04-02"), "30 Mar \u{2013} 2 Apr");
        assert_eq!(
            span("2025-12-30", "2026-01-02"),
            "30 Dec 2025 \u{2013} 2 Jan 2026"
        );
    }

    #[test]
    fn what_is_not_a_date_is_refused() {
        for text in [
            "2026-02-30",
            "2026-13-01",
            "2026-1-01",
            "26-01-01",
            "2026-01-01-1",
            "x",
        ] {
            assert_eq!(Day::parse(text), None, "{text}");
        }
    }

    #[test]
    fn days_are_counted_from_midnight_utc() {
        let late = UNIX_EPOCH + Duration::from_secs(86_399);
        let next = UNIX_EPOCH + Duration::from_secs(86_400);
        assert_eq!(Day::of(late).days_until(Day::of(next)), 1);
    }
}
