//! The critical path method: when each task starts at the earliest, and how late it can finish.
//!
//! Everything is counted in working days from the start of the schedule. A moment is the boundary between two of them:
//! a task that starts at 0 and lasts 5 finishes at 5, where the next one starts. The calendar only comes last.

use super::language::{Plan, Task};
use crate::diagnostic::{Diagnostic, Result};
use crate::model::{Diagram, Endpoint};
use crate::time::calendar::{self, DAY, Date, Dates, Minutes, Precision};

/// Working days in a week.
pub const WEEK: i64 = 5;

/// What the compiler knows about a task.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Slot {
    pub start: i64,
    pub finish: i64,
    /// How long it can be late without moving the end of the schedule or an imposed date.
    pub slack: i64,
    /// Whether it finishes at the end of a day: a task always does, a milestone when it follows one.
    is_evening: bool,
}

impl Slot {
    pub fn is_critical(self) -> bool {
        self.slack == 0
    }

    pub fn is_milestone(self) -> bool {
        self.start == self.finish
    }

    /// The first and the last day of a task, both included.
    pub fn days(self) -> (i64, i64) {
        let last = self.finish - i64::from(self.is_evening);
        (self.start.min(last), last)
    }
}

/// Every task in its place, by rank in the source.
#[derive(Debug)]
pub struct Schedule {
    pub slots: Vec<Slot>,
    /// Each dependency once, by rank of its two tasks.
    pub links: Vec<(usize, usize)>,
    pub calendar: Calendar,
}

impl Schedule {
    pub fn new(diagram: &Diagram) -> Result<Self> {
        let plan = &diagram.plan;
        let links = links(diagram);
        let order = order(diagram, &links)?;
        let calendar = Calendar::new(plan.start);
        let mut slots = vec![Slot::default(); plan.tasks.len()];
        for &task in &order {
            let before = links.iter().filter(|link| link.1 == task).map(|link| link.0);
            let earliest = earliest(before, &slots);
            slots[task] = place(&plan.tasks[task], earliest, calendar)
                .ok_or_else(|| late(diagram, &links, &slots, task, calendar))?;
        }
        let end = slots.iter().map(|span| span.finish).max().unwrap_or(0);
        for &task in order.iter().rev() {
            let after = links.iter().filter(|link| link.0 == task).map(|link| latest_start(plan, &slots, link.1));
            let latest = after.fold(end, i64::min);
            slots[task].slack = latest - slots[task].finish;
        }
        Ok(Self { slots, links, calendar })
    }

    /// Whether the second task waits for the first one, and both decide when the schedule ends.
    pub fn is_critical(&self, (from, to): (usize, usize)) -> bool {
        let (from, to) = (self.slots[from], self.slots[to]);
        from.is_critical() && to.is_critical() && from.finish == to.start
    }

    /// When a task starts and stops on the scale, and the latest moment when it can finish.
    pub fn moments(&self, task: usize) -> [Minutes; 3] {
        let slot = self.slots[task];
        let end = |at| if slot.is_evening { self.calendar.evening(at) } else { self.calendar.morning(at) };
        let start = if slot.is_milestone() { end(slot.start) } else { self.calendar.morning(slot.start) };
        [start, end(slot.finish), end(slot.finish + slot.slack)]
    }
}

/// The dependencies between ranks, without those written twice.
fn links(diagram: &Diagram) -> Vec<(usize, usize)> {
    let rank = |end: Endpoint| diagram.plan.tasks.iter().position(|task| Endpoint::Node(task.node) == end);
    let mut links = Vec::new();
    for link in diagram.edges().filter_map(|edge| Some((rank(edge.from)?, rank(edge.to)?))) {
        if !links.contains(&link) {
            links.push(link);
        }
    }
    links
}

/// The tasks, each one after those it depends on.
fn order(diagram: &Diagram, links: &[(usize, usize)]) -> Result<Vec<usize>> {
    let count = diagram.plan.tasks.len();
    let mut order: Vec<usize> = Vec::with_capacity(count);
    // How many tasks each one still waits for. Nothing once it has its place.
    let mut waits = vec![Some(0); count];
    links.iter().for_each(|link| waits[link.1] = waits[link.1].map(|wait| wait + 1));
    while order.len() < count {
        let Some(next) = waits.iter().position(|wait| *wait == Some(0)) else {
            let is_placed: Vec<bool> = waits.iter().map(Option::is_none).collect();
            return Err(cycle(diagram, links, &is_placed));
        };
        waits[next] = None;
        for link in links.iter().filter(|link| link.0 == next) {
            waits[link.1] = waits[link.1].map(|wait| wait - 1);
        }
        order.push(next);
    }
    Ok(order)
}

/// Names the tasks that wait for each other. Every task that is not placed waits for another one that is not.
fn cycle(diagram: &Diagram, links: &[(usize, usize)], is_placed: &[bool]) -> Diagnostic {
    let before = |task: usize| links.iter().find(|link| link.1 == task && !is_placed[link.0]).map(|link| link.0);
    let mut path = vec![is_placed.iter().position(|placed| !placed).expect("a task is not placed")];
    let start = loop {
        let next = before(path[path.len() - 1]).expect("it waits for a task that is not placed");
        match path.iter().position(|&task| task == next) {
            Some(start) => break start,
            None => path.push(next),
        }
    };
    let mut circle: Vec<usize> = path.split_off(start);
    circle.reverse();
    // From the first one of the source, which is the one its author looks for.
    let first = circle.iter().enumerate().min_by_key(|(_, task)| **task).map_or(0, |(at, _)| at);
    circle.rotate_left(first);
    circle.push(circle[0]);
    let node = |task: usize| &diagram.nodes[diagram.plan.tasks[task].node];
    let names: Vec<&str> = circle.iter().map(|&task| node(task).name.as_str()).collect();
    let is_last = |from: Endpoint, to: Endpoint| {
        let end = |task: usize| Endpoint::Node(diagram.plan.tasks[task].node);
        from == end(circle[circle.len() - 2]) && to == end(circle[0])
    };
    let link = diagram.edges().find(|edge| is_last(edge.from, edge.to)).map_or(node(circle[0]).span, |edge| edge.span);
    Diagnostic::at(link, format!("these tasks wait for each other: `{}`", names.join(" -> ")))
        .help("none of them can start first: remove one of these dependencies")
}

/// When everything a task depends on is finished, and whether this is the end of a day.
fn earliest(before: impl Iterator<Item = usize>, slots: &[Slot]) -> (i64, bool) {
    let ends = before.map(|task| (slots[task].finish, slots[task].is_evening));
    ends.max().unwrap_or((0, false))
}

/// Puts a task at its earliest, or on its date. Nothing when it is too late for this date.
fn place(task: &Task, (earliest, is_evening): (i64, bool), calendar: Calendar) -> Option<Slot> {
    let is_milestone = task.duration == 0;
    let start = match task.date {
        Some((date, _)) => calendar.day(date) + i64::from(is_milestone && is_evening),
        None => earliest,
    };
    let slot = Slot { start, finish: start + task.duration, slack: 0, is_evening: is_evening || !is_milestone };
    (earliest <= start).then_some(slot)
}

/// The latest start of a task, which cannot move when its date is imposed.
fn latest_start(plan: &Plan, slots: &[Slot], task: usize) -> i64 {
    let slack = if plan.tasks[task].date.is_some() { 0 } else { slots[task].slack };
    slots[task].start + slack
}

/// The date of a task comes before the end of what it depends on: names the last one to finish.
fn late(diagram: &Diagram, links: &[(usize, usize)], slots: &[Slot], task: usize, calendar: Calendar) -> Diagnostic {
    let node = |task: usize| &diagram.nodes[diagram.plan.tasks[task].node];
    let before = links.iter().filter(|link| link.1 == task).map(|link| link.0);
    let last = before.max_by_key(|&before| (slots[before].finish, before)).expect("it waits for another one");
    let Task { duration, date, .. } = &diagram.plan.tasks[task];
    let finish = calendar.morning(slots[last].days().1);
    let possible = calendar.morning(slots[last].finish - i64::from(*duration == 0 && slots[last].is_evening));
    let span = date.map_or(node(task).span, |(_, span)| span);
    let (name, last) = (&node(task).name, &node(last).name);
    Diagnostic::at(span, format!("`{name}` waits for `{last}`, which finishes on {}", calendar::iso_day(finish))).help(
        format!("write `{}` or a later date, or none: it then follows what it depends on", calendar::iso_day(possible)),
    )
}

/// The place of the working days in time.
#[derive(Debug, Clone, Copy)]
pub struct Calendar {
    start: Option<Minutes>,
}

impl Calendar {
    fn new(start: Option<Minutes>) -> Self {
        Self { start }
    }

    pub fn is_dated(self) -> bool {
        self.start.is_some()
    }

    /// The start of a working day. Without a date, they follow each other without any weekend.
    fn morning(self, day: i64) -> Minutes {
        let Some(start) = self.start else { return day * DAY };
        let monday = calendar::week_start(start);
        let day = day + (start - monday) / DAY;
        monday + day.div_euclid(WEEK) * calendar::WEEK + day.rem_euclid(WEEK) * DAY
    }

    /// The end of the working day before a moment, so that nothing goes over the weekend that follows it.
    fn evening(self, moment: i64) -> Minutes {
        self.morning(moment - 1) + DAY
    }

    /// The rank of a working day.
    fn day(self, date: Minutes) -> i64 {
        let start = self.start.unwrap_or(0);
        let rank = |at: Minutes| {
            let monday = calendar::week_start(at);
            monday.div_euclid(calendar::WEEK) * WEEK + (at - monday) / DAY
        };
        rank(date) - rank(start)
    }

    /// The dates of the days that go from `first` to `last`.
    pub fn dates(self, (first, last): (i64, i64)) -> Dates {
        let date = |day: i64| {
            let start = self.morning(day);
            Date { start, end: start + DAY, precision: Precision::Day }
        };
        Dates { from: date(first), to: date(last) }
    }
}
