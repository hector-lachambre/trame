//! The scale of a schedule: its working days one after the other, so that a week of work has the same length everywhere.

use super::schedule::{Calendar, WEEK};
use crate::geometry::{Point, Rect};
use crate::svg::{Anchor, Canvas};
use crate::text::{Fonts, Style, Weight};
use crate::time::calendar;
use crate::words::Words;

const LABEL: Style = Style { size: 16.0, weight: Weight::Regular, line_height: 24.0 };
const CONTEXT: Style = Style { size: 16.0, weight: Weight::SemiBold, line_height: 24.0 };
/// Between the start of a column and its label, then between the label and the next column.
const INSET: f64 = 6.0;
const CLEARANCE: f64 = 8.0;
/// Beyond these days, a number for each of them is more than the reader needs.
const FEW_DAYS: i64 = 2 * WEEK;
/// Under the last line of labels.
const UNDER: f64 = 8.0;

/// What a column holds.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Step {
    Day,
    Weeks(i64),
    /// A month, a quarter or whole years.
    Months(i64),
}

const DATED: [Step; 14] = [
    Step::Day,
    Step::Weeks(1),
    Step::Weeks(2),
    Step::Months(1),
    Step::Months(3),
    Step::Months(12),
    Step::Months(24),
    Step::Months(60),
    Step::Months(120),
    Step::Months(240),
    Step::Months(600),
    Step::Months(1200),
    Step::Months(6000),
    Step::Months(12000),
];

const COUNTED: [Step; 12] = [
    Step::Day,
    Step::Weeks(1),
    Step::Weeks(2),
    Step::Weeks(4),
    Step::Weeks(10),
    Step::Weeks(20),
    Step::Weeks(50),
    Step::Weeks(100),
    Step::Weeks(500),
    Step::Weeks(1000),
    Step::Weeks(5000),
    Step::Weeks(20000),
];

impl Step {
    /// The first day of the column that holds this day.
    fn floor(self, day: i64, calendar: Calendar) -> i64 {
        match self {
            Self::Day => day,
            Self::Weeks(count) => day - (day + calendar.weekday()).rem_euclid(count * WEEK),
            Self::Months(count) => {
                let month = calendar::month_of(calendar.morning(day));
                calendar.day(calendar::month_start(month - month.rem_euclid(count)))
            }
        }
    }

    /// The first day of the column that follows the one that starts on this day.
    fn next(self, first: i64, calendar: Calendar) -> i64 {
        match self {
            Self::Day => first + 1,
            Self::Weeks(count) => first + count * WEEK,
            Self::Months(count) => {
                let month = calendar::month_of(calendar.morning(first));
                calendar.day(calendar::month_start(month - month.rem_euclid(count) + count))
            }
        }
    }

    fn label(self, first: i64, calendar: Calendar, words: &Words) -> String {
        let at = calendar.morning(first);
        match self {
            Self::Day if calendar.is_dated() => calendar::day_of_month(at).to_string(),
            Self::Day => (first + 1).to_string(),
            Self::Weeks(_) if calendar.is_dated() => calendar::short_day(at, words),
            Self::Weeks(_) => format!("{} {}", words.week[0], first / WEEK + 1),
            Self::Months(1) => calendar::short_month(at, words).to_owned(),
            Self::Months(3) => format!("{}{}", words.quarter, calendar::month_of(at).rem_euclid(12) / 3 + 1),
            Self::Months(_) => calendar::year_of(at).to_string(),
        }
    }

    /// What the label leaves out: the month of a day, the year of a week or of a month.
    fn context(self, first: i64, calendar: Calendar, words: &Words) -> Option<String> {
        let at = calendar.morning(first);
        match self {
            Self::Day if !calendar.is_dated() => Some(format!("{} {}", words.week[0], first / WEEK + 1)),
            Self::Day => Some(format!("{} {}", calendar::month_name(at, words), calendar::year_of(at))),
            Self::Weeks(_) | Self::Months(1 | 3) if calendar.is_dated() => Some(calendar::year_of(at).to_string()),
            Self::Weeks(_) | Self::Months(_) => None,
        }
    }
}

/// Days that follow each other under one label, the last one excluded.
#[derive(Debug, Clone, PartialEq)]
struct Column {
    from: i64,
    to: i64,
    label: String,
}

pub struct Scale {
    step: Step,
    from: i64,
    to: i64,
    calendar: Calendar,
    columns: Vec<Column>,
    /// The months or the years of the columns, when the reader needs them.
    contexts: Vec<Column>,
    /// Where it starts and stops on the page.
    pub left: f64,
    pub right: f64,
}

impl Scale {
    /// The most detailed scale between these two sides whose labels have enough room, for the days that go from `from`
    /// to `to` excluded.
    pub fn new(
        (from, to): (i64, i64),
        calendar: Calendar,
        (left, right): (f64, f64),
        words: &Words,
        fonts: &Fonts,
    ) -> Self {
        let steps: &[Step] = if calendar.is_dated() { &DATED } else { &COUNTED };
        let ends = |step: Step| {
            let last = step.floor(to.max(from + WEEK) - 1, calendar);
            (step.floor(from, calendar), step.next(last, calendar))
        };
        let columns = |step: Step| {
            let (from, to) = ends(step);
            let firsts = std::iter::successors(Some(from), move |first| Some(step.next(*first, calendar)));
            let column = move |first| Column {
                from: first,
                to: step.next(first, calendar),
                label: step.label(first, calendar, words),
            };
            firsts.take_while(move |first| *first < to).map(column)
        };
        let is_wide_enough = |step: &&Step| {
            let (from, to) = ends(**step);
            if **step == Step::Day && to - from > FEW_DAYS {
                return false;
            }
            let unit = (right - left) / (to - from) as f64;
            let room = |column: &Column| (column.to - column.from) as f64 * unit - INSET - CLEARANCE;
            columns(**step).all(|column| fonts.width(&column.label, LABEL) <= room(&column))
        };
        let step = *steps.iter().find(is_wide_enough).unwrap_or(&steps[steps.len() - 1]);
        let (from, to) = ends(step);
        let columns: Vec<Column> = columns(step).collect();
        let mut contexts: Vec<Column> = Vec::new();
        for column in &columns {
            let Some(label) = step.context(column.from, calendar, words) else { break };
            match contexts.last_mut() {
                Some(last) if last.label == label => last.to = column.to,
                _ => contexts.push(Column { label, ..*column }),
            }
        }
        // The end of the schedule is written with its year.
        if contexts.len() == 1 && step != Step::Day {
            contexts.clear();
        }
        Self { step, from, to, calendar, columns, contexts, left, right }
    }

    /// The boundary between a day and the one before it.
    pub fn x(&self, day: i64) -> f64 {
        self.left + (day - self.from) as f64 * (self.right - self.left) / (self.to - self.from) as f64
    }

    pub fn height(&self) -> f64 {
        LABEL.line_height + UNDER + if self.contexts.is_empty() { 0.0 } else { CONTEXT.line_height }
    }

    /// Writes the labels from `top` down.
    pub fn draw(&self, canvas: &mut Canvas, top: f64) {
        let theme = canvas.theme;
        let mut baseline = top + 17.0;
        for (columns, style, color) in [(&self.contexts, CONTEXT, &theme.ink), (&self.columns, LABEL, &theme.secondary)]
        {
            for column in columns {
                let (from, to) = (self.x(column.from), self.x(column.to));
                // A month that starts on the last days has no room for its name.
                if from + INSET + canvas.fonts.width(&column.label, style) <= to {
                    canvas.text(&column.label, Point::new(from + INSET, baseline), style, color, Anchor::Start);
                }
            }
            if !columns.is_empty() {
                baseline += style.line_height;
            }
        }
    }

    /// Shades every other column, or every other week when each day has its own.
    pub fn shade(&self, canvas: &mut Canvas, (top, bottom): (f64, f64)) {
        let step = if self.step == Step::Day { Step::Weeks(1) } else { self.step };
        let mut from = step.floor(self.from, self.calendar);
        for is_shaded in [false, true].into_iter().cycle() {
            let to = step.next(from, self.calendar);
            let (left, right) = (self.x(from.max(self.from)), self.x(to.min(self.to)));
            if is_shaded {
                canvas.rect(Rect::new(left, top, right - left, bottom - top), 0.0, canvas.theme.group(0), None);
            }
            from = to;
            if from >= self.to {
                break;
            }
        }
    }
}
