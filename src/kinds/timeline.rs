//! Timelines: periods as thick parts of a line, events as pins planted on it, on a scale proportional to time.
//!
//! What a period covers is always exact. Periods that overlap are on several lines, and only them.

mod language;
mod place;

use super::Kind;
use crate::diagnostic::Result;
use crate::geometry::{Point, Rect, Size};
use crate::model::{Diagram, Node, Role, Section};
use crate::shapes::ceil8;
use crate::svg::{Anchor, Canvas, MARGIN, num};
use crate::text::{Fonts, GROUP_TITLE};
use crate::theme::Theme;
use crate::time::axis::Axis;
use crate::time::calendar::{self, Common, Dates, Precision};
use crate::time::label::{DETAIL, Label, NAME, Tone};
use crate::time::scale::{self, CLOSE, Mark, Scale};
use crate::words::Words;
use language::GRAMMAR;
use place::{Item, Place};

pub static KIND: Kind = Kind {
    name: "timeline",
    help: "Events and periods, on a scale proportional to time",
    page: include_str!("../../docs/kinds/timeline.md"),
    grammar: GRAMMAR,
    render: Some(render),
    ..Kind::GRAPH
};

/// Width of the scale, up to 10 entries and from 22 on.
const WIDTHS: (f64, f64) = (1104.0, 1504.0);
/// Widest text of an entry.
const TEXT_LIMIT: f64 = 248.0;
/// Between two texts that share a pin.
const STACK_GAP: f64 = 10.0;

/// The head of a pin, and its middle over the line.
const HEAD: f64 = 5.5;
const STRONG_HEAD: f64 = 7.0;
const STEM: f64 = 19.0;
const STEM_WIDTH: f64 = 1.75;
/// Between the line and the first text over it.
const OVER: f64 = 34.0;

/// Height of a bar, and of one that is too short to be as high.
const BAR: f64 = 10.0;
const LOW_BAR: f64 = 4.0;
/// From this width on, a bar shows how long it lasts.
const TELLING: f64 = 20.0;
/// A narrower one cannot be seen: its stem alone says where it is.
const VISIBLE: f64 = 2.0;
/// Between the line and the first text under it.
const UNDER: f64 = 13.0;
/// The same, when a stem goes to this text.
const UNDER_STEM: f64 = 20.0;
/// Two periods that follow each other are told apart by this space.
const SEAM: f64 = 2.0;

/// The column of the titles of the sections: their widest line, and the space before the scale.
const TITLE_LIMIT: f64 = 176.0;
const TITLE_GAP: f64 = 32.0;
/// Above and under the content of a section, then between two of its lines.
const SECTION_GAP: f64 = 24.0;
const LINE_GAP: f64 = 30.0;

/// Events too close to have a pin each: they share one, in the order of time.
struct Pin {
    /// The middle of the first one and of the last one.
    from: f64,
    to: f64,
    is_highlighted: bool,
    label: Label,
}

impl Pin {
    fn x(&self) -> f64 {
        f64::midpoint(self.from, self.to)
    }
}

/// A period: what it covers, and its text.
struct Bar {
    from: f64,
    to: f64,
    is_highlighted: bool,
    label: Label,
}

impl Bar {
    fn middle(&self) -> f64 {
        f64::midpoint(self.from, self.to)
    }

    fn is_telling(&self) -> bool {
        self.to - self.from >= TELLING
    }

    /// Its text stays under it, or in contact with its stem.
    fn item(&self) -> Item {
        let size = self.label.size;
        let (from, to) = (self.from, self.to - size.width);
        let range = if from <= to { (from, to) } else { (self.middle() - size.width, self.middle()) };
        Item { anchor: self.middle(), range, size }
    }
}

/// Periods that follow each other, once their texts have a place.
struct Lane {
    y: f64,
    bars: Vec<(Bar, Place)>,
}

/// A section, once everything in it has a place.
struct Part {
    title: Vec<String>,
    top: f64,
    bottom: f64,
    /// The events, over the first line.
    pins: Vec<(Pin, Place)>,
    lanes: Vec<Lane>,
}

fn render(diagram: &Diagram, theme: &Theme, fonts: &Fonts) -> Result<String> {
    let mut canvas = Canvas::new(theme, fonts);
    let content = ceil8(WIDTHS.0 + (WIDTHS.1 - WIDTHS.0) * diagram.crowding());
    let (width, top) = canvas.header(diagram, content);
    // Room on the right of each entry for its text is only needed in a crowd.
    let (axis, parts) = [false, true]
        .into_iter()
        .find_map(|has_room| lay_out(diagram, (width, top), has_room, fonts))
        .expect("texts on stairs always fit");
    axis.draw_names(&mut canvas, top);
    let bottom = parts.last().map_or(top, |part| part.bottom);
    for part in &parts {
        draw(&mut canvas, &axis, part);
    }
    Ok(canvas.finish(diagram, Size { width, height: (bottom + MARGIN - SECTION_GAP / 2.0).ceil() }))
}

/// Places everything between the margins of a drawing of this `width`, from `top` down. Nothing when a text has no
/// place, which cannot be when the scale keeps some room on the right of each entry.
fn lay_out(diagram: &Diagram, (width, top): (f64, f64), has_room: bool, fonts: &Fonts) -> Option<(Axis, Vec<Part>)> {
    let entries = || diagram.sections.iter().flat_map(|section| &section.entries);
    let dates: Vec<Dates> = entries().map(|entry| entry.1).collect();
    let writer = Writer { common: Common::of(&dates, diagram.language), words: diagram.language.words(), fonts };
    let titles: Vec<Vec<String>> = (diagram.sections.iter())
        .map(|section| {
            section.title.as_ref().map(|title| fonts.wrap(title, GROUP_TITLE, TITLE_LIMIT)).unwrap_or_default()
        })
        .collect();
    let column = titles.iter().map(|lines| fonts.widest(lines, GROUP_TITLE)).fold(0.0, f64::max);
    let left = if column > 0.0 { (MARGIN + column + TITLE_GAP).ceil() } else { MARGIN };
    let marks: Vec<Mark> = entries()
        .map(|&(node, dates)| {
            let node = &diagram.nodes[node];
            let room = if has_room { writer.label(node, dates, true).size.width } else { 0.0 };
            Mark { from: dates.from.start, to: dates.to.end, is_instant: node.role == Role::Event, room }
        })
        .collect();
    let finest = scale::finest(dates.iter().flat_map(|dates| [dates.from, dates.to]));
    let axis = Axis::new(Scale::new(&marks, finest, width - MARGIN - left), left, diagram);

    let mut y = top + axis.height();
    let mut parts = Vec::new();
    for (section, title) in diagram.sections.iter().zip(titles) {
        let part = part(diagram, section, title, (&axis, y), &writer, has_room)?;
        y = part.bottom;
        parts.push(part);
    }
    Some((axis, parts))
}

fn part(
    diagram: &Diagram,
    section: &Section,
    title: Vec<String>,
    (axis, top): (&Axis, f64),
    writer: &Writer,
    has_room: bool,
) -> Option<Part> {
    let sides = (axis.left, axis.right());
    let place = |items: &[Item]| place::place(items, sides).or_else(|| has_room.then(|| place::stairs(items, sides)));
    let entries = section.entries.iter().map(|&(node, dates)| (&diagram.nodes[node], dates));
    let (events, periods): (Vec<_>, Vec<_>) = entries.partition(|(node, _)| node.role == Role::Event);

    let pins = pins(events, axis, writer);
    let items: Vec<Item> = (pins.iter())
        .map(|pin| {
            let size = pin.label.size;
            Item { anchor: pin.x(), range: (pin.x() - size.width, pin.x()), size }
        })
        .collect();
    let places = place(&items)?;
    let over = places.iter().zip(&items).map(|(place, item)| OVER + place.rise + item.size.height);
    let title_height = GROUP_TITLE.line_height * title.len() as f64;
    let mut y = top + SECTION_GAP + over.fold(title_height / 2.0, f64::max).ceil();
    let pins = pins.into_iter().zip(places).collect();

    let mut lanes = Vec::new();
    let mut bottom = y + title_height / 2.0;
    for bars in lanes_of(periods, axis, writer) {
        if !lanes.is_empty() {
            y = bottom + LINE_GAP;
        }
        let items: Vec<Item> = bars.iter().map(Bar::item).collect();
        let places = place(&items)?;
        let is_told = |(bar, place): (&Bar, &Place)| bar.is_telling() && place.level == 0;
        let under = if bars.iter().zip(&places).all(is_told) { UNDER } else { UNDER_STEM };
        let places: Vec<Place> = places.into_iter().map(|place| Place { rise: under + place.rise, ..place }).collect();
        let ends = places.iter().zip(&items).map(|(place, item)| y + place.rise + item.size.height);
        bottom = ends.fold(bottom, f64::max);
        lanes.push(Lane { y, bars: bars.into_iter().zip(places).collect() });
    }
    if lanes.is_empty() {
        lanes.push(Lane { y, bars: Vec::new() });
    }
    Some(Part { title, top, bottom: bottom + SECTION_GAP, pins, lanes })
}

/// The events, together when they are too close to be told apart.
fn pins(events: Vec<(&Node, Dates)>, axis: &Axis, writer: &Writer) -> Vec<Pin> {
    let place = |(node, dates): (_, Dates)| (axis.x(scale::middle(dates.from.start, dates.to.end)), node, dates);
    let mut events: Vec<(f64, &Node, Dates)> = events.into_iter().map(place).collect();
    events.sort_by(|a, b| a.0.total_cmp(&b.0));
    let pin = |events: &[(f64, &Node, Dates)]| {
        let mut label = Label::default();
        for (_, node, dates) in events {
            label.stack(writer.label(node, *dates, true), STACK_GAP);
        }
        let is_highlighted = events.iter().any(|(_, node, _)| node.highlighted);
        Pin { from: events[0].0, to: events[events.len() - 1].0, is_highlighted, label }
    };
    events.chunk_by(|a, b| b.0 - a.0 < CLOSE).map(pin).collect()
}

/// Puts each period on the first line where nothing else happens at the same time.
fn lanes_of(mut periods: Vec<(&Node, Dates)>, axis: &Axis, writer: &Writer) -> Vec<Vec<Bar>> {
    periods.sort_by_key(|(_, dates)| (dates.from.start, -dates.to.end));
    let mut lanes: Vec<(i64, Vec<Bar>)> = Vec::new();
    for (node, dates) in periods {
        let (from, to) = (axis.x(dates.from.start), axis.x(dates.to.end));
        let is_telling = to - from >= TELLING;
        let bar = Bar { from, to, is_highlighted: node.highlighted, label: writer.label(node, dates, is_telling) };
        // Two stems need some space too.
        let is_free = |(end, bars): &&mut (i64, Vec<Bar>)| {
            *end <= dates.from.start && bars.last().is_none_or(|last| bar.middle() - last.middle() >= CLOSE)
        };
        match lanes.iter_mut().find(is_free) {
            Some((end, bars)) => {
                *end = dates.to.end;
                bars.push(bar);
            }
            None => lanes.push((dates.to.end, vec![bar])),
        }
    }
    lanes.into_iter().map(|(_, bars)| bars).collect()
}

/// Writes the texts of the entries.
struct Writer<'a> {
    common: Common,
    words: &'static Words,
    fonts: &'a Fonts,
}

impl Writer<'_> {
    /// The title, the dates and the description. A bar that is too short to show how long it lasts has it in words.
    fn label(&self, node: &Node, dates: Dates, is_telling: bool) -> Label {
        let mut label = Label::default();
        let mut write = |text: &str, style, tone| label.write(text, style, tone, TEXT_LIMIT, self.fonts);
        write(&node.title, NAME, if node.highlighted { Tone::Accent } else { Tone::Ink });
        let mut date = self.common.write(dates);
        // Two times of a day, two years or two months say it well enough.
        if !is_telling && dates.from.precision == Precision::Day {
            date = format!("{date}, {}", calendar::duration(dates.from.start, dates.to.end, self.words));
        }
        write(&date, DETAIL, Tone::Secondary);
        node.description.iter().for_each(|text| write(text, DETAIL, Tone::Secondary));
        node.icon.iter().for_each(|icon| label.put_icon(icon));
        label
    }
}

fn draw(canvas: &mut Canvas, axis: &Axis, part: &Part) {
    let theme = canvas.theme;
    let rule = format!("M{MARGIN} {}H{}", num(part.top), num(axis.right()));
    canvas.path(&rule, "none", Some((&theme.frame, 1.5)));
    let line = part.lanes[0].y;
    let first = line - GROUP_TITLE.line_height * part.title.len().saturating_sub(1) as f64 / 2.0 + 7.5;
    canvas.lines(&part.title, Point::new(MARGIN, first), GROUP_TITLE, &theme.ink, Anchor::Start);

    for (rank, lane) in part.lanes.iter().enumerate() {
        let is_near = |x: f64, from: f64, to: f64| x > from - 4.0 && x < to + 4.0;
        let is_hidden = |x: f64| {
            lane.bars.iter().any(|(bar, _)| is_near(x, bar.from, bar.to))
                || rank == 0 && part.pins.iter().any(|(pin, _)| is_near(x, pin.x(), pin.x()))
        };
        axis.draw_line(canvas, lane.y, is_hidden);
        draw_bars(canvas, lane);
    }
    for (pin, place) in &part.pins {
        draw_pin(canvas, pin, *place, line);
    }
}

fn draw_bars(canvas: &mut Canvas, Lane { y, bars }: &Lane) {
    let theme = canvas.theme;
    for (rank, (bar, place)) in bars.iter().enumerate() {
        let color = if bar.is_highlighted { &theme.accent } else { &theme.unchanged };
        let width = bar.to - bar.from;
        if !bar.is_telling() || place.level > 0 {
            let color = if bar.is_highlighted { color } else { &theme.lifeline };
            let stem = format!("M{} {}V{}", num(bar.middle()), num(*y), num(y + place.rise - 2.0));
            canvas.path(&stem, "none", Some((color, STEM_WIDTH)));
        }
        if width >= VISIBLE {
            let height = (width / 2.0).clamp(LOW_BAR, BAR);
            canvas.rect(Rect::new(bar.from, y - height / 2.0, width, height), 0.0, color, None);
        }
        if rank > 0 && bar.from - bars[rank - 1].0.to < SEAM && width >= BAR {
            canvas.rect(Rect::new(bar.from - SEAM / 2.0, y - BAR / 2.0, SEAM, BAR), 0.0, &theme.canvas, None);
        }
        bar.label.draw(canvas, Point::new(place.x, y + place.rise), side(bar.middle(), *place, bar.label.size));
    }
}

fn draw_pin(canvas: &mut Canvas, pin: &Pin, place: Place, line: f64) {
    let theme = canvas.theme;
    let (color, head) = if pin.is_highlighted { (&theme.accent, STRONG_HEAD) } else { (&theme.link, HEAD) };
    let x = pin.x();
    let bottom = line - OVER - place.rise;
    let top = if place.level > 0 { bottom + 2.0 } else { line - STEM };
    canvas.path(&format!("M{} {}V{}", num(x), num(line), num(top)), "none", Some((color, STEM_WIDTH)));
    let area = Rect::new(pin.from - head, line - STEM - head, pin.to - pin.from + 2.0 * head, 2.0 * head);
    canvas.rect(area, head, color, None);
    let size = pin.label.size;
    pin.label.draw(canvas, Point::new(place.x, bottom - size.height), side(x, place, size));
}

/// The side of a text that its stem touches, or its middle.
fn side(stem: f64, place: Place, size: Size) -> Anchor {
    match (stem - place.x) / size.width {
        near if near < 0.3 => Anchor::Start,
        near if near > 0.7 => Anchor::End,
        _ => Anchor::Middle,
    }
}
