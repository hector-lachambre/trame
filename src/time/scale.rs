//! A scale proportional to time, with graduations that suit the span.
//!
//! When everything happens in a small part of the span, the longest empty stretch is cut out so that the rest can be
//! read. A cut is always shown, and the scale is the same on both sides of it.

use super::calendar::{self, DAY, Date, HOUR, Minutes, Precision, WEEK};
use crate::words::Words;

/// Width of a cut.
pub const CUT: f64 = 168.0;
/// Two moments closer than this cannot be told apart.
pub const CLOSE: f64 = 16.0;
/// Room under which the last graduation is left out: its label would not fit.
const LAST: f64 = 52.0;
/// A single date still gets a few graduations around it.
const FEWEST: usize = 3;

/// The distance between two graduations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    /// A divisor of a day, or a day.
    Minutes(Minutes),
    Week,
    /// A month, a quarter, or whole years.
    Months(i64),
    /// Working days, counted from the first one.
    Counted(i64),
}

/// Working days in a week.
const WORKED: i64 = 5;

/// From the finest to the coarsest, each with the room its labels need.
const STEPS: [(Step, f64); 24] = [
    (Step::Minutes(1), 72.0),
    (Step::Minutes(2), 72.0),
    (Step::Minutes(5), 72.0),
    (Step::Minutes(10), 72.0),
    (Step::Minutes(15), 72.0),
    (Step::Minutes(30), 72.0),
    (Step::Minutes(HOUR), 72.0),
    (Step::Minutes(2 * HOUR), 72.0),
    (Step::Minutes(3 * HOUR), 72.0),
    (Step::Minutes(6 * HOUR), 72.0),
    (Step::Minutes(12 * HOUR), 72.0),
    (Step::Minutes(DAY), 40.0),
    (Step::Week, 72.0),
    (Step::Months(1), 52.0),
    (Step::Months(3), 52.0),
    (Step::Months(12), 60.0),
    (Step::Months(2 * 12), 60.0),
    (Step::Months(5 * 12), 60.0),
    (Step::Months(10 * 12), 60.0),
    (Step::Months(20 * 12), 60.0),
    (Step::Months(50 * 12), 60.0),
    (Step::Months(100 * 12), 60.0),
    (Step::Months(500 * 12), 60.0),
    (Step::Months(1000 * 12), 60.0),
];

/// The same, for days that are only counted: one of them, a week, then whole weeks.
const COUNTED_STEPS: [(Step, f64); 10] = [
    (Step::Counted(1), 40.0),
    (Step::Counted(WORKED), 88.0),
    (Step::Counted(2 * WORKED), 88.0),
    (Step::Counted(4 * WORKED), 88.0),
    (Step::Counted(10 * WORKED), 88.0),
    (Step::Counted(20 * WORKED), 88.0),
    (Step::Counted(50 * WORKED), 88.0),
    (Step::Counted(100 * WORKED), 88.0),
    (Step::Counted(500 * WORKED), 88.0),
    (Step::Counted(1000 * WORKED), 88.0),
];

impl Step {
    /// Typical length, to compare a step with a precision or with a width.
    fn length(self) -> Minutes {
        match self {
            Step::Minutes(minutes) => minutes,
            Step::Week => WEEK,
            Step::Months(months) => 28 * DAY * months,
            Step::Counted(days) => DAY * days,
        }
    }

    fn floor(self, at: Minutes) -> Minutes {
        match self {
            Step::Minutes(step) => at - at.rem_euclid(step),
            Step::Counted(days) => at - at.rem_euclid(DAY * days),
            Step::Week => calendar::week_start(at),
            Step::Months(step) => {
                let month = calendar::month_of(at);
                calendar::month_start(month - month.rem_euclid(step))
            }
        }
    }

    fn next(self, at: Minutes) -> Minutes {
        match self {
            Step::Minutes(step) => self.floor(at) + step,
            Step::Counted(days) => self.floor(at) + DAY * days,
            Step::Week => self.floor(at) + WEEK,
            Step::Months(step) => calendar::month_start(calendar::month_of(self.floor(at)) + step),
        }
    }

    fn ceil(self, at: Minutes) -> Minutes {
        if self.floor(at) == at { at } else { self.next(at) }
    }

    fn label(self, at: Minutes, words: &Words) -> String {
        match self {
            Step::Minutes(DAY) => calendar::day_of_month(at).to_string(),
            Step::Minutes(_) => calendar::clock(at),
            Step::Week => calendar::short_day(at, words),
            Step::Months(1) => calendar::short_month(at, words).to_owned(),
            Step::Months(3) => format!("{}{}", words.quarter, calendar::month_of(at).rem_euclid(12) / 3 + 1),
            Step::Months(_) => calendar::year_of(at).to_string(),
            Step::Counted(1) => (at / DAY + 1).to_string(),
            Step::Counted(_) => counted_week(at, words),
        }
    }

    /// What the label leaves out: the day of an hour, the month of a day, the year of a month.
    fn context(self, at: Minutes, words: &Words) -> Option<String> {
        let year = calendar::year_of(at);
        match self {
            Step::Minutes(DAY) => Some(format!("{} {year}", calendar::month_name(at, words))),
            Step::Minutes(_) => {
                Some(format!("{} {} {year}", calendar::day(at, words), calendar::month_name(at, words)))
            }
            Step::Week | Step::Months(1 | 3) => Some(year.to_string()),
            Step::Counted(1) => Some(counted_week(at, words)),
            Step::Months(_) | Step::Counted(_) => None,
        }
    }
}

fn counted_week(at: Minutes, words: &Words) -> String {
    format!("{} {}", words.week[0], at / DAY / WORKED + 1)
}

/// Something to show: the time it takes, and the width of the text that starts at its middle.
#[derive(Debug, Clone, Copy)]
pub struct Mark {
    pub from: Minutes,
    pub to: Minutes,
    pub text: Option<f64>,
}

impl Mark {
    fn anchor(self) -> Minutes {
        middle(self.from, self.to)
    }
}

/// Where an event stands: in the middle of the time its date names, an instant when the date is exact.
pub fn middle(from: Minutes, to: Minutes) -> Minutes {
    from + (to - from) / 2
}

/// A graduation: where it starts, where it stops, what it says.
#[derive(Debug, Clone)]
pub struct Tick {
    pub from: f64,
    pub to: f64,
    pub label: String,
}

#[derive(Debug, Clone)]
pub struct Scale {
    step: Step,
    start: Minutes,
    /// Empty stretches taken out, from one graduation to another.
    cuts: Vec<(Minutes, Minutes)>,
    /// Units per minute.
    ratio: f64,
    width: f64,
    has_day: bool,
}

impl Scale {
    /// The most detailed scale of this width that shows every mark with its text.
    pub fn new(marks: &[Mark], finest: Precision, width: f64) -> Self {
        let mut stretches = Vec::new();
        loop {
            let scale = Self::with_cuts(marks, &stretches, finest, width);
            let total: Minutes = scale.kept(marks.iter().map(|mark| mark.to).max().unwrap_or(scale.start));
            let widest = empty_stretches(marks)
                .into_iter()
                .filter(|stretch| !stretches.contains(stretch))
                .max_by_key(|(from, to)| (to - from, -from));
            match widest {
                Some((from, to)) if scale.is_crowded(marks) && 2 * (to - from) > total => stretches.push((from, to)),
                _ => return scale,
            }
        }
    }

    /// The most detailed scale of this width that goes from the first day to the last one, without any cut.
    pub fn of_days((from, to): (Minutes, Minutes), is_dated: bool, width: f64) -> Self {
        let marks = [Mark { from, to, text: None }];
        if is_dated {
            Self::with_cuts(&marks, &[], Precision::Day, width)
        } else {
            Self::among(&COUNTED_STEPS, &marks, &[], true, width)
        }
    }

    fn with_cuts(marks: &[Mark], stretches: &[(Minutes, Minutes)], finest: Precision, width: f64) -> Self {
        let narrowest = match finest {
            Precision::Clock | Precision::Minute => 1,
            Precision::Day => DAY,
            Precision::Month => Step::Months(1).length(),
            Precision::Year => Step::Months(12).length(),
        };
        let mut steps = STEPS.to_vec();
        steps.retain(|(step, _)| step.length() >= narrowest);
        Self::among(&steps, marks, stretches, finest != Precision::Clock, width)
    }

    /// The scale of the first of these steps whose labels have enough room, or of the last one.
    fn among(
        steps: &[(Step, f64)],
        marks: &[Mark],
        stretches: &[(Minutes, Minutes)],
        has_day: bool,
        width: f64,
    ) -> Self {
        let fitted = |step: Step| {
            let mut cuts: Vec<_> = stretches.iter().map(|&(from, to)| (step.next(from), step.floor(to))).collect();
            cuts.retain(|(from, to)| from < to);
            cuts.sort_unstable();
            let start = step.floor(marks.iter().map(|mark| mark.from).min().unwrap_or(0));
            let least = (0..FEWEST).fold(start, |at, _| step.next(at));
            let end = step.ceil(marks.iter().map(|mark| mark.to).max().unwrap_or(0)).max(least);
            let mut scale = Self { step, start, cuts, ratio: 1.0, width, has_day };
            let texts = marks.iter().filter_map(|mark| Some((mark.anchor(), mark.text?)));
            let limits = texts.chain([(end, 0.0)]).filter(|&(at, _)| scale.kept(at) > 0).map(|(at, text)| {
                let cut = CUT * scale.cuts.iter().filter(|cut| cut.1 <= at).count() as f64;
                (width - text - cut) / scale.kept(at) as f64
            });
            scale.ratio = limits.fold(f64::INFINITY, f64::min);
            scale
        };
        let mut scales = steps.iter().map(|&(step, room)| (fitted(step), room));
        let suits = |(scale, room): &(Self, f64)| scale.step.length() as f64 * scale.ratio >= *room;
        let coarsest = || fitted(steps[steps.len() - 1].0);
        scales.find(suits).map_or_else(coarsest, |(scale, _)| scale)
    }

    /// Whether two moments fall so close that their marks would touch.
    fn is_crowded(&self, marks: &[Mark]) -> bool {
        let ends = |mark: &Mark| if mark.text.is_some() { [mark.anchor(); 2] } else { [mark.from, mark.to] };
        let mut moments: Vec<Minutes> = marks.iter().flat_map(ends).collect();
        moments.sort_unstable();
        moments.dedup();
        moments.windows(2).any(|pair| self.x(pair[1]) - self.x(pair[0]) < CLOSE)
    }

    /// Time between the start of the scale and `at`, without the cuts.
    fn kept(&self, at: Minutes) -> Minutes {
        let removed: Minutes = self.cuts.iter().map(|&(from, to)| (at.min(to) - from).max(0)).sum();
        at - self.start - removed
    }

    pub fn x(&self, at: Minutes) -> f64 {
        let cuts = self.cuts.iter().filter(|cut| cut.1 <= at).count();
        self.kept(at) as f64 * self.ratio + CUT * cuts as f64
    }

    pub fn width(&self) -> f64 {
        self.width
    }

    /// Whether a graduation names an instant, as an hour does, and not the time that follows it, as a month does.
    pub fn has_instants(&self) -> bool {
        matches!(self.step, Step::Minutes(minutes) if minutes < DAY)
    }

    /// Whether each day has its graduation.
    pub fn shows_days(&self) -> bool {
        self.step == Step::Minutes(DAY)
    }

    /// Where the scale is interrupted, and how long for.
    pub fn cuts(&self, words: &Words) -> Vec<(f64, String)> {
        self.cuts.iter().map(|&(from, to)| (self.x(from), calendar::duration(from, to, words))).collect()
    }

    pub fn ticks(&self, words: &Words) -> Vec<Tick> {
        let tick = |at| Tick { from: self.x(at), to: self.end_of(at), label: self.step.label(at, words) };
        self.graduations().map(tick).collect()
    }

    /// The day, the month or the year of the graduations. It can run over the cut that follows it.
    pub fn contexts(&self, words: &Words) -> Vec<Tick> {
        let mut contexts: Vec<Tick> = Vec::new();
        for at in self.graduations().filter(|_| self.has_day) {
            let Some(label) = self.step.context(at, words) else { break };
            let (from, end) = (self.x(at), self.end_of(at));
            let is_cut = self.cuts.iter().any(|cut| self.step.next(at) == cut.0);
            let to = if is_cut { end + CUT } else { end };
            match contexts.last_mut() {
                Some(known) if known.label == label => known.to = to,
                _ => contexts.push(Tick { from, to, label }),
            }
        }
        contexts
    }

    /// Right edge of the graduation that starts at `at`, before any cut.
    fn end_of(&self, at: Minutes) -> f64 {
        self.x(at) + (self.step.next(at) - at) as f64 * self.ratio
    }

    /// The start of each graduation, up to the last one the width has room for.
    fn graduations(&self) -> impl Iterator<Item = Minutes> + '_ {
        let next = |at: &Minutes| {
            let next = self.step.next(*at);
            Some(self.cuts.iter().find(|cut| cut.0 == next).map_or(next, |cut| cut.1))
        };
        std::iter::successors(Some(self.start), next).take_while(|&at| self.x(at) + LAST <= self.width)
    }
}

/// The stretches where nothing happens, between the first mark and the last one.
fn empty_stretches(marks: &[Mark]) -> Vec<(Minutes, Minutes)> {
    let mut marks = marks.to_vec();
    marks.sort_unstable_by_key(|mark| mark.from);
    let mut stretches = Vec::new();
    let mut busy_until = marks.first().map_or(0, |mark| mark.to);
    for mark in &marks {
        if mark.from > busy_until {
            stretches.push((busy_until, mark.from));
        }
        busy_until = busy_until.max(mark.to);
    }
    stretches
}

/// Whether a date is known to the minute, the day, the month or the year.
pub fn finest(dates: impl Iterator<Item = Date>) -> Precision {
    dates.map(|date| date.precision).min().unwrap_or(Precision::Year)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::time::calendar::month_start;
    use crate::words::Language;

    /// Twelve graduations always have enough room here, and more of them never do.
    const WIDTH: f64 = 1080.0;

    fn first_two(scale: &Scale) -> String {
        let labels: Vec<String> =
            scale.ticks(Language::English.words()).into_iter().take(2).map(|tick| tick.label).collect();
        labels.join(", ")
    }

    #[test]
    fn graduations_suit_the_span() {
        let start = month_start(12 * 2000);
        let minutes = [
            (1, "00:00, 00:01"),
            (2, "00:00, 00:02"),
            (5, "00:00, 00:05"),
            (10, "00:00, 00:10"),
            (15, "00:00, 00:15"),
            (30, "00:00, 00:30"),
            (HOUR, "00:00, 01:00"),
            (2 * HOUR, "00:00, 02:00"),
            (3 * HOUR, "00:00, 03:00"),
            (6 * HOUR, "00:00, 06:00"),
            (12 * HOUR, "00:00, 12:00"),
            (DAY, "1, 2"),
            // The first of January 2000 is a Saturday.
            (WEEK, "27 Dec, 3 Jan"),
        ];
        let months = [
            (1, "Jan, Feb"),
            (3, "Q1, Q2"),
            (12, "2000, 2001"),
            (24, "2000, 2002"),
            (60, "2000, 2005"),
            (120, "2000, 2010"),
            (240, "2000, 2020"),
            (600, "2000, 2050"),
            (1200, "2000, 2100"),
            (6000, "2000, 2500"),
            (12000, "2000, 3000"),
        ];
        let end_of = |count: i64| month_start(calendar::month_of(start) + 12 * count);
        let ends = minutes.map(|(length, labels)| (start + 12 * length, labels)).into_iter();
        for (end, labels) in ends.chain(months.map(|(count, labels)| (end_of(count), labels))) {
            let mark = Mark { from: start, to: end, text: None };
            assert_eq!(first_two(&Scale::new(&[mark], Precision::Minute, WIDTH)), labels);
        }
    }

    #[test]
    fn days_without_dates_are_counted_by_whole_weeks() {
        let steps = [1, 5, 10, 20, 50, 100, 250, 500, 2500, 5000];
        for step in steps {
            let scale = Scale::of_days((0, 12 * step * DAY), false, WIDTH);
            let expected = if step == 1 { "1, 2".to_owned() } else { format!("Week 1, Week {}", step / 5 + 1) };
            assert_eq!(first_two(&scale), expected);
        }
    }
}
