//! Timelines: events as flags planted on a line, periods as bars under it, on a scale proportional to time.
//!
//! Every section has its own line and its own rows, and all of them share the scale.

pub mod calendar;
mod language;
mod scale;

use super::Kind;
use crate::geometry::{Point, Rect, Size};
use crate::model::{Diagram, Node, Role, Section};
use crate::shapes::ceil8;
use crate::svg::{Anchor, Canvas, MARGIN, OUTLINE_WIDTH, num};
use crate::text::{Fonts, GROUP_TITLE, Style, Weight};
use crate::theme::Theme;
use calendar::{Common, Dates};
use language::GRAMMAR;
use scale::{CLOSE, CUT, Mark, Scale, Tick};

pub static KIND: Kind = Kind { name: "timeline", grammar: GRAMMAR, render: Some(render), ..Kind::GRAPH };

const NAME: Style = Style { size: 19.0, weight: Weight::SemiBold, line_height: 24.0 };
const DATE: Style = Style { size: 17.0, weight: Weight::Medium, line_height: 23.0 };
const DESCRIPTION: Style = Style { size: 17.0, weight: Weight::Regular, line_height: 23.0 };
const GRADUATION: Style = Style { size: 17.0, weight: Weight::Regular, line_height: 24.0 };
const CONTEXT: Style = Style { size: 17.0, weight: Weight::SemiBold, line_height: 24.0 };

/// Width of the scale, up to 10 entries and from 22 on.
const WIDTHS: (f64, f64) = (1104.0, 1504.0);
/// Widest text of an event, or of a period too short to hold it.
const TEXT_LIMIT: f64 = 248.0;
const ICON: f64 = 32.0;
const ICON_GAP: f64 = 10.0;

const MARKER: f64 = 6.0;
/// Between a pole and its text.
const POLE_GAP: f64 = 12.0;
/// Height of the lowest text above the line, so that the marker and the pole can be seen.
const STEM: f64 = 24.0;
/// Clear space between the text of an event and the one under it.
const CLEARANCE: f64 = 16.0;
/// A text is never wrapped to less than this to make room for another one.
const NARROWEST_TEXT: f64 = 80.0;
/// Between a date and the title on the same line.
const DATE_GAP: f64 = 8.0;
/// From this many events in a staircase, dates go on the line of the titles if its height shrinks by this ratio.
const CROWD: usize = 6;
const WORTHWHILE: f64 = 0.8;
/// Space before a text on the left of its bar, so that nobody reads it as the text of the bar before.
const LEFT_CLEARANCE: f64 = 28.0;
/// Inside a bar, and inside a highlighted event.
const PADDING: Size = Size { width: 14.0, height: 10.0 };
const RADIUS: f64 = 12.0;
const ROW_GAP: f64 = 12.0;
/// Two periods that follow each other keep this space between their bars, taken from both.
const SEAM: f64 = 4.0;
const NARROWEST_BAR: f64 = 4.0;
/// Beyond, the text of a bar is easier to read next to it.
const MOST_LINES: usize = 4;
/// Where the line stops on both sides of a cut.
const CUT_EDGE: f64 = 16.0;
/// Between a graduation and what it says.
const TICK_GAP: f64 = 6.0;

/// The frame of a section: the space on its sides, above its content, and under it.
const INSET: f64 = 24.0;
const SECTION_HEADER: f64 = 60.0;
const SECTION_FOOTER: f64 = 24.0;
const SECTION_GAP: f64 = 16.0;
const SECTION_RADIUS: f64 = 20.0;

/// Where the date of an entry goes.
#[derive(Debug, Clone, Copy, PartialEq)]
enum DatePlace {
    /// Alone on the first line: an event is first a date.
    Above,
    /// Alone under the title: a bar already shows when it starts and stops.
    Below,
    /// On the first line of the title, which starts after a column of this width.
    Beside(f64),
}

/// The text of an entry: its lines, each with the start of its baseline.
#[derive(Clone)]
struct Text<'a> {
    node: &'a Node,
    lines: Vec<(String, Style, Point)>,
    size: Size,
}

impl<'a> Text<'a> {
    /// The title and the description take at most `limit`, whatever stands on their left aside.
    fn new(node: &'a Node, date: &str, place: DatePlace, limit: f64, fonts: &Fonts) -> Self {
        let wrap = |text: &str, style: Style| {
            let lines = fonts.wrap(text, style, limit.max(1.0));
            lines.into_iter().map(|line| (line, style)).collect::<Vec<_>>()
        };
        let mut lines = wrap(&node.title, NAME);
        let date = (date.to_owned(), DATE);
        match place {
            DatePlace::Above => lines.insert(0, date.clone()),
            DatePlace::Below => lines.push(date.clone()),
            DatePlace::Beside(_) => {}
        }
        lines.extend(node.description.iter().flat_map(|text| wrap(text, DESCRIPTION)));

        let left = indent(node, place);
        let width = left + lines.iter().map(|(line, style)| fonts.width(line, *style)).fold(0.0, f64::max);
        let mut placed = Vec::new();
        let mut y = 0.0;
        for (line, style) in lines {
            placed.push((line, style, Point::new(left, y + style.line_height / 2.0 + style.size * 0.36)));
            y += style.line_height;
        }
        if matches!(place, DatePlace::Beside(_)) {
            placed.push((date.0, DATE, Point::new(icon_room(node), placed[0].2.y)));
        }
        let height = if node.icon.is_some() { y.max(ICON) } else { y };
        Self { node, lines: placed, size: Size { width: width.ceil(), height } }
    }

    /// Writes the text from its top left corner.
    fn draw(&self, canvas: &mut Canvas, at: Point, on_accent: bool) {
        let theme = canvas.theme;
        let (ink, secondary, symbol) = if on_accent {
            (&theme.on_accent, &theme.on_accent_secondary, &theme.on_accent)
        } else {
            (&theme.ink, &theme.secondary, &theme.symbol)
        };
        if let Some(icon) = &self.node.icon {
            // Level with the title and the date.
            let middle = self.size.height.min(NAME.line_height + DATE.line_height) / 2.0;
            canvas.icon(icon, Point::new(at.x + ICON / 2.0, at.y + middle), ICON, symbol);
        }
        for (line, style, start) in &self.lines {
            let color = if style.weight == Weight::SemiBold { ink } else { secondary };
            canvas.text(line, Point::new(at.x + start.x, at.y + start.y), *style, color, Anchor::Start);
        }
    }
}

fn icon_room(node: &Node) -> f64 {
    if node.icon.is_some() { ICON + ICON_GAP } else { 0.0 }
}

/// What stands on the left of a title: an icon, and the date when it is beside.
fn indent(node: &Node, place: DatePlace) -> f64 {
    icon_room(node) + if let DatePlace::Beside(column) = place { column } else { 0.0 }
}

/// An event, with the abscissa of its marker.
struct Event<'a> {
    node: &'a Node,
    date: String,
    x: f64,
}

/// Events too close to have a marker each: they share a pole, in the order of time.
#[derive(Clone)]
struct Flag<'a> {
    /// The text of each event, the abscissa of its marker, and its bottom above the one of the flag.
    texts: Vec<(Text<'a>, f64, f64)>,
    size: Size,
    /// Height of its bottom above the line.
    rise: f64,
}

impl<'a> Flag<'a> {
    /// Stacks events whose texts are at most `limit` wide, box included, above the flags that come `next`.
    fn new(events: &[Event<'a>], place: DatePlace, limit: f64, next: &[Flag], fonts: &Fonts) -> Self {
        let mut size = Size::default();
        let mut bottom = 0.0;
        let mut texts = Vec::new();
        for event in events.iter().rev() {
            let room = limit - event.sides(place);
            let text = Text::new(event.node, &event.date, place, room.min(TEXT_LIMIT), fonts);
            size.width = size.width.max(flag_width(&text));
            size.height = bottom + flag_height(&text);
            texts.push((text, event.x, bottom));
            bottom = size.height + CLEARANCE;
        }
        texts.reverse();
        let reach = events[0].x + size.width + POLE_GAP;
        let covered = next.iter().filter(|next| next.x() < reach);
        let rise = covered.map(|next| next.top() + CLEARANCE).fold(STEM, f64::max);
        Self { texts, size, rise }
    }

    fn x(&self) -> f64 {
        self.texts[0].1
    }

    fn top(&self) -> f64 {
        self.rise + self.size.height
    }

    fn right(&self) -> f64 {
        self.x() + self.size.width
    }
}

impl Event<'_> {
    /// What a flag needs beside the lines of its title.
    fn sides(&self, place: DatePlace) -> f64 {
        flag_sides(self.node) + indent(self.node, place)
    }
}

struct Bar<'a> {
    rect: Rect,
    text: Text<'a>,
    at: Point,
    is_inside: bool,
}

impl Bar<'_> {
    fn move_down(&mut self, by: f64) {
        self.rect.y += by;
        self.at.y += by;
    }

    fn bottom(&self) -> f64 {
        self.rect.bottom().max(self.at.y + self.text.size.height)
    }
}

/// A section, once everything in it has a place.
struct Part<'a> {
    title: Option<&'a str>,
    area: Rect,
    /// The line of its events.
    line: Option<f64>,
    flags: Vec<Flag<'a>>,
    bars: Vec<Bar<'a>>,
}

/// The scale, and where it starts.
struct Plot {
    scale: Scale,
    left: f64,
}

impl Plot {
    fn x(&self, at: calendar::Minutes) -> f64 {
        self.left + self.scale.x(at)
    }

    fn right(&self) -> f64 {
        self.left + self.scale.width()
    }
}

fn render(diagram: &Diagram, theme: &Theme, fonts: &Fonts) -> String {
    let entries = || diagram.sections.iter().flat_map(|section| &section.entries);
    let dates: Vec<Dates> = entries().map(|entry| entry.1).collect();
    let common = Common::of(&dates);
    let mut canvas = Canvas::new(theme, fonts);
    let content = ceil8(WIDTHS.0 + (WIDTHS.1 - WIDTHS.0) * diagram.crowding());
    let (width, top) = canvas.header(diagram, content);

    // Without sections, the scale is the line of the events. Otherwise it stands above all of them.
    let is_framed = diagram.sections[0].title.is_some() || diagram.sections.len() > 1;
    let left = if is_framed { MARGIN + INSET } else { MARGIN };
    let marks: Vec<Mark> = entries()
        .map(|&(node, dates)| {
            let node = &diagram.nodes[node];
            let text = (node.role == Role::Event)
                .then(|| flag_width(&Text::new(node, &common.write(dates), DatePlace::Above, TEXT_LIMIT, fonts)));
            Mark { from: dates.from.start, to: dates.to.end, text }
        })
        .collect();
    let finest = scale::finest(dates.iter().flat_map(|dates| [dates.from, dates.to]));
    let plot = Plot { scale: Scale::new(&marks, finest, width - 2.0 * left), left };
    let legend = if plot.scale.contexts().is_empty() { 36.0 } else { 60.0 };

    let mut axis = top;
    let mut y = if is_framed { top + legend + 8.0 } else { top };
    let mut parts: Vec<Part> = Vec::new();
    for section in &diagram.sections {
        let title = section.title.as_deref();
        let (header, under_line, under_marker, footer) = if is_framed {
            (if title.is_some() { SECTION_HEADER } else { SECTION_FOOTER }, 24.0, MARKER, SECTION_FOOTER)
        } else {
            (0.0, legend + 12.0, legend, 0.0)
        };
        let content = y + header;
        let (flags, mut bars) = arrange(diagram, section, &plot, common, fonts);
        let has_line = !is_framed || !flags.is_empty();
        let line = has_line.then(|| content + flags.iter().map(Flag::top).fold(0.0, f64::max));
        if !is_framed {
            axis = line.unwrap_or(axis);
        }
        let rows = line.map_or(content, |line| line + under_line);
        bars.iter_mut().for_each(|bar| bar.move_down(rows));
        let last = line.map_or(content, |line| line + under_marker);
        let bottom = bars.iter().map(Bar::bottom).fold(last, f64::max) + footer;
        let area = Rect::new(MARGIN, y, width - 2.0 * MARGIN, bottom - y);
        parts.push(Part { title, area, line, flags, bars });
        y = bottom + SECTION_GAP;
    }

    draw_axis(&mut canvas, &plot, axis, legend);
    for part in &parts {
        if is_framed {
            canvas.rect(part.area, SECTION_RADIUS, theme.group(0), Some((&theme.frame, 1.5)));
            draw_grid(&mut canvas, &plot, part, part.area.y);
        } else if !part.bars.is_empty() {
            draw_grid(&mut canvas, &plot, part, axis + legend);
        }
        if let Some(title) = part.title {
            let at = Point::new(plot.left, part.area.y + 36.0);
            canvas.text(title, at, GROUP_TITLE, &theme.symbol, Anchor::Start);
        }
        if let Some(line) = part.line {
            if is_framed {
                draw_line(&mut canvas, &plot, line);
            }
            part.flags.iter().for_each(|flag| draw_flag(&mut canvas, flag, line));
        }
        part.bars.iter().for_each(|bar| draw_bar(&mut canvas, bar));
    }
    canvas.finish(diagram, Size { width, height: (y - SECTION_GAP + MARGIN).ceil() })
}

/// Width of the text of an event, from its pole.
fn flag_width(text: &Text) -> f64 {
    text.size.width + flag_sides(text.node)
}

fn flag_sides(node: &Node) -> f64 {
    if node.highlighted { 2.0 * PADDING.width } else { POLE_GAP }
}

fn flag_height(text: &Text) -> f64 {
    text.size.height + if text.node.highlighted { 2.0 * PADDING.height } else { 0.0 }
}

/// Places the events of a section above its line, and its periods in rows from 0 down.
fn arrange<'a>(
    diagram: &'a Diagram,
    section: &'a Section,
    plot: &Plot,
    common: Common,
    fonts: &Fonts,
) -> (Vec<Flag<'a>>, Vec<Bar<'a>>) {
    let entries = section.entries.iter().map(|&(node, dates)| (&diagram.nodes[node], dates));
    let (events, mut periods): (Vec<_>, Vec<_>) = entries.partition(|(node, _)| node.role == Role::Event);
    let events = events.into_iter().map(|(node, dates)| {
        let x = plot.x(scale::middle(dates.from.start, dates.to.end));
        Event { node, date: common.write(dates), x }
    });
    periods.sort_by_key(|(_, dates)| (dates.from.start, -dates.to.end));
    (raise(events.collect(), plot.right(), fonts), stack(periods, plot, common, fonts))
}

/// Gives each event the lowest place where its text hides neither another text nor a pole.
///
/// The texts are all on the right of their pole, so an event has to be above the ones its text covers. A cluster then
/// reads from top to bottom in the order of time.
fn raise<'a>(mut events: Vec<Event<'a>>, right: f64, fonts: &Fonts) -> Vec<Flag<'a>> {
    events.sort_by(|a, b| a.x.total_cmp(&b.x));
    let mut groups: Vec<&[Event]> = events.chunk_by(|a, b| b.x - a.x < CLOSE).collect();
    // From the last one to the first one, since each one stands on those that follow.
    groups.reverse();
    let mut flags: Vec<Flag> = Vec::new();
    while flags.len() < groups.len() {
        // A staircase goes back in time until an event that stands on the line.
        let start = flags.len();
        for group in &groups[start..] {
            let flag = plant(group, false, &flags, fonts);
            if flags.len() > start && flag.rise == STEM {
                break;
            }
            flags.push(flag);
        }
        shorten(&mut flags, start, &groups, right, fonts);
    }
    flags
}

/// Moves the dates of a long staircase, the flags from `start` on, beside the titles, if this makes it much lower.
/// The last events, at the foot of the staircase, can keep them above when this leaves them on the line.
fn shorten<'a>(flags: &mut Vec<Flag<'a>>, start: usize, groups: &[&[Event<'a>]], right: f64, fonts: &Fonts) {
    let end = flags.len();
    let height = |flags: &[Flag]| flags[start..].iter().map(Flag::top).fold(0.0, f64::max);
    let count = |from: usize| groups[from..end].iter().map(|group| group.len()).sum::<usize>();
    let replant = |flags: &mut Vec<Flag<'a>>, from: usize| {
        flags.truncate(from);
        for group in &groups[from..end] {
            flags.push(plant(group, true, flags, fonts));
        }
    };
    let mut best = (WORTHWHILE * height(flags), None);
    for from in (start..end).take_while(|&from| count(from) >= CROWD) {
        let mut shorter = flags.clone();
        replant(&mut shorter, from);
        let fits = shorter[from..].iter().all(|flag| flag.right() <= right);
        if fits && height(&shorter) < best.0 {
            best = (height(&shorter), Some(from));
        }
    }
    if let Some(from) = best.1 {
        replant(flags, from);
    }
}

/// The lowest flag for events that share a pole, above the ones that come `next`.
///
/// A text takes one more line when this keeps it off the next poles and brings it closer to the line by one at least.
/// The lowest flag is also the best for the ones before it.
fn plant<'a>(events: &[Event<'a>], is_beside: bool, next: &[Flag], fonts: &Fonts) -> Flag<'a> {
    let place = if is_beside {
        let dates = events.iter().map(|event| fonts.width(&event.date, DATE).ceil());
        DatePlace::Beside(dates.fold(0.0, f64::max) + DATE_GAP)
    } else {
        DatePlace::Above
    };
    let widest = Flag::new(events, place, f64::INFINITY, next, fonts);
    let sides = events.iter().map(|event| event.sides(place)).fold(0.0, f64::max);
    let narrower = next
        .iter()
        .map(|next| next.x() - widest.x() - POLE_GAP)
        .filter(|limit| (sides + NARROWEST_TEXT..widest.size.width).contains(limit))
        .map(|limit| Flag::new(events, place, limit, next, fonts))
        .min_by(|a, b| a.top().total_cmp(&b.top()));
    narrower.filter(|flag| flag.top() + NAME.line_height <= widest.top()).unwrap_or(widest)
}

/// Puts each period on the first row where it fits, with its text.
fn stack<'a>(periods: Vec<(&'a Node, Dates)>, plot: &Plot, common: Common, fonts: &Fonts) -> Vec<Bar<'a>> {
    // Each row holds its bars with the room they take, text included.
    let mut rows: Vec<Vec<(Bar, f64, f64)>> = Vec::new();
    for (node, dates) in periods {
        let (from, to) = (plot.x(dates.from.start), plot.x(dates.to.end));
        let (x, width) = (from + SEAM / 2.0, (to - from - SEAM).max(NARROWEST_BAR));
        let date = common.write(dates);
        let room = width - 2.0 * PADDING.width;
        let inside = Text::new(node, &date, DatePlace::Below, room - icon_room(node), fonts);
        let placed = if inside.size.width <= room && inside.lines.len() <= MOST_LINES {
            let rect = Rect::new(x, 0.0, width, inside.size.height + 2.0 * PADDING.height);
            let at = Point::new(x + PADDING.width, PADDING.height);
            (Bar { rect, text: inside, at, is_inside: true }, x, x + width)
        } else {
            let text = Text::new(node, &date, DatePlace::Below, TEXT_LIMIT, fonts);
            let rect = Rect::new(x, 0.0, width, NAME.line_height + DATE.line_height + 2.0 * PADDING.height);
            let on_right = rect.right() + POLE_GAP;
            let (at, left, right) = if on_right + text.size.width <= plot.right() {
                (on_right, x, on_right + text.size.width + CLEARANCE)
            } else {
                let at = x - POLE_GAP - text.size.width;
                (at, at - LEFT_CLEARANCE, x + width)
            };
            (Bar { rect, text, at: Point::new(at, PADDING.height), is_inside: false }, left, right)
        };
        let is_free =
            |row: &&mut Vec<(Bar, f64, f64)>| row.iter().all(|taken| placed.2 <= taken.1 || placed.1 >= taken.2);
        match rows.iter_mut().find(is_free) {
            Some(row) => row.push(placed),
            None => rows.push(vec![placed]),
        }
    }
    let mut y = 0.0;
    let mut bars = Vec::new();
    for row in rows {
        let height = row.iter().map(|(bar, ..)| bar.bottom()).fold(0.0, f64::max);
        for (mut bar, ..) in row {
            bar.move_down(y);
            bars.push(bar);
        }
        y += height + ROW_GAP;
    }
    bars
}

/// A line of events, open where the scale is cut.
fn draw_line(canvas: &mut Canvas, plot: &Plot, y: f64) {
    let mut data = String::new();
    let mut from = plot.left;
    for (x, _) in plot.scale.cuts() {
        let (left, right) = (plot.left + x + CUT_EDGE, plot.left + x + CUT - CUT_EDGE);
        data.push_str(&format!("M{} {y}H{}", num(from), num(left)));
        for x in [left, right] {
            data.push_str(&format!("M{} {}l8 -16", num(x - 4.0), num(y + 8.0)));
        }
        from = right;
    }
    data.push_str(&format!("M{} {y}H{}", num(from), num(plot.right())));
    canvas.path(&data, "none", Some((&canvas.theme.outline, 2.0)));
}

/// The scale: its line, its graduations, and under them the year, the month or the day they belong to.
fn draw_axis(canvas: &mut Canvas, plot: &Plot, y: f64, height: f64) {
    let theme = canvas.theme;
    draw_line(canvas, plot, y);
    let ticks = plot.scale.ticks();
    let contexts = plot.scale.contexts();
    let depth = |tick: &Tick| {
        let is_first = contexts.is_empty() || contexts.iter().any(|context| context.from == tick.from);
        if is_first { height } else { 28.0 }
    };
    let mark = |tick: &Tick| format!("M{} {y}v{}", num(plot.left + tick.from), num(depth(tick)));
    let marks: String = ticks.iter().map(mark).collect();
    canvas.path(&marks, "none", Some((&theme.frame, 1.5)));
    for (labels, style, color, baseline) in
        [(&ticks, GRADUATION, &theme.secondary, 25.0), (&contexts, CONTEXT, &theme.ink, height - 10.0)]
    {
        for tick in labels {
            // A label that does not fit belongs to a graduation the drawing cuts short.
            if tick.from + TICK_GAP + canvas.fonts.width(&tick.label, style) <= tick.to.min(plot.scale.width()) {
                let at = Point::new(plot.left + tick.from + TICK_GAP, y + baseline);
                canvas.text(&tick.label, at, style, color, Anchor::Start);
            }
        }
    }
    for (x, length) in plot.scale.cuts() {
        let at = Point::new(plot.left + x + CUT / 2.0, y + 25.0);
        canvas.text(&length, at, GRADUATION, &theme.secondary, Anchor::Middle);
    }
}

/// The graduations behind a section, interrupted by its texts and its poles.
fn draw_grid(canvas: &mut Canvas, plot: &Plot, part: &Part, top: f64) {
    let bottom = part.area.bottom();
    let mut obstacles: Vec<Rect> = Vec::new();
    if let Some(title) = part.title {
        let width = canvas.fonts.width(title, GROUP_TITLE);
        obstacles.push(Rect::new(plot.left, part.area.y + 14.0, width, 28.0));
    }
    for flag in &part.flags {
        let line = part.line.unwrap_or_default();
        let base = line - flag.rise;
        // A graduation right next to a pole would look like a second one.
        obstacles.push(Rect::new(flag.x(), line - flag.top(), 0.0, flag.top()));
        obstacles.extend(flag.texts.iter().map(|(text, _, bottom)| {
            Rect::new(flag.x(), base - bottom - flag_height(text), flag_width(text), flag_height(text))
        }));
    }
    let beside = part.bars.iter().filter(|bar| !bar.is_inside);
    obstacles.extend(beside.map(|bar| Rect::new(bar.at.x, bar.at.y, bar.text.size.width, bar.text.size.height)));

    let mut data = String::new();
    for tick in plot.scale.ticks() {
        let x = plot.left + tick.from;
        let is_crossed = |area: &&Rect| x > area.x - 8.0 && x < area.right() + 8.0;
        let mut hidden: Vec<(f64, f64)> =
            obstacles.iter().filter(is_crossed).map(|area| (area.y - 4.0, area.bottom() + 4.0)).collect();
        hidden.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut from = top;
        for (start, stop) in hidden.into_iter().chain([(bottom, bottom)]) {
            if start > from {
                data.push_str(&format!("M{} {}V{}", num(x), num(from), num(start)));
            }
            from = from.max(stop);
        }
    }
    canvas.path(&data, "none", Some((&canvas.theme.frame, 1.0)));
}

fn draw_flag(canvas: &mut Canvas, flag: &Flag, line: f64) {
    let theme = canvas.theme;
    let color = |is_highlighted: bool| if is_highlighted { &theme.accent } else { &theme.link };
    let x = flag.x();
    let is_alone = flag.texts.len() == 1;
    let first = &flag.texts[0].0;
    let pole = if is_alone && first.node.highlighted { &theme.accent } else { &theme.lifeline };
    // The pole stops with the capitals of the first line.
    let top = line - flag.top() + if first.node.highlighted { RADIUS } else { 4.0 };
    canvas.path(&format!("M{} {}V{}", num(x), num(line), num(top)), "none", Some((pole, OUTLINE_WIDTH)));
    let last = flag.texts[flag.texts.len() - 1].1;
    let marker = Rect::new(x - MARKER, line - MARKER, last - x + 2.0 * MARKER, 2.0 * MARKER);
    canvas.rect(marker, MARKER, color(is_alone && first.node.highlighted), None);
    for (text, at, bottom) in &flag.texts {
        let mut corner = Point::new(x + POLE_GAP, line - flag.rise - bottom - text.size.height);
        if text.node.highlighted {
            let height = flag_height(text);
            corner = Point::new(x + PADDING.width, line - flag.rise - bottom - height + PADDING.height);
            canvas.rect(
                Rect::new(x - OUTLINE_WIDTH / 2.0, corner.y - PADDING.height, flag_width(text), height),
                RADIUS,
                &theme.accent,
                None,
            );
            canvas.rect(
                Rect::centered(Point::new(*at, line), 18.0, 18.0),
                9.0,
                &theme.accent,
                Some((&theme.canvas, 2.0)),
            );
        }
        text.draw(canvas, corner, text.node.highlighted);
    }
}

fn draw_bar(canvas: &mut Canvas, bar: &Bar) {
    let theme = canvas.theme;
    let is_highlighted = bar.text.node.highlighted;
    let (fill, line) = if is_highlighted { (&theme.accent, &theme.accent) } else { (&theme.shape, &theme.outline) };
    let radius = RADIUS.min(bar.rect.width / 2.0);
    canvas.rect(bar.rect, radius, fill, Some((line, OUTLINE_WIDTH)));
    bar.text.draw(canvas, bar.at, is_highlighted && bar.is_inside);
}
