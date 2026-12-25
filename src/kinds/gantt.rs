//! Gantt charts: tasks as bars on a scale proportional to time, whose dates follow from their durations and dependencies.
//!
//! The names and the dates stand in columns of their own, so that nothing is written where the links go.

mod language;
mod routing;
mod schedule;

use super::Kind;
use crate::diagnostic::Result;
use crate::geometry::{Point, Rect, Size};
use crate::model::{Diagram, Node};
use crate::shapes::ceil8;
use crate::svg::{Anchor, Canvas, Link, MARGIN, SIGN_WIDTH, Sign, num};
use crate::text::{Fonts, GROUP_TITLE, Style, Weight};
use crate::theme::Theme;
use crate::time::axis::Axis;
use crate::time::calendar::{self, Common, DAY, Dates};
use crate::time::scale::Scale;
use crate::words::Language;
use language::GRAMMAR;
pub use language::Plan;
use routing::{Plot, Shape, snap};
use schedule::{Schedule, Slot, WEEK};

pub static KIND: Kind = Kind {
    name: "gantt",
    page: include_str!("../../docs/kinds/gantt.md"),
    grammar: GRAMMAR,
    render: Some(render),
    ..Kind::GRAPH
};

const NAME: Style = Style { size: 19.0, weight: Weight::SemiBold, line_height: 24.0 };
const DATE: Style = Style { size: 17.0, weight: Weight::Medium, line_height: 23.0 };
const DESCRIPTION: Style = Style { size: 17.0, weight: Weight::Regular, line_height: 23.0 };
const COLUMN: Style = Style { size: 17.0, weight: Weight::SemiBold, line_height: 24.0 };

/// Width of the drawing, up to 10 tasks and from 22 on.
const WIDTHS: (f64, f64) = (1104.0, 1504.0);
const NAME_LIMIT: f64 = 280.0;
const COLUMN_GAP: f64 = 24.0;
/// Between the dates and the scale: the links that reach the first bars go there.
const PLOT_GAP: f64 = 44.0;
/// Above and under the text of a row.
const PADDING: f64 = 10.0;
/// Between the scale and the first row.
const UNDER_AXIS: f64 = 8.0;
/// From this height of the rows on, the scale is repeated under them.
const TALL: f64 = 800.0;

const OUTLINE: f64 = 1.5;
const RULE: f64 = 1.0;
/// The narrowest bar, when a day is thinner than this.
const NARROWEST: f64 = 8.0;
/// The mark that ends a slack.
const SLACK_END: f64 = 8.0;
/// Around the highlighted shape: a clear space, then an outline.
const RING_GAP: f64 = 3.0;
const RING: f64 = 2.0;
/// The points of a diamond are further from its outline than its sides.
const POINT: f64 = 1.5;

const LINK: f64 = 1.5;
const CRITICAL_LINK: f64 = 2.5;
const BEND: f64 = 5.0;
/// Between the tip of a link and what it points to.
const TOUCH: f64 = 2.0;

/// The measures that shrink from 6 tasks to 30.
struct Measures {
    row: f64,
    bar: f64,
    radius: f64,
    section: f64,
}

impl Measures {
    fn of(count: usize) -> Self {
        let crowding = ((count as f64 - 6.0) / 24.0).clamp(0.0, 1.0);
        let between = |most: f64, least: f64| (most + (least - most) * crowding).round();
        // The middle of a bar is on a whole unit.
        let even = |most: f64, least: f64| 2.0 * between(most / 2.0, least / 2.0);
        Self {
            row: even(64.0, 44.0),
            bar: even(20.0, 16.0),
            radius: between(routing::CORNER, 3.0),
            section: even(56.0, 48.0),
        }
    }

    /// A bar from its first moment to its last one, or a diamond on them. `latest` is when it can finish.
    fn shape(&self, slot: Slot, [from, to, latest]: [f64; 3], middle: f64) -> Shape {
        let is_diamond = slot.is_milestone();
        let half_height = self.bar / 2.0 + if is_diamond { 2.0 } else { 0.0 };
        let (left, right) =
            if is_diamond { (from - half_height, from + half_height) } else { (from, to.max(from + NARROWEST)) };
        let slack = (!slot.is_critical()).then_some(latest);
        Shape { left, right, middle, half_height, is_diamond, slack }
    }
}

/// A task in its row.
struct Row<'a> {
    node: &'a Node,
    name: Vec<String>,
    description: Vec<String>,
    dates: String,
    top: f64,
    height: f64,
    shape: Shape,
    is_critical: bool,
}

impl Row<'_> {
    fn middle(&self) -> f64 {
        self.top + self.height / 2.0
    }

    /// From the edge of the shape to the middle of its ring, if it has one.
    fn ring(&self) -> f64 {
        let away = RING_GAP + RING / 2.0;
        if !self.node.highlighted {
            0.0
        } else if self.shape.is_diamond {
            POINT * away
        } else {
            away
        }
    }

    /// What the links go around and point to.
    fn obstacle(&self) -> Shape {
        let Shape { left, right, half_height, .. } = self.shape;
        let around = if self.node.highlighted { self.ring() + RING / 2.0 } else { 0.0 };
        Shape {
            left: snap(left - around),
            right: snap(right + around),
            half_height: half_height + around,
            ..self.shape
        }
    }
}

/// The title of a section, over its rows.
struct Band {
    title: Vec<String>,
    top: f64,
    height: f64,
}

fn render(diagram: &Diagram, theme: &Theme, fonts: &Fonts) -> Result<String> {
    let schedule = Schedule::new(diagram)?;
    let mut canvas = Canvas::new(theme, fonts);
    let content = ceil8(WIDTHS.0 + (WIDTHS.1 - WIDTHS.0) * diagram.crowding());
    let (width, top) = canvas.header_of(diagram, content, &signs(diagram, &schedule));

    let columns = Columns::new(diagram, &schedule, fonts);
    let table = Table::new(diagram, &schedule, columns, (top, width - MARGIN), fonts);
    table.draw_background(&mut canvas, &schedule);
    table.draw_links(&mut canvas, &schedule);
    for row in &table.rows {
        draw_shape(&mut canvas, row, table.measures.radius);
        draw_text(&mut canvas, row, table.dates_right);
    }
    let height = table.bottom + if table.is_tall() { table.axis.height() } else { 0.0 } + MARGIN;
    Ok(canvas.finish(diagram, Size { width, height }))
}

/// What is written on the left of the scale.
struct Columns<'a> {
    nodes: Vec<&'a Node>,
    names: Vec<Vec<String>>,
    descriptions: Vec<Vec<String>>,
    dates: Vec<String>,
    /// Where the dates end.
    right: f64,
}

impl<'a> Columns<'a> {
    fn new(diagram: &'a Diagram, schedule: &Schedule, fonts: &Fonts) -> Self {
        let nodes: Vec<&Node> = diagram.plan.tasks.iter().map(|task| &diagram.nodes[task.node]).collect();
        let names: Vec<_> = nodes.iter().map(|node| fonts.wrap(&node.title, NAME, NAME_LIMIT)).collect();
        let description =
            |node: &&Node| node.description.iter().flat_map(|text| wrap_description(text, fonts)).collect();
        let descriptions: Vec<Vec<String>> = nodes.iter().map(description).collect();
        let words = diagram.language.words();
        let dates = written_dates(schedule, diagram.language);
        let widest = |texts: &[Vec<String>], style| texts.iter().map(|t| fonts.widest(t, style)).fold(0.0, f64::max);
        let name = widest(&names, NAME).max(widest(&descriptions, DESCRIPTION)).max(fonts.width(words.task, COLUMN));
        let date = fonts.widest(&dates, DATE).max(fonts.width(words.dates, COLUMN));
        let right = (MARGIN + name + COLUMN_GAP + date).ceil();
        Self { nodes, names, descriptions, dates, right }
    }
}

fn wrap_description(text: &str, fonts: &Fonts) -> Vec<String> {
    fonts.wrap(text, DESCRIPTION, NAME_LIMIT)
}

/// The rows and the scale, once everything has its place.
struct Table<'a> {
    axis: Axis,
    rows: Vec<Row<'a>>,
    bands: Vec<Band>,
    measures: Measures,
    dates_right: f64,
    /// Where the scale starts, then the rows, and where they stop.
    top: f64,
    rows_top: f64,
    bottom: f64,
}

impl<'a> Table<'a> {
    fn new(
        diagram: &'a Diagram,
        schedule: &Schedule,
        columns: Columns<'a>,
        (top, right): (f64, f64),
        fonts: &Fonts,
    ) -> Self {
        let plan = &diagram.plan;
        let measures = Measures::of(plan.tasks.len());
        let moments: Vec<_> = (0..plan.tasks.len()).map(|task| schedule.moments(task)).collect();
        let end = moments.iter().map(|moments| moments[1]).max().unwrap_or(0);
        let left = columns.right + PLOT_GAP;
        let scale = Scale::of_days((plan.start.unwrap_or(0), end), schedule.calendar.is_dated(), right - left);
        let axis = Axis::new(scale, left, diagram);

        let rows_top = top + axis.height() + UNDER_AXIS;
        let (mut rows, mut bands) = (Vec::new(), Vec::new());
        let mut y = rows_top;
        let mut sections = plan.sections.iter().peekable();
        let texts = columns.names.into_iter().zip(columns.descriptions).zip(columns.dates);
        for (task, ((name, description), dates)) in texts.enumerate() {
            if let Some((title, _)) = sections.next_if(|(_, first)| *first == task) {
                let title = fonts.wrap(title, GROUP_TITLE, columns.right - MARGIN);
                let height = measures.section + GROUP_TITLE.line_height * (title.len() - 1) as f64;
                bands.push(Band { title, top: y, height });
                y += height;
            }
            let slot = schedule.slots[task];
            let height = measures.row.max(2.0 * (text_height(&name, &description) / 2.0 + PADDING).ceil());
            let shape = measures.shape(slot, moments[task].map(|at| axis.x(at)), y + height / 2.0);
            let (node, is_critical) = (columns.nodes[task], slot.is_critical());
            rows.push(Row { node, name, description, dates, top: y, height, shape, is_critical });
            y += height;
        }
        Self { axis, rows, bands, measures, dates_right: columns.right, top, rows_top, bottom: y }
    }

    fn is_tall(&self) -> bool {
        self.bottom - self.rows_top >= TALL
    }

    /// The scale, the graduations, the rules between the rows and the titles.
    fn draw_background(&self, canvas: &mut Canvas, schedule: &Schedule) {
        let theme = canvas.theme;
        draw_grid(canvas, &self.axis, (self.rows_top - UNDER_AXIS, self.bottom), schedule);
        self.axis.draw(canvas, self.top);
        if self.is_tall() {
            self.axis.draw(canvas, self.bottom);
        }
        let words = self.axis.words;
        let level = self.top + self.axis.height() - 11.0;
        canvas.text(words.task, Point::new(MARGIN, level), COLUMN, &theme.secondary, Anchor::Start);
        canvas.text(words.dates, Point::new(self.dates_right, level), COLUMN, &theme.secondary, Anchor::End);

        let right = num(self.axis.right());
        let rule = |canvas: &mut Canvas, y: f64, color: &str| {
            canvas.path(&format!("M{MARGIN} {}H{right}", num(y)), "none", Some((color, RULE)));
        };
        for y in self.rows.iter().map(|row| row.top).chain([self.bottom]) {
            rule(canvas, y, &theme.frame);
        }
        for Band { title, top, height } in &self.bands {
            rule(canvas, *top, &theme.outline);
            let first = top + height / 2.0 + 7.5 - GROUP_TITLE.line_height * (title.len() - 1) as f64 / 2.0;
            canvas.lines(title, Point::new(MARGIN, first), GROUP_TITLE, &theme.ink, Anchor::Start);
        }
    }

    /// The slacks, then the dependencies, where the critical path goes over the rest.
    fn draw_links(&self, canvas: &mut Canvas, schedule: &Schedule) {
        for row in &self.rows {
            if let Some(end) = row.shape.slack {
                draw_slack(canvas, row.shape.right, end, row.middle());
            }
        }
        let left = self.axis.left;
        let plot = Plot {
            left: left - routing::MARGIN,
            right: self.axis.right() + 0.75 * MARGIN,
            graduations: self.axis.scale.ticks(self.axis.words).iter().map(|tick| left + tick.from).collect(),
        };
        let shapes: Vec<Shape> = self.rows.iter().map(Row::obstacle).collect();
        let lines = routing::route(&shapes, &schedule.links, &plot);
        for is_critical in [false, true] {
            let links = schedule.links.iter().zip(&lines);
            let links = links.filter(|(link, _)| schedule.is_critical(**link) == is_critical);
            draw_lines(canvas, links.map(|(_, line)| line.as_slice()), is_critical);
        }
    }
}

/// What the legend explains: only what the drawing shows, and the critical path only when some task is out of it.
fn signs<'d>(diagram: &'d Diagram, schedule: &Schedule) -> Vec<Sign<'d>> {
    let words = diagram.language.words();
    let mut signs = Vec::new();
    if schedule.slots.iter().any(|slot| !slot.is_critical()) {
        signs.push(Sign { draw: |canvas, at| draw_sample(canvas, at, false), meaning: words.critical_path });
        signs.push(Sign { draw: |canvas, at| draw_slack(canvas, at.x, at.x + SIGN_WIDTH, at.y), meaning: words.slack });
    }
    let highlight = diagram.legend.highlight.as_deref();
    signs.extend(highlight.map(|meaning| Sign { draw: |canvas, at| draw_sample(canvas, at, true), meaning }));
    signs
}

/// A bar of the critical path in the legend, or the ring of the highlight.
fn draw_sample(canvas: &mut Canvas, at: Point, highlighted: bool) {
    let theme = canvas.theme;
    let area = Rect::new(at.x, at.y - 8.0, SIGN_WIDTH, 16.0);
    if highlighted {
        canvas.rect(area.inflate(-RING / 2.0), 5.0, &theme.canvas, Some((&theme.accent, RING)));
    } else {
        canvas.rect(area, 3.0, &theme.link, None);
    }
}

/// The dates of each task. Without a calendar, its days, or its weeks when every task lasts whole ones.
fn written_dates(schedule: &Schedule, language: Language) -> Vec<String> {
    let days: Vec<(i64, i64)> = schedule.slots.iter().map(|slot| slot.days()).collect();
    if schedule.calendar.is_dated() {
        let dates: Vec<Dates> = days.into_iter().map(|days| schedule.calendar.dates(days)).collect();
        let common = Common::of(&dates, language);
        return dates.into_iter().map(|dates| common.write(dates)).collect();
    }
    let words = language.words();
    let is_whole = schedule.slots.iter().all(|slot| slot.start % WEEK == 0 && slot.finish % WEEK == 0);
    let (unit, length) = if is_whole { (words.week, WEEK) } else { (words.day, 1) };
    days.into_iter()
        .map(|(first, last)| (first / length + 1, last / length + 1))
        .map(|(first, last)| {
            if first == last {
                format!("{} {first}", unit[0])
            } else {
                format!("{} {first} {} {last}", unit[1], words.to)
            }
        })
        .collect()
}

/// The graduations behind the rows, and the weekends when each day can be seen.
fn draw_grid(canvas: &mut Canvas, axis: &Axis, (top, bottom): (f64, f64), schedule: &Schedule) {
    let theme = canvas.theme;
    if schedule.calendar.is_dated() && axis.scale.shows_days() {
        let first = schedule.calendar.dates((0, 0)).from.start;
        let saturdays = (0..).map(|week| calendar::week_start(first) + week * calendar::WEEK + 5 * DAY);
        let weekends = saturdays.map(|saturday| (axis.x(saturday), axis.x(saturday + 2 * DAY).min(axis.right())));
        for (from, to) in weekends.take_while(|(from, to)| from < to) {
            canvas.rect(Rect::new(from, top, to - from, bottom - top), 0.0, theme.group(0), None);
        }
    }
    let line = |x: f64| format!("M{} {}V{}", num(axis.left + x), num(top), num(bottom));
    let data: String = axis.scale.ticks(axis.words).iter().map(|tick| line(tick.from)).collect();
    canvas.path(&data, "none", Some((&theme.frame, RULE)));
}

/// How long a task can be late: a thin line up to the last moment when it can finish.
fn draw_slack(canvas: &mut Canvas, from: f64, to: f64, y: f64) {
    let data = format!("M{} {}H{}M{} {}v{SLACK_END}", num(from), num(y), num(to), num(to), num(y - SLACK_END / 2.0));
    canvas.path(&data, "none", Some((&canvas.theme.lifeline, OUTLINE)));
}

fn draw_shape(canvas: &mut Canvas, row: &Row, radius: f64) {
    let theme = canvas.theme;
    let Shape { left, right, middle, half_height, is_diamond, .. } = row.shape;
    let area = Rect::new(left, middle - half_height, right - left, 2.0 * half_height);
    let mut draw = |area: Rect, radius: f64, fill: &str, stroke: Option<(&str, f64)>| {
        if is_diamond {
            canvas.path(&diamond(area), fill, stroke);
        } else {
            canvas.rect(area, radius.min(area.width / 2.0), fill, stroke);
        }
    };
    if row.node.highlighted {
        draw(area.inflate(row.ring()), radius + row.ring(), &theme.canvas, Some((&theme.accent, RING)));
    }
    if row.is_critical {
        draw(area, radius, &theme.link, None);
    } else {
        draw(area.inflate(-OUTLINE / 2.0), radius - OUTLINE / 2.0, &theme.shape, Some((&theme.outline, OUTLINE)));
    }
}

fn diamond(area: Rect) -> String {
    let Point { x, y } = area.center();
    let (left, right) = (num(area.x), num(area.right()));
    format!("M{left} {}L{} {}L{right} {}L{} {}Z", num(y), num(x), num(area.y), num(y), num(x), num(area.bottom()))
}

fn text_height(name: &[String], description: &[String]) -> f64 {
    NAME.line_height * name.len() as f64 + DESCRIPTION.line_height * description.len() as f64
}

fn draw_text(canvas: &mut Canvas, row: &Row, dates_right: f64) {
    let theme = canvas.theme;
    let ink = if row.node.highlighted { &theme.accent } else { &theme.ink };
    let baseline = |style: Style| style.line_height / 2.0 + style.size * 0.36;
    let top = row.middle() - text_height(&row.name, &row.description) / 2.0;
    canvas.lines(&row.name, Point::new(MARGIN, top + baseline(NAME)), NAME, ink, Anchor::Start);
    let under = top + NAME.line_height * row.name.len() as f64 + baseline(DESCRIPTION);
    canvas.lines(&row.description, Point::new(MARGIN, under), DESCRIPTION, &theme.secondary, Anchor::Start);
    let level = Point::new(dates_right, row.middle() + DATE.size * 0.36);
    canvas.text(&row.dates, level, DATE, &theme.secondary, Anchor::End);
}

/// One path for all the lines, so that those which share their way are not drawn twice there.
fn draw_lines<'l>(canvas: &mut Canvas, lines: impl Iterator<Item = &'l [Point]>, is_critical: bool) {
    let theme = canvas.theme;
    let (color, width, length, half) =
        if is_critical { (&theme.link, CRITICAL_LINK, 10.0, 5.0) } else { (&theme.unchanged, LINK, 8.0, 4.0) };
    let (mut shafts, mut heads) = (String::new(), String::new());
    for line in lines {
        let mut corners = line.to_vec();
        let last = corners.len() - 1;
        let (before, end) = (corners[last - 1], corners[last]);
        let back = |by: f64| end.lerp(before, by / end.distance(before));
        let (tip, base) = (back(TOUCH), back(TOUCH + length));
        corners[last] = back(TOUCH + length - 1.0);
        shafts.push_str(&Link::plain(&corners, BEND, 0.5).data);
        let (dx, dy) = ((tip.x - base.x) / length * half, (tip.y - base.y) / length * half);
        let corner = |x: f64, y: f64| format!("{} {}", num(x), num(y));
        let (one, other) = (corner(base.x - dy, base.y + dx), corner(base.x + dy, base.y - dx));
        heads.push_str(&format!("M{}L{one}L{other}Z", corner(tip.x, tip.y)));
    }
    if !shafts.is_empty() {
        canvas.path(&shafts, "none", Some((color, width)));
        canvas.path(&heads, color, None);
    }
}
