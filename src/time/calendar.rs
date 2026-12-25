//! Dates: how they are read from a source, what stretch of time each one names, how they are written for the reader.

use crate::diagnostic::{Diagnostic, Result, Span};
use crate::words::{Language, Words};

/// Minutes since the start of 1970, without time zone.
pub type Minutes = i64;

pub const HOUR: Minutes = 60;
pub const DAY: Minutes = 24 * HOUR;
pub const WEEK: Minutes = 7 * DAY;
/// The first Monday of 1970.
const MONDAY: Minutes = 4 * DAY;

const FORMS: &str = "a date is written `2026`, `2026-03`, `2026-03-15` or `2026-03-15T14:30`, and `14:30` alone \
                     when everything happens in one day";

/// How much of a date the author gave.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Precision {
    /// A time of a day that is never named.
    Clock,
    Minute,
    Day,
    Month,
    Year,
}

/// A date of the source, and the time it covers: all of March for `2026-03`, nothing but an instant for `14:30`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Date {
    pub start: Minutes,
    pub end: Minutes,
    pub precision: Precision,
}

/// When an entry takes place. An event has the same date at both ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Dates {
    pub from: Date,
    pub to: Date,
}

impl Date {
    pub fn parse(word: &str, span: Span) -> Result<Date> {
        let refuse = |message: String, help: &str| Err(Diagnostic::at(span, message).help(help));
        let (day, time) = match word.split_once('T') {
            Some((day, time)) => (Some(day), Some(time)),
            None if word.contains(':') => (None, Some(word)),
            None => (Some(word), None),
        };
        let parts = day.map(|day| numbers(day, '-', &[4, 2, 2])).unwrap_or(Some(vec![1970, 1, 1]));
        let clock = time.map(|time| numbers(time, ':', &[2, 2]).filter(|time| time.len() == 2));
        let (Some(parts), Some(clock)) = (parts, clock.map_or(Some(None), |time| time.map(Some))) else {
            return refuse(format!("`{word}` is not a date"), FORMS);
        };
        if clock.is_some() && parts.len() < 3 {
            return refuse(format!("`{word}` has a time but no day"), FORMS);
        }
        let year = parts[0];
        if year == 0 {
            return refuse(format!("`{word}` does not exist"), "years go from 0001 to 9999");
        }
        let month = parts.get(1).copied().unwrap_or(1);
        if !(1..=12).contains(&month) {
            return refuse(format!("`{word}` does not exist"), "months go from 01 to 12");
        }
        let (first, next) = (month_start(12 * year + month - 1), month_start(12 * year + month));
        let day = parts.get(2).copied().unwrap_or(1);
        if !(1..=(next - first) / DAY).contains(&day) {
            let month = Language::English.words().months[month as usize - 1];
            return refuse(
                format!("`{word}` does not exist"),
                &format!("{month} {year} has {} days", (next - first) / DAY),
            );
        }
        let start = first + (day - 1) * DAY;
        Ok(match (clock, parts.len()) {
            (Some(clock), _) => {
                if clock[0] > 23 || clock[1] > 59 {
                    return refuse(format!("`{word}` does not exist"), "times go from 00:00 to 23:59");
                }
                let at = start + clock[0] * HOUR + clock[1];
                let precision = if word.contains('T') { Precision::Minute } else { Precision::Clock };
                Date { start: at, end: at, precision }
            }
            (None, 1) => Date { start, end: month_start(12 * (year + 1)), precision: Precision::Year },
            (None, 2) => Date { start, end: next, precision: Precision::Month },
            (None, _) => Date { start, end: start + DAY, precision: Precision::Day },
        })
    }

    pub fn is_clock(self) -> bool {
        self.precision == Precision::Clock
    }
}

/// `2026-03` split into numbers of the expected lengths. The last ones can be missing.
fn numbers(text: &str, separator: char, lengths: &[usize]) -> Option<Vec<i64>> {
    let parts: Vec<&str> = text.split(separator).collect();
    let is_number = |(part, &length): (&&str, &usize)| part.len() == length && part.bytes().all(|b| b.is_ascii_digit());
    (parts.len() <= lengths.len() && parts.iter().zip(lengths).all(is_number))
        .then(|| parts.iter().filter_map(|part| part.parse().ok()).collect())
}

/// Start of a month counted from January of year 0, in the Gregorian calendar.
pub fn month_start(month: i64) -> Minutes {
    // Counted from a first of March, so that the leap day ends the year.
    let shifted = month - 2;
    let (year, month) = (shifted.div_euclid(12), shifted.rem_euclid(12));
    let days = 365 * year + year.div_euclid(4) - year.div_euclid(100) + year.div_euclid(400) + (153 * month + 2) / 5;
    // 1 March of year 0 is 719,468 days before 1970.
    (days - 719_468) * DAY
}

/// The month that holds an instant, counted from January of year 0.
pub fn month_of(at: Minutes) -> i64 {
    let mut month = 1970 * 12 + at.div_euclid(DAY) * 400 * 12 / 146_097;
    while month_start(month) > at {
        month -= 1;
    }
    while month_start(month + 1) <= at {
        month += 1;
    }
    month
}

pub fn year_of(at: Minutes) -> i64 {
    month_of(at).div_euclid(12)
}

pub fn week_start(at: Minutes) -> Minutes {
    at - (at - MONDAY).rem_euclid(WEEK)
}

pub fn day_of_month(at: Minutes) -> i64 {
    (at - month_start(month_of(at))).div_euclid(DAY) + 1
}

/// `March`.
pub fn month_name(at: Minutes, words: &Words) -> &'static str {
    words.months[month_of(at).rem_euclid(12) as usize]
}

/// `Mar`.
pub fn short_month(at: Minutes, words: &Words) -> &'static str {
    words.short_months[month_of(at).rem_euclid(12) as usize]
}

/// The day of a month in a date: French has a word for the first one.
pub fn day(at: Minutes, words: &Words) -> String {
    match day_of_month(at) {
        1 => words.first_of_month.to_owned(),
        day => day.to_string(),
    }
}

/// `15 Mar`.
pub fn short_day(at: Minutes, words: &Words) -> String {
    format!("{} {}", day(at, words), short_month(at, words))
}

/// `2026-03-15`, as a source writes it.
pub fn iso_day(at: Minutes) -> String {
    let month = month_of(at);
    format!("{:04}-{:02}-{:02}", month.div_euclid(12), month.rem_euclid(12) + 1, day_of_month(at))
}

pub fn clock(at: Minutes) -> String {
    let minute = at.rem_euclid(DAY);
    format!("{:02}:{:02}", minute / HOUR, minute % HOUR)
}

/// What the dates of a diagram leave out, because they share it and the scale says it.
#[derive(Debug, Clone, Copy)]
pub struct Common {
    words: &'static Words,
    year: bool,
    day: bool,
}

impl Common {
    pub fn of(dates: &[Dates], language: Language) -> Self {
        let shared = |unit: fn(Minutes) -> i64| {
            let mut units = dates.iter().flat_map(|dates| [unit(dates.from.start), unit(last_minute(dates.to))]);
            let first = units.next();
            units.all(|unit| Some(unit) == first)
        };
        Self { words: language.words(), year: shared(year_of), day: shared(|at| at.div_euclid(DAY)) }
    }

    /// `12 Feb 2026`, `Feb to Apr`, `12 to 15 Feb`, `12 Feb, 14:05 to 14:30`.
    pub fn write(self, Dates { from, to }: Dates) -> String {
        if from == to {
            return self.write_date(from);
        }
        let (start, end) = (from.start, last_minute(to));
        let both = |precision| from.precision == precision && to.precision == precision;
        let same_day = start.div_euclid(DAY) == end.div_euclid(DAY);
        if both(Precision::Minute) && same_day {
            return format!("{} {} {}", self.write_date(from), self.words.to, clock(to.end));
        }
        let from = if both(Precision::Day) && month_of(start) == month_of(end) {
            day(start, self.words)
        } else {
            let same_year = year_of(start) == year_of(end);
            Common { year: self.year || same_year, ..self }.write_date(from)
        };
        // A day is always written with its month, and a time with its day unless they all share it.
        let is_day = to.precision == Precision::Day || to.precision == Precision::Minute && !self.day;
        format!("{from} {} {}", if is_day { self.words.to_day } else { self.words.to }, self.write_date(to))
    }

    fn write_date(self, date: Date) -> String {
        let at = date.start;
        let year = if self.year { String::new() } else { format!(" {}", year_of(at)) };
        match date.precision {
            Precision::Year => year_of(at).to_string(),
            Precision::Month => format!("{}{year}", short_month(at, self.words)),
            Precision::Day => format!("{}{year}", short_day(at, self.words)),
            Precision::Minute if !self.day => format!("{}{year}, {}", short_day(at, self.words), clock(at)),
            Precision::Minute | Precision::Clock => clock(at),
        }
    }
}

/// The last minute a date covers, which belongs to its own day, month and year.
fn last_minute(date: Date) -> Minutes {
    (date.end - 1).max(date.start)
}

/// `7 months`, `over 29 days`: the time between two instants, in its largest unit that counts at least two.
pub fn duration(from: Minutes, to: Minutes, words: &Words) -> String {
    let offset = |at: Minutes| at - month_start(month_of(at));
    let months = month_of(to) - month_of(from) - i64::from(offset(to) < offset(from));
    let is_whole = offset(to) == offset(from);
    let length = to - from;
    let (count, unit, is_exact) = if months >= 24 {
        (months / 12, words.years, is_whole && months % 12 == 0)
    } else if months >= 2 {
        (months, words.months_long, is_whole)
    } else {
        let units = [(DAY, words.days_long), (HOUR, words.hours), (1, words.minutes)];
        let (unit, name) = units.into_iter().find(|(unit, _)| length >= 2 * unit).unwrap_or((1, words.minutes));
        (length / unit, name, length % unit == 0)
    };
    if is_exact { format!("{count} {unit}") } else { format!("{} {count} {unit}", words.over) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(word: &str) -> Date {
        Date::parse(word, Span::default()).unwrap()
    }

    #[test]
    fn the_calendar_is_gregorian() {
        assert_eq!(date("1970-01-01").start, 0);
        assert_eq!(date("2000-03-01").start / DAY, 11_017);
        assert_eq!(date("2024-02").end - date("2024-02").start, 29 * DAY);
        assert!(Date::parse("2100-02-29", Span::default()).is_err());
        assert!(Date::parse("2000-02-29", Span::default()).is_ok());
        for month in 0..12 * 3000 {
            assert_eq!(month_of(month_start(month)), month);
            assert_eq!(month_of(month_start(month + 1) - 1), month);
        }
        assert_eq!(short_day(week_start(date("2026-12-24").start), Language::English.words()), "21 Dec");
        assert_eq!(iso_day(date("2024-02-29").start), "2024-02-29");
    }

    #[test]
    fn a_date_lasts_as_long_as_what_it_names() {
        let next = [("2026", "2027"), ("2026-12", "2027-01"), ("2026-12-31", "2027-01-01")];
        for (word, after) in next {
            assert_eq!(date(word).end, date(after).start, "{word}");
        }
        assert_eq!(date("2026-12-31T23:59").end, date("2026-12-31T23:59").start);
    }

    #[test]
    fn a_duration_says_when_it_is_rounded() {
        let between = |from: &str, to: &str| duration(date(from).start, date(to).start, Language::English.words());
        assert_eq!(between("2019", "2026"), "7 years");
        assert_eq!(between("2019", "2021-06"), "over 2 years");
        assert_eq!(between("2019", "2021-01-15"), "over 2 years");
        assert_eq!(between("2025-11-15", "2026-03-15"), "4 months");
        assert_eq!(between("2025-11-15", "2026-03-10"), "over 3 months");
        assert_eq!(between("2026-02-10T09:35", "2026-03-11T23:55"), "over 29 days");
        assert_eq!(between("2026-02-10T09:00", "2026-02-10T12:00"), "3 hours");
    }

    #[test]
    fn dates_are_written_without_what_they_share() {
        let write = |from: &str, to: &str, year: bool, day: bool| {
            Common { words: Language::English.words(), year, day }.write(Dates { from: date(from), to: date(to) })
        };
        assert_eq!(write("2026-02", "2026-04", false, false), "Feb to Apr 2026");
        assert_eq!(write("2026-11", "2027-01", false, false), "Nov 2026 to Jan 2027");
        assert_eq!(write("2026-02-12", "2026-02-15", true, false), "12 to 15 Feb");
        assert_eq!(write("2026-02-12T14:05", "2026-02-12T14:30", true, false), "12 Feb, 14:05 to 14:30");
        assert_eq!(write("14:05", "14:30", true, true), "14:05 to 14:30");
        assert_eq!(write("2026-02-12T14:05", "2026-02-13T09:00", true, false), "12 Feb, 14:05 to 13 Feb, 09:00");
        assert_eq!(write("2026-02-12T14:05", "2026-02-12", true, false), "12 Feb, 14:05 to 12 Feb");
        assert_eq!(write("2026-02-12T14:05", "2026-02-12T14:05", true, true), "14:05");
    }

    #[test]
    fn dates_share_a_year_or_a_day_when_all_of_them_are_in_it() {
        let shared = |words: &[&str]| {
            let dates: Vec<Dates> = words.iter().map(|word| Dates { from: date(word), to: date(word) }).collect();
            let Common { year, day, .. } = Common::of(&dates, Language::English);
            (year, day)
        };
        assert_eq!(shared(&["2026-02-12T14:05", "2026-02-12T23:59"]), (true, true));
        assert_eq!(shared(&["2026-02-12", "2026-02-12T00:00"]), (true, true));
        assert_eq!(shared(&["2026-01-01", "2026-12-31", "2026"]), (true, false));
        assert_eq!(shared(&["2026-12-31", "2027-01-01"]), (false, false));
    }
}
