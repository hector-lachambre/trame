//! Timelines: events as flags planted on a line, periods as thin bars over their text, on a scale proportional to time.
//!
//! Every section has its own line and its own rows beside its title, and all of them share the scale.

mod language;

use super::Kind;
use crate::diagnostic::Result;
use crate::geometry::{Point, Rect, Size};
use crate::model::{Diagram, Node, Role, Section};
use crate::shapes::ceil8;
use crate::svg::{Anchor, Canvas, MARGIN, OUTLINE_WIDTH, num};
use crate::text::{Fonts, GROUP_TITLE, Style, Weight};
use crate::theme::Theme;
use crate::time::axis::Axis;
use crate::time::calendar::{Common, Dates};
use crate::time::scale::{self, CLOSE, Mark, Scale};
use language::GRAMMAR;

pub static KIND: Kind = Kind {
    name: "timeline",
    page: include_str!("../../docs/kinds/timeline.md"),
    grammar: GRAMMAR,
    render: Some(render),
    ..Kind::GRAPH
};

const NAME: Style = Style { size: 19.0, weight: Weight::SemiBold, line_height: 24.0 };
const DATE: Style = Style { size: 17.0, weight: Weight::Medium, line_height: 23.0 };
const DESCRIPTION: Style = Style { size: 17.0, weight: Weight::Regular, line_height: 23.0 };

/// Width of the scale, up to 10 entries and from 22 on.
const WIDTHS: (f64, f64) = (1104.0, 1504.0);
/// Widest text of an event, and of a period.
const TEXT_LIMIT: f64 = 248.0;
const PERIOD_LIMIT: f64 = 320.0;
const LONGEST_PERIOD: f64 = 480.0;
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
/// Dates go on the line of the titles when this makes the drawing lower by this ratio.
const WORTHWHILE: f64 = 0.92;
/// The same, for the steps of a staircase alone: two forms side by side have to be worth more.
const WORTHWHILE_STEPS: f64 = 0.85;
/// Inside a highlighted event.
const PADDING: Size = Size { width: 14.0, height: 10.0 };
const RADIUS: f64 = 12.0;
/// Height of a bar, and of a highlighted one.
const BAR: f64 = 10.0;
const STRONG_BAR: f64 = 14.0;
const BAR_RADIUS: f64 = 3.0;
/// Between a bar and its text, then between two rows and between two texts of a row.
const BAR_GAP: f64 = 7.0;
const ROW_GAP: f64 = 20.0;
const TEXT_GAP: f64 = 24.0;
/// Two periods that follow each other keep this space between their bars, taken from both.
const SEAM: f64 = 4.0;
/// A shorter piece of a graduation between two texts says nothing.
const SHORTEST_GRID: f64 = 24.0;

/// The column of the titles of the sections: their widest line, and the space before the scale.
const TITLE_LIMIT: f64 = 176.0;
const TITLE_GAP: f64 = 32.0;
/// Space above and under the content of a section.
const SECTION_GAP: f64 = 28.0;

/// Where the date of an entry goes.
#[derive(Debug, Clone, Copy, PartialEq)]
enum DatePlace {
    /// Alone on the first line: an event is first a date.
    Above,
    /// Alone under the title: a bar already shows when it starts and stops.
    Below,
    /// After the title when both fit on a line, under it otherwise.
    After,
    /// On the first line of the title, which starts after a column of this width.
    Beside(f64),
}

/// The text of an entry: its lines, each with the start of its baseline.
#[derive(Clone)]
struct Text<'a> {
    node: &'a Node,
    lines: Vec<(String, Style, Point)>,
    size: Size,
    /// Whether the date follows the title on its line.
    is_after: bool,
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
        let after = fonts.width(&lines[0].0, NAME) + DATE_GAP;
        let is_after = place == DatePlace::After && lines.len() == 1 && after + fonts.width(&date.0, DATE) <= limit;
        match place {
            DatePlace::Above => lines.insert(0, date.clone()),
            DatePlace::Below => lines.push(date.clone()),
            DatePlace::After if !is_after => lines.push(date.clone()),
            DatePlace::After | DatePlace::Beside(_) => {}
        }
        lines.extend(node.description.iter().flat_map(|text| wrap(text, DESCRIPTION)));

        let left = indent(node, place);
        let first = if is_after { after + fonts.width(&date.0, DATE) } else { 0.0 };
        let width = left + lines.iter().map(|(line, style)| fonts.width(line, *style)).fold(first, f64::max);
        let mut placed = Vec::new();
        let mut y = 0.0;
        for (line, style) in lines {
            placed.push((line, style, Point::new(left, y + style.line_height / 2.0 + style.size * 0.36)));
            y += style.line_height;
        }
        if is_after {
            placed.push((date.0, DATE, Point::new(left + after, placed[0].2.y)));
        } else if matches!(place, DatePlace::Beside(_)) {
            placed.push((date.0, DATE, Point::new(icon_room(node), placed[0].2.y)));
        }
        let height = if node.icon.is_some() { y.max(ICON) } else { y };
        Self { node, lines: placed, size: Size { width: width.ceil(), height }, is_after }
    }

    /// Writes the text from its top left corner, with the colours of the title, of the other lines and of the icon.
    fn draw(&self, canvas: &mut Canvas, at: Point, [ink, secondary, symbol]: [&str; 3]) {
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
}

impl Bar<'_> {
    fn move_down(&mut self, by: f64) {
        self.rect.y += by;
        self.at.y += by;
    }

    fn bottom(&self) -> f64 {
        self.at.y + self.text.size.height
    }

    /// The room it takes on its row, text included.
    fn extent(&self) -> (f64, f64) {
        (self.rect.x.min(self.at.x), self.rect.right().max(self.at.x + self.text.size.width + TEXT_GAP))
    }
}

/// A section, once everything in it has a place.
struct Part<'a> {
    title: Vec<String>,
    /// Where it starts and stops.
    top: f64,
    bottom: f64,
    /// The line of its events.
    line: Option<f64>,
    flags: Vec<Flag<'a>>,
    bars: Vec<Bar<'a>>,
}

/// Everything in its place, and the height it takes.
struct Layout<'a> {
    axis: Axis,
    /// The line of the scale, and whether it stands above the sections.
    line: f64,
    is_shared: bool,
    parts: Vec<Part<'a>>,
    bottom: f64,
}

fn render(diagram: &Diagram, theme: &Theme, fonts: &Fonts) -> Result<String> {
    let mut canvas = Canvas::new(theme, fonts);
    let content = ceil8(WIDTHS.0 + (WIDTHS.1 - WIDTHS.0) * diagram.crowding());
    let (width, top) = canvas.header(diagram, content);
    // The dates are written the same way everywhere, whichever makes the drawing lower.
    let above = lay_out(diagram, (width, top), false, fonts);
    let beside = lay_out(diagram, (width, top), true, fonts);
    let is_inside = |flag: &Flag| flag.right() <= beside.axis.right();
    let fits = beside.parts.iter().flat_map(|part| &part.flags).all(is_inside);
    let is_worthwhile = fits && beside.bottom - top < WORTHWHILE * (above.bottom - top);
    let Layout { axis, line, is_shared, parts, bottom } = if is_worthwhile { beside } else { above };

    if is_shared {
        for part in &parts {
            draw_grid(&mut canvas, &axis, part, part.top);
        }
    } else if !parts[0].bars.is_empty() {
        draw_grid(&mut canvas, &axis, &parts[0], line + axis.height());
    }
    axis.draw(&mut canvas, line);
    for part in &parts {
        if is_shared {
            let rule = format!("M{MARGIN} {}H{}", num(part.top), num(axis.right()));
            canvas.path(&rule, "none", Some((&theme.frame, 1.5)));
            let at = Point::new(MARGIN, part.top + SECTION_GAP + 17.0);
            canvas.lines(&part.title, at, GROUP_TITLE, &theme.ink, Anchor::Start);
        }
        if let Some(line) = part.line {
            if is_shared {
                axis.draw_line(&mut canvas, line);
            }
            part.flags.iter().for_each(|flag| draw_flag(&mut canvas, flag, line));
        }
        part.bars.iter().for_each(|bar| draw_bar(&mut canvas, bar));
    }
    Ok(canvas.finish(diagram, Size { width, height: (bottom + MARGIN).ceil() }))
}

/// Places everything between the margins of a drawing of this `width`, from `top` down.
fn lay_out<'a>(diagram: &'a Diagram, (width, top): (f64, f64), is_beside: bool, fonts: &Fonts) -> Layout<'a> {
    let entries = || diagram.sections.iter().flat_map(|section| &section.entries);
    let dates: Vec<Dates> = entries().map(|entry| entry.1).collect();
    let common = Common::of(&dates, diagram.language);
    // Without sections, the scale is the line of the events. Otherwise it stands above all of them.
    let is_shared = diagram.sections[0].title.is_some() || diagram.sections.len() > 1;
    let titles: Vec<Vec<String>> = (diagram.sections.iter())
        .map(|section| {
            section.title.as_ref().map(|title| fonts.wrap(title, GROUP_TITLE, TITLE_LIMIT)).unwrap_or_default()
        })
        .collect();
    let column = titles.iter().map(|lines| fonts.widest(lines, GROUP_TITLE)).fold(0.0, f64::max);
    let left = if is_shared { (MARGIN + column + TITLE_GAP).ceil() } else { MARGIN };
    let marks: Vec<Mark> = entries()
        .map(|&(node, dates)| {
            let node = &diagram.nodes[node];
            let date = common.write(dates);
            let place = date_place([date.as_str()], is_beside, fonts);
            let text =
                (node.role == Role::Event).then(|| flag_width(&Text::new(node, &date, place, TEXT_LIMIT, fonts)));
            Mark { from: dates.from.start, to: dates.to.end, text }
        })
        .collect();
    let finest = scale::finest(dates.iter().flat_map(|dates| [dates.from, dates.to]));
    let scale = Scale::new(&marks, finest, width - MARGIN - left);
    let axis = Axis::new(scale, left, diagram);
    let legend = axis.height();

    let mut scale_line = top;
    let mut y = if is_shared { top + legend + 8.0 } else { top };
    let mut parts: Vec<Part> = Vec::new();
    for (section, title) in diagram.sections.iter().zip(titles) {
        let content = if is_shared { y + SECTION_GAP } else { y };
        let (flags, mut bars) = arrange(diagram, section, &axis, common, is_beside, fonts);
        let has_line = !is_shared || !flags.is_empty();
        let line = has_line.then(|| content + flags.iter().map(Flag::top).fold(0.0, f64::max));
        let (under_line, under_marker) = if is_shared { (24.0, MARKER) } else { (legend + 16.0, legend) };
        if !is_shared {
            scale_line = line.unwrap_or(scale_line);
        }
        let rows = line.map_or(content, |line| line + under_line);
        bars.iter_mut().for_each(|bar| bar.move_down(rows));
        let last = line.map_or(content, |line| line + under_marker);
        let last = last.max(content + GROUP_TITLE.line_height * title.len() as f64);
        let end = bars.iter().map(Bar::bottom).fold(last, f64::max) + if is_shared { SECTION_GAP } else { 0.0 };
        parts.push(Part { title, top: y, bottom: end, line, flags, bars });
        y = end;
    }
    Layout { axis, line: scale_line, is_shared, parts, bottom: if is_shared { y - SECTION_GAP } else { y } }
}

/// Above the titles, or beside them in a column as wide as the longest of these dates.
fn date_place<'d>(dates: impl IntoIterator<Item = &'d str>, is_beside: bool, fonts: &Fonts) -> DatePlace {
    if !is_beside {
        return DatePlace::Above;
    }
    let widths = dates.into_iter().map(|date| fonts.width(date, DATE).ceil());
    DatePlace::Beside(widths.fold(0.0, f64::max) + DATE_GAP)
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
    axis: &Axis,
    common: Common,
    is_beside: bool,
    fonts: &Fonts,
) -> (Vec<Flag<'a>>, Vec<Bar<'a>>) {
    let entries = section.entries.iter().map(|&(node, dates)| (&diagram.nodes[node], dates));
    let (events, mut periods): (Vec<_>, Vec<_>) = entries.partition(|(node, _)| node.role == Role::Event);
    let events = events.into_iter().map(|(node, dates)| {
        let x = axis.x(scale::middle(dates.from.start, dates.to.end));
        Event { node, date: common.write(dates), x }
    });
    periods.sort_by_key(|(_, dates)| (dates.from.start, -dates.to.end));
    (raise(events.collect(), axis.right(), is_beside, fonts), stack(periods, axis, common, fonts))
}

/// Gives each event the lowest place where its text hides neither another text nor a pole.
///
/// The texts are all on the right of their pole, so an event has to be above the ones its text covers. A cluster then
/// reads from top to bottom in the order of time.
fn raise<'a>(mut events: Vec<Event<'a>>, right: f64, is_beside: bool, fonts: &Fonts) -> Vec<Flag<'a>> {
    events.sort_by(|a, b| a.x.total_cmp(&b.x));
    let groups: Vec<&[Event]> = events.chunk_by(|a, b| b.x - a.x < CLOSE).collect();
    let height = |flags: &[Flag]| flags.iter().map(Flag::top).fold(0.0, f64::max);
    // From the last one to the first one, since each one stands on those that follow.
    let build = |has_short_steps: bool| {
        let mut flags: Vec<Flag> = Vec::new();
        for group in groups.iter().rev() {
            let usual = plant(group, is_beside, &flags, fonts);
            // Only what stands on other events gets shorter: on the line, there is room.
            let flag = if has_short_steps && usual.rise > STEM {
                let short = plant(group, true, &flags, fonts);
                if short.top() < usual.top() && short.right() <= right { short } else { usual }
            } else {
                usual
            };
            flags.push(flag);
        }
        flags
    };
    let (usual, shorter) = (build(false), build(true));
    if height(&shorter) < WORTHWHILE_STEPS * height(&usual) { shorter } else { usual }
}

/// The lowest flag for events that share a pole, above the ones that come `next`.
///
/// A text takes one more line when this keeps it off the next poles and brings it closer to the line by one at least.
/// The lowest flag is also the best for the ones before it.
fn plant<'a>(events: &[Event<'a>], is_beside: bool, next: &[Flag], fonts: &Fonts) -> Flag<'a> {
    let place = date_place(events.iter().map(|event| event.date.as_str()), is_beside, fonts);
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

/// Puts each period on the first row where it fits with its text, which starts with its bar and can be longer.
fn stack<'a>(periods: Vec<(&'a Node, Dates)>, axis: &Axis, common: Common, fonts: &Fonts) -> Vec<Bar<'a>> {
    let bar = |node: &'a Node, dates: Dates, place: DatePlace| {
        let (from, to) = (axis.x(dates.from.start), axis.x(dates.to.end));
        let height = if node.highlighted { STRONG_BAR } else { BAR };
        // Never higher than wide: it would read as the mark of an event.
        let width = to - from - SEAM;
        let missing = (height - width).max(0.0);
        let width = width + missing;
        let left = (from + (SEAM - missing) / 2.0).max(axis.left).min(axis.right() - width);
        // A text takes fewer lines under a long bar.
        let limit = width.clamp(PERIOD_LIMIT, LONGEST_PERIOD);
        let text = Text::new(node, &common.write(dates), place, limit, fonts);
        // A highlighted bar has the same middle as the others.
        let rect = Rect::new(left, (BAR - height) / 2.0, width, height);
        let at = Point::new(rect.x.min(axis.right() - text.size.width), BAR + BAR_GAP);
        Bar { rect, text, at }
    };
    let mut rows: Vec<Vec<(Bar, Dates)>> = Vec::new();
    for (node, dates) in periods {
        let bar = bar(node, dates, DatePlace::After);
        let (left, right) = bar.extent();
        let is_free = |row: &&mut Vec<(Bar, Dates)>| {
            row.iter().map(|(bar, _)| bar.extent()).all(|taken| right <= taken.0 || left >= taken.1)
        };
        match rows.iter_mut().find(is_free) {
            Some(row) => row.push((bar, dates)),
            None => rows.push(vec![(bar, dates)]),
        }
    }
    // The dates of a row are all on the same line.
    for row in rows.iter_mut().filter(|row| row.iter().any(|(bar, _)| !bar.text.is_after)) {
        row.iter_mut().for_each(|(known, dates)| *known = bar(known.text.node, *dates, DatePlace::Below));
    }
    let mut y = 0.0;
    let mut bars = Vec::new();
    for row in rows {
        let height = row.iter().map(|(bar, _)| bar.bottom()).fold(0.0, f64::max);
        for (mut bar, _) in row {
            bar.move_down(y);
            bars.push(bar);
        }
        y += height + ROW_GAP;
    }
    bars
}

/// The graduations behind a section, interrupted by its texts and its poles.
fn draw_grid(canvas: &mut Canvas, axis: &Axis, part: &Part, top: f64) {
    let bottom = part.bottom;
    let mut obstacles: Vec<Rect> = Vec::new();
    for flag in &part.flags {
        let line = part.line.unwrap_or_default();
        let base = line - flag.rise;
        // A graduation right next to a pole would look like a second one.
        obstacles.push(Rect::new(flag.x(), line - flag.top(), 0.0, flag.top()));
        obstacles.extend(flag.texts.iter().map(|(text, _, bottom)| {
            Rect::new(flag.x(), base - bottom - flag_height(text), flag_width(text), flag_height(text))
        }));
    }
    let texts = part.bars.iter().map(|bar| (bar.at, bar.text.size));
    obstacles.extend(texts.map(|(at, size)| Rect::new(at.x, at.y, size.width, size.height)));

    let mut data = String::new();
    for tick in axis.scale.ticks(axis.words) {
        let x = axis.left + tick.from;
        let is_crossed = |area: &&Rect| x > area.x - 8.0 && x < area.right() + 8.0;
        let mut hidden: Vec<(f64, f64)> =
            obstacles.iter().filter(is_crossed).map(|area| (area.y - 4.0, area.bottom() + 4.0)).collect();
        hidden.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut from = top;
        for (start, stop) in hidden.into_iter().chain([(bottom, bottom)]) {
            if start - from >= SHORTEST_GRID || from == top && start == bottom {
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
        let colors = if text.node.highlighted {
            [&theme.on_accent, &theme.on_accent_secondary, &theme.on_accent]
        } else {
            [&theme.ink, &theme.secondary, &theme.symbol]
        };
        text.draw(canvas, corner, colors.map(String::as_str));
    }
}

fn draw_bar(canvas: &mut Canvas, bar: &Bar) {
    let theme = canvas.theme;
    let is_highlighted = bar.text.node.highlighted;
    let (fill, ink) = if is_highlighted { (&theme.accent, &theme.accent) } else { (&theme.unchanged, &theme.ink) };
    canvas.rect(bar.rect, BAR_RADIUS.min(bar.rect.width / 2.0), fill, None);
    bar.text.draw(canvas, bar.at, [ink, &theme.secondary, &theme.symbol]);
}
