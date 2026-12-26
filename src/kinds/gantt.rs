//! Gantt charts: tasks as bars on a scale of working days, whose dates follow from their durations and dependencies.
//!
//! Everything about a task is written beside its bar. No link is drawn: a task names those it waits for.

mod label;
mod language;
mod scale;
mod schedule;

use super::Kind;
use crate::diagnostic::Result;
use crate::geometry::{Point, Rect, Size};
use crate::model::{Diagram, Node};
use crate::shapes::ceil8;
use crate::svg::{Anchor, Canvas, Figure, MARGIN, SIGN_WIDTH, Sign, num};
use crate::text::Fonts;
use crate::theme::Theme;
use crate::time::calendar::{self, Common, Dates};
use crate::time::label::Label;
use crate::words::Words;
use label::{Content, Placed};
use language::GRAMMAR;
pub use language::Plan;
use scale::Scale;
use schedule::{Schedule, Slot, WEEK};

pub static KIND: Kind = Kind {
    name: "gantt",
    help: "The schedule of a project, with its dates, its critical path and its slack",
    page: include_str!("../../docs/kinds/gantt.md"),
    grammar: GRAMMAR,
    render: Some(render),
    ..Kind::GRAPH
};

/// Width of the drawing, up to 10 tasks and from 22 on.
const WIDTHS: (f64, f64) = (1104.0, 1504.0);
/// The lowest row, up to 8 tasks and from 30 on.
const ROWS: (f64, f64) = (60.0, 46.0);
/// Above and under the text of a row.
const PADDING: f64 = 9.0;
/// How far the title of a section goes past the scale, and what it has above and under it.
const OUTSET: f64 = 12.0;
const TITLE_PADDING: f64 = 7.0;
/// From this height of the rows on, the scale is repeated under them.
const TALL: f64 = 640.0;

const BAR: f64 = 10.0;
const RADIUS: f64 = 3.0;
const OUTLINE: f64 = 1.25;
/// The narrowest bar, when a day is thinner than this.
const NARROWEST: f64 = 3.0;
/// From the middle of a diamond to its points.
const DIAMOND: f64 = 9.0;

/// A task in its row.
struct Row {
    slot: Slot,
    middle: f64,
    /// The bar, or the box around the diamond.
    area: Rect,
    label: Placed,
    /// The tasks it waits for, which a browser shows under the pointer.
    before: Option<String>,
}

/// The title of a section, over its rows.
struct Title {
    label: Label,
    area: Rect,
}

fn render(diagram: &Diagram, theme: &Theme, fonts: &Fonts) -> Result<String> {
    let schedule = Schedule::new(diagram)?;
    let writer = Writer::new(diagram, &schedule);
    let mut canvas = Canvas::new(theme, fonts);
    let content = ceil8(WIDTHS.0 + (WIDTHS.1 - WIDTHS.0) * diagram.crowding());
    let end = writer.end();
    let figure = Figure { value: &end, meaning: last(diagram, &schedule) };
    let (width, top) = canvas.header_of(diagram, content, &writer.signs(), Some(figure));

    let sides = (MARGIN, width - MARGIN);
    let slots = || schedule.slots.iter();
    let first = slots().map(|slot| slot.days().0).min().unwrap_or(0);
    let scale = Scale::new((first, schedule.end()), schedule.calendar, sides, writer.words, fonts);
    let rows_top = top + scale.height();
    let (rows, titles, bottom) = lay_out(diagram, &schedule, &scale, rows_top, fonts);

    scale.shade(&mut canvas, (rows_top, bottom));
    scale.draw(&mut canvas, top);
    let is_tall = bottom - rows_top >= TALL;
    if is_tall {
        scale.draw(&mut canvas, bottom + PADDING);
    }
    for Title { label, area } in &titles {
        canvas.rect(*area, 0.0, &theme.shape, None);
        label.draw(&mut canvas, Point::new(MARGIN, area.y + TITLE_PADDING), Anchor::Start);
    }
    for row in &rows {
        canvas.explained(row.before.as_deref(), |canvas| {
            if row.slot.is_milestone() {
                draw_diamond(canvas, row.area, row.slot.is_critical());
            } else {
                draw_bar(canvas, row.area, row.slot.is_critical());
            }
            row.label.draw(canvas, row.area, row.middle);
        });
    }
    let height = bottom + if is_tall { PADDING + scale.height() } else { 0.0 } + MARGIN - PADDING;
    Ok(canvas.finish(diagram, Size { width, height: height.ceil() }))
}

/// Puts the rows and the titles of the sections one under the other, and says where they stop.
fn lay_out(
    diagram: &Diagram,
    schedule: &Schedule,
    scale: &Scale,
    top: f64,
    fonts: &Fonts,
) -> (Vec<Row>, Vec<Title>, f64) {
    let writer = Writer::new(diagram, schedule);
    let crowding = ((schedule.slots.len() as f64 - 8.0) / 22.0).clamp(0.0, 1.0);
    let lowest = (ROWS.0 + (ROWS.1 - ROWS.0) * crowding).round();
    let sides = (scale.left, scale.right);
    let (mut rows, mut titles) = (Vec::new(), Vec::new());
    let mut y = top;
    for (task, slot) in schedule.slots.iter().enumerate() {
        if let Some((title, tasks)) = diagram.plan.section_at(task) {
            let content = Content { name: title, dates: writer.span(&schedule.slots[tasks]), ..Content::default() };
            let label = content.label(scale.right - scale.left, fonts);
            let height = label.size.height + 2.0 * TITLE_PADDING;
            let area = Rect::new(scale.left - OUTSET, y, scale.right - scale.left + 2.0 * OUTSET, height);
            titles.push(Title { label, area });
            y += height;
        }
        let node = &diagram.nodes[diagram.plan.tasks[task].node];
        let area = if slot.is_milestone() {
            Rect::centered(Point::new(scale.x(slot.start), 0.0), 2.0 * DIAMOND, 2.0 * DIAMOND)
        } else {
            let (from, to) = (scale.x(slot.start), scale.x(slot.finish));
            let width = (to - from).max(NARROWEST);
            Rect::new(f64::midpoint(from, to) - width / 2.0, -BAR / 2.0, width, BAR)
        };
        let content = Content {
            name: &node.title,
            dates: writer.dates(*slot),
            is_highlighted: node.highlighted,
            meaning: diagram.legend.highlight.as_deref().filter(|_| node.highlighted),
            description: node.description.as_deref(),
        };
        let label = Placed::new(&content, area, sides, fonts);
        let height = lowest.max((label.height(area) + 2.0 * PADDING).ceil());
        let middle = y + height / 2.0;
        let area = Rect { y: label.bar_middle(area, middle) - area.height / 2.0, ..area };
        rows.push(Row { slot: *slot, middle, area, label, before: writer.before(task) });
        y += height;
    }
    (rows, titles, y)
}

/// What a schedule says in words.
struct Writer<'a> {
    diagram: &'a Diagram,
    schedule: &'a Schedule,
    words: &'static Words,
    common: Common,
    /// Whether every task takes whole weeks.
    is_whole: bool,
}

impl<'a> Writer<'a> {
    fn new(diagram: &'a Diagram, schedule: &'a Schedule) -> Self {
        let dates: Vec<Dates> = schedule.slots.iter().map(|slot| schedule.calendar.dates(slot.days())).collect();
        let is_whole = schedule.slots.iter().all(|slot| slot.start % WEEK == 0 && slot.finish % WEEK == 0);
        let common = Common::of(&dates, diagram.language);
        Self { diagram, schedule, words: diagram.language.words(), common, is_whole }
    }

    /// The first and the last day. Without a calendar, their ranks, or the ranks of the weeks when they are whole.
    fn days(&self, (first, last): (i64, i64)) -> String {
        if self.schedule.calendar.is_dated() {
            return self.common.write(self.schedule.calendar.dates((first, last)));
        }
        let (unit, length) = if self.is_whole { (self.words.week, WEEK) } else { (self.words.day, 1) };
        match (first / length + 1, last / length + 1) {
            (first, last) if first == last => format!("{} {first}", unit[0]),
            (first, last) => format!("{} {first} {} {last}", unit[1], self.words.to),
        }
    }

    /// The days of a task, and how long it can be late.
    fn dates(&self, slot: Slot) -> String {
        let days = self.days(slot.days());
        if slot.is_critical() {
            return days;
        }
        format!("{days}, {} {}", self.count(slot.slack), self.words.of_slack)
    }

    /// From the first day of these tasks to the last one.
    fn span(&self, slots: &[Slot]) -> String {
        let first = slots.iter().map(|slot| slot.days().0).min();
        let last = slots.iter().map(|slot| slot.days().1).max();
        self.days(first.zip(last).expect("a section has a task"))
    }

    /// The day when everything is finished, or the time it takes without a calendar.
    fn end(&self) -> String {
        let Schedule { slots, calendar, .. } = self.schedule;
        if calendar.is_dated() {
            let last = slots.iter().map(|slot| slot.days().1).max().unwrap_or(0);
            let at = calendar.morning(last);
            return format!("{} {}", calendar::short_day(at, self.words), calendar::year_of(at));
        }
        self.count(self.schedule.end())
    }

    /// `3 days`, `1 week`.
    fn count(&self, days: i64) -> String {
        let is_whole = self.is_whole && days % WEEK == 0;
        let (unit, count) = if is_whole { (self.words.week, days / WEEK) } else { (self.words.day, days) };
        format!("{count} {}", unit[usize::from(count > 1)].to_lowercase())
    }

    /// The legend tells the two forms of a bar apart, when there are two.
    fn signs(&self) -> Vec<Sign<'static>> {
        if self.schedule.slots.iter().all(|slot| slot.is_critical()) {
            return Vec::new();
        }
        let with_slack = if self.is_whole { self.words.with_slack } else { self.words.with_slack_in_days };
        vec![
            Sign { draw: |canvas, at| draw_bar(canvas, sample(at), true), meaning: self.words.critical_path },
            Sign { draw: |canvas, at| draw_bar(canvas, sample(at), false), meaning: with_slack },
        ]
    }

    /// The names of the tasks that it waits for, in the order of the source.
    fn before(&self, task: usize) -> Option<String> {
        let mut before: Vec<usize> =
            self.schedule.links.iter().filter(|link| link.1 == task).map(|link| link.0).collect();
        before.sort_unstable();
        let names: Vec<String> = before.into_iter().map(|task| self.name(task)).collect();
        (!names.is_empty()).then(|| format!("{} {}", self.words.after, names.join(", ")))
    }

    /// The name of a task, with its section when another task has the same one.
    fn name(&self, task: usize) -> String {
        let plan = &self.diagram.plan;
        let title = |task: usize| &self.diagram.nodes[plan.tasks[task].node].title;
        let is_shared = (0..plan.tasks.len()).any(|other| other != task && title(other) == title(task));
        let section = plan.sections.iter().rev().find(|(_, first)| *first <= task).filter(|_| is_shared);
        section.map_or_else(|| title(task).clone(), |(section, _)| format!("{} ({section})", title(task)))
    }
}

/// What the schedule ends with: the row to see first, a milestone, the only task that finishes last, or the whole of it.
fn last<'a>(diagram: &'a Diagram, schedule: &Schedule) -> &'a str {
    let tasks = diagram.plan.tasks.iter().zip(&schedule.slots);
    let tasks: Vec<(&Node, &Slot)> = tasks
        .filter(|(_, slot)| slot.finish == schedule.end())
        .map(|(task, slot)| (&diagram.nodes[task.node], slot))
        .collect();
    let highlighted = tasks.iter().find(|(node, _)| node.highlighted);
    let milestone = || tasks.iter().rev().find(|(_, slot)| slot.is_milestone());
    let only = || tasks.first().filter(|_| tasks.len() == 1);
    let found = highlighted.or_else(milestone).or_else(only);
    found.map_or(diagram.language.words().end, |(node, _)| &node.title)
}

fn sample(at: Point) -> Rect {
    Rect::new(at.x, at.y - BAR / 2.0, SIGN_WIDTH, BAR)
}

fn draw_bar(canvas: &mut Canvas, area: Rect, is_critical: bool) {
    let theme = canvas.theme;
    let radius = RADIUS.min(area.width / 2.0);
    if is_critical {
        canvas.rect(area, radius, &theme.accent, None);
    } else if area.width > 2.0 * OUTLINE {
        canvas.rect(area.inflate(-OUTLINE / 2.0), radius, &theme.shape, Some((&theme.link, OUTLINE)));
    } else {
        canvas.rect(area, radius, &theme.link, None);
    }
}

fn draw_diamond(canvas: &mut Canvas, area: Rect, is_critical: bool) {
    let theme = canvas.theme;
    let Point { x, y } = area.center();
    let path = |half: f64| format!("M{} {}l{half} {half}l-{half} {half}l-{half} -{half}Z", num(x), num(y - half));
    if is_critical {
        canvas.path(&path(DIAMOND), &theme.accent, None);
    } else {
        canvas.path(&path(DIAMOND - 1.0), &theme.canvas, Some((&theme.link, 1.5)));
    }
}
