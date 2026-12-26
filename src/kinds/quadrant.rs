//! Quadrants: items placed by two numbers on two axes, whose cross makes four quarters.
//!
//! A mark stands exactly where its numbers say. Only the labels move, and the plot grows when they lack room.

mod labels;
mod language;
mod placement;

use super::Kind;
use crate::diagnostic::{Diagnostic, Result};
use crate::geometry::{Point, Rect, Side, Size};
use crate::model::Diagram;
use crate::shapes::ceil8;
use crate::svg::{Anchor, Canvas, Link, MARGIN, OUTLINE_WIDTH, num};
use crate::text::{Fonts, GROUP_TITLE, LABEL, Weight};
use crate::theme::Theme;
use labels::{BRACKET_RADIUS, CLUSTER_RADIUS, Label, Mark, RING, Spot, TOO_CLOSE, TURN, TURN_LENGTH};
pub use language::Quadrant;
use language::{Axis, Corner, GRAMMAR};

pub static KIND: Kind = Kind {
    name: "quadrant",
    help: "Items on two axes, such as effort and value",
    page: include_str!("../../docs/kinds/quadrant.md"),
    grammar: GRAMMAR,
    render: Some(render),
    ..Kind::GRAPH
};

/// The widest lines of the ends of the axis that goes across, of the one that goes up, and of the names of the quarters.
const SIDE_LIMIT: f64 = 160.0;
const END_LIMIT: f64 = 320.0;
const QUARTER_LIMIT: f64 = 216.0;
/// The smallest page, up to 6 items.
const NARROWEST: f64 = 1200.0;
const SMALLEST: Size = Size { width: 880.0, height: 512.0 };
const RADIUS: f64 = 24.0;
const FRAME_WIDTH: f64 = 1.5;
const AXIS_WIDTH: f64 = 2.0;
/// How far the axes go out of the frame, and the space before the names of their ends.
const OVERHANG: f64 = 24.0;
const END_GAP: f64 = 16.0;
/// From where the body starts to the frame, under a name of one line.
const UNDER_TITLE: f64 = 56.0;
/// Between two marks that overlap.
const EDGE: f64 = 2.0;
/// Clear space around a mark that stands on an axis.
const CUT: f64 = 4.0;
/// Less than this between two marks is not worth a piece of the axis.
const SHORTEST_PIECE: f64 = 8.0;
/// Between the extreme marks and the frame, or the band of the names of the quarters.
const INSET: f64 = 32.0;
const BAND_INSET: f64 = 24.0;
/// Between the labels and the same limits.
const LABEL_INSET: f64 = 16.0;
const LABEL_BAND_INSET: f64 = 8.0;
/// How much wider and taller the plot gets until every label has a place, then how close the marks are that share a list,
/// on the plot before it grows.
const ATTEMPTS: [(f64, f64, f64); 12] = [
    (1.0, 1.0, 0.0),
    (1.125, 1.125, 0.0),
    (1.25, 1.25, 0.0),
    (1.5, 1.5, 0.0),
    (1.0, 1.0, 24.0),
    (1.25, 1.0, 36.0),
    (1.5, 1.0, 48.0),
    (1.5, 1.25, 64.0),
    (1.5, 1.5, 80.0),
    (2.0, 1.5, 120.0),
    (2.0, 2.0, 120.0),
    (3.0, 3.0, 120.0),
];

/// The frame, and the room that the names of the quarters take in its corners.
struct Plot {
    frame: Rect,
    corner: Size,
}

impl Plot {
    fn point(&self, score: Point) -> Point {
        let inset = if self.corner.height > 0.0 { self.corner.height + BAND_INSET } else { INSET };
        let area = Rect::new(
            self.frame.x + INSET,
            self.frame.y + inset,
            self.frame.width - 2.0 * INSET,
            self.frame.height - 2.0 * inset,
        );
        Point::new(area.x + area.width * score.x / 100.0, area.bottom() - area.height * score.y / 100.0)
    }

    /// What a quarter leaves to the labels.
    fn room(&self, corner: Corner) -> Rect {
        let center = self.frame.center();
        let outer = if self.corner.height > 0.0 { self.corner.height + LABEL_BAND_INSET } else { LABEL_INSET };
        let inner = LABEL_INSET + AXIS_WIDTH / 2.0;
        Rect::new(
            if corner.is_right { center.x + inner } else { self.frame.x + LABEL_INSET },
            if corner.is_top { self.frame.y + outer } else { center.y + inner },
            self.frame.width / 2.0 - LABEL_INSET - inner,
            self.frame.height / 2.0 - outer - inner,
        )
    }

    /// The outline of an area that stands in a corner of the frame, whose opposite corner has a `radius`.
    fn corner_path(&self, corner: Corner, size: Size, radius: f64) -> String {
        let Rect { x, y, .. } = self.frame;
        let at = |dx: f64, dy: f64| {
            let x = if corner.is_right { self.frame.right() - dx } else { x + dx };
            let y = if corner.is_top { y + dy } else { self.frame.bottom() - dy };
            format!("{} {}", num(x), num(y))
        };
        let turn = u8::from(corner.is_right != corner.is_top);
        let Size { width, height } = size;
        format!(
            "M{}L{}A{RADIUS} {RADIUS} 0 0 {turn} {}L{}L{}A{radius} {radius} 0 0 {turn} {}Z",
            at(0.0, height),
            at(0.0, RADIUS),
            at(RADIUS, 0.0),
            at(width, 0.0),
            at(width, height - radius),
            at(width - radius, height)
        )
    }
}

/// A mark for each place, with the items that have the same numbers.
fn marks(diagram: &Diagram) -> Vec<Mark<'_>> {
    let mut places: Vec<(Point, Vec<_>)> = Vec::new();
    for &(id, score) in &diagram.quadrant.items {
        let item = &diagram.nodes[id];
        match places.iter_mut().find(|(other, _)| *other == score) {
            Some((_, items)) => items.push(item),
            None => places.push((score, vec![item])),
        }
    }
    places.into_iter().map(|(score, items)| Mark::new(score, items)).collect()
}

/// Puts the marks on the plot.
fn settle(marks: &mut [Mark], plot: &Plot) {
    let places: Vec<Point> = marks.iter().map(|mark| plot.point(mark.score)).collect();
    for (rank, mark) in marks.iter_mut().enumerate() {
        let others = places.iter().enumerate().filter(|(other, _)| *other != rank);
        mark.at = places[rank];
        mark.is_crowded = others.map(|(_, other)| other.distance(places[rank])).any(|distance| distance < TOO_CLOSE);
    }
}

/// The names of the ends of an axis, in lines.
struct Ends {
    low: Vec<String>,
    high: Vec<String>,
}

impl Ends {
    fn new(axis: &Axis, limit: f64, fonts: &Fonts) -> Self {
        let wrap = |name: &str| fonts.wrap(name, LABEL, limit);
        Self { low: axis.from.as_deref().map_or(Vec::new(), wrap), high: wrap(&axis.to) }
    }

    fn width(&self, fonts: &Fonts) -> f64 {
        fonts.widest(&self.low, LABEL).max(fonts.widest(&self.high, LABEL))
    }
}

/// The name of a quarter, and whether it is the one to see first.
struct Name {
    corner: Corner,
    is_strong: bool,
    lines: Vec<String>,
}

fn render(diagram: &Diagram, theme: &Theme, fonts: &Fonts) -> Result<String> {
    let Quadrant { axes, quarters, items } = &diagram.quadrant;
    let (across, up) = (Ends::new(&axes[0], SIDE_LIMIT, fonts), Ends::new(&axes[1], END_LIMIT, fonts));
    let name = |&(id, corner): &(usize, Corner)| {
        let node = &diagram.nodes[id];
        Name { corner, is_strong: node.highlighted, lines: fonts.wrap(&node.title, GROUP_TITLE, QUARTER_LIMIT) }
    };
    let names: Vec<Name> = quarters.iter().map(name).collect();
    // The names of the quarters all have the room of the largest one.
    let corner = names.iter().fold(Size::default(), |room, Name { lines, .. }| Size {
        width: room.width.max(ceil8(fonts.widest(lines, GROUP_TITLE) + 48.0)).max(128.0),
        height: room.height.max(ceil8(28.0 + GROUP_TITLE.line_height * lines.len() as f64)),
    });
    let side = MARGIN + ceil8(across.width(fonts)) + OVERHANG + END_GAP;
    let count = items.len() as f64;
    let (crowd, excess) = ((count - 6.0).clamp(0.0, 10.0), (count - 16.0).max(0.0));
    let least = Size {
        width: (SMALLEST.width + 32.0 * crowd + 16.0 * excess)
            .max(NARROWEST - 2.0 * side)
            .max(2.0 * corner.width + 80.0)
            .max(up.width(fonts) + 96.0),
        height: (SMALLEST.height + 16.0 * crowd + 16.0 * excess + 2.0 * (corner.height - 56.0))
            .max(LABEL.line_height * across.low.len().max(across.high.len()) as f64 + 64.0),
    };

    let mut marks = marks(diagram);
    for (wider, taller, distance) in ATTEMPTS {
        settle(&mut marks, &Plot { frame: Rect::new(0.0, 0.0, least.width, least.height), corner });
        let spots = Spot::gather(&marks, distance, fonts);
        let widest = spots.iter().map(|spot| spot.size().width).fold(0.0, f64::max);
        let tallest = spots.iter().map(|spot| spot.size().height).fold(0.0, f64::max);
        let width = ceil8(wider * least.width.max(2.0 * (widest + 80.0)));
        let height = ceil8(taller * least.height.max(2.0 * (tallest + corner.height + 40.0)));

        let mut canvas = Canvas::new(theme, fonts);
        let (page, top) = canvas.header(diagram, width + 2.0 * (side - MARGIN));
        let top = top + UNDER_TITLE + LABEL.line_height * (up.high.len() - 1) as f64;
        let plot = Plot { frame: Rect::new((page - width) / 2.0, top, width, height), corner };
        settle(&mut marks, &plot);
        let Some(labels) = placement::place(&marks, &spots, |corner| plot.room(corner)) else { continue };
        draw_frame(&mut canvas, &plot, &names);
        draw_axes(&mut canvas, &plot, &marks, [&across, &up]);
        for outline in spots.iter().filter_map(|spot| spot.outline(&marks)) {
            canvas.rect(outline, CLUSTER_RADIUS, "none", Some((&theme.outline, FRAME_WIDTH)));
        }
        draw_leaders(&mut canvas, &labels);
        draw_marks(&mut canvas, &marks, &names);
        draw_texts(&mut canvas, &labels);
        let below = if up.low.is_empty() { 0.0 } else { END_GAP + LABEL.line_height * up.low.len() as f64 };
        let height = plot.frame.bottom() + OVERHANG + below + MARGIN;
        return Ok(canvas.finish(diagram, Size { width: page, height }));
    }
    Err(crowded(&marks))
}

/// Points at the mark that has the most neighbours.
fn crowded(marks: &[Mark]) -> Diagnostic {
    let neighbours = |mark: &&Mark| marks.iter().filter(|other| other.at.distance(mark.at) < 100.0).count();
    let item = marks.iter().max_by_key(neighbours).expect("there is at least one label to place").items[0];
    Diagnostic::at(item.span, format!("there is no room for the names of the items around `{}`", item.name))
        .help("spread them, or show them alone in another quadrant with a narrower scale")
}

/// The quarters under their names, and the frame around them.
fn draw_frame(canvas: &mut Canvas, plot: &Plot, names: &[Name]) {
    let theme = canvas.theme;
    let Rect { x, y, width, height } = plot.frame;
    for Name { corner, is_strong, lines } in names {
        if *is_strong {
            let quarter = Size { width: width / 2.0, height: height / 2.0 };
            canvas.path(&plot.corner_path(*corner, quarter, 0.0), theme.group(0), None);
        }
        let (fill, ink) =
            if *is_strong { (theme.accent.as_str(), &theme.on_accent) } else { (theme.group(2), &theme.symbol) };
        canvas.path(&plot.corner_path(*corner, plot.corner, RADIUS), fill, None);
        let Size { width: room, height: band } = plot.corner;
        let middle = Point::new(
            if corner.is_right { x + width - room / 2.0 } else { x + room / 2.0 },
            if corner.is_top { y + band / 2.0 } else { y + height - band / 2.0 },
        );
        let first = middle.y + 7.0 - GROUP_TITLE.line_height * (lines.len() - 1) as f64 / 2.0;
        canvas.lines(lines, Point::new(middle.x, first), GROUP_TITLE, ink, Anchor::Middle);
    }
    canvas.rect(plot.frame, RADIUS, "none", Some((&theme.frame, FRAME_WIDTH)));
}

/// The cross, open around the marks that stand on it, and the names of its ends.
fn draw_axes(canvas: &mut Canvas, plot: &Plot, marks: &[Mark], [across, up]: [&Ends; 2]) {
    let theme = canvas.theme;
    let center = plot.frame.center();
    let (left, right) = (plot.frame.x - OVERHANG, plot.frame.right() + OVERHANG);
    let (top, bottom) = (plot.frame.y - OVERHANG, plot.frame.bottom() + OVERHANG);
    // Along each axis, from its low end: the place of a mark, its distance to the axis, and its size.
    let on_across = marks.iter().map(|mark| (mark.at.x - left, (mark.at.y - center.y).abs(), mark.reach()));
    let on_up = marks.iter().map(|mark| (bottom - mark.at.y, (mark.at.x - center.x).abs(), mark.reach()));
    draw_axis(canvas, on_across, right - left, |along| Point::new(left + along, center.y));
    draw_axis(canvas, on_up, bottom - top, |along| Point::new(center.x, bottom - along));

    let row = LABEL.line_height;
    let mut write = |name: &[String], x: f64, first: f64, anchor: Anchor| {
        canvas.lines(name, Point::new(x, first), LABEL, &theme.secondary, anchor);
    };
    let beside = |name: &[String]| center.y + 6.0 - row / 2.0 * (name.len() as f64 - 1.0);
    write(&across.low, left - END_GAP, beside(&across.low), Anchor::End);
    write(&across.high, right + END_GAP, beside(&across.high), Anchor::Start);
    write(&up.high, center.x, top - 18.0 - row * (up.high.len() - 1) as f64, Anchor::Middle);
    write(&up.low, center.x, bottom + 32.0, Anchor::Middle);
}

fn draw_axis(
    canvas: &mut Canvas,
    marks: impl Iterator<Item = (f64, f64, f64)>,
    length: f64,
    at: impl Fn(f64) -> Point,
) {
    let mut cuts: Vec<(f64, f64)> = marks
        .filter_map(|(along, away, reach)| {
            let radius = reach + CUT;
            let half = (away < radius).then(|| (radius * radius - away * away).sqrt())?;
            Some((along - half, along + half))
        })
        .collect();
    cuts.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut start = 0.0;
    for (from, to) in cuts {
        if from - start >= SHORTEST_PIECE {
            canvas.link_in(&Link::plain(&[at(start), at(from)], 0.0, 0.0), &canvas.theme.outline, AXIS_WIDTH);
        }
        start = f64::max(start, to);
    }
    canvas.link_in(&Link::angular(&[at(start), at(length)], 0.0, false, false), &canvas.theme.outline, AXIS_WIDTH);
}

fn draw_leaders(canvas: &mut Canvas, labels: &[Label]) {
    let theme = canvas.theme;
    for label in labels {
        let Some([start, corner, end]) = label.leader else { continue };
        let mut data = format!("M{} {}", num(start.x), num(start.y));
        if corner != end {
            let before = corner.lerp(start, TURN_LENGTH / corner.distance(start));
            let after = corner.lerp(end, TURN_LENGTH / corner.distance(end));
            let turn = (corner.x - start.x) * (end.y - corner.y) - (corner.y - start.y) * (end.x - corner.x);
            data += &format!("L{} {}", num(before.x), num(before.y));
            data += &format!("A{TURN} {TURN} 0 0 {} {} {}", u8::from(turn > 0.0), num(after.x), num(after.y));
        }
        data += &format!("L{} {}", num(end.x), num(end.y));
        canvas.path(&data, "none", Some((&theme.outline, OUTLINE_WIDTH)));
        if label.text.is_list {
            canvas.path(&bracket(label.area, end.x, label.side), "none", Some((&theme.outline, OUTLINE_WIDTH)));
        }
    }
}

/// Holds the names of a list, on the side of the marks.
fn bracket(area: Rect, x: f64, side: Side) -> String {
    let (sweep, tip) = if side == Side::Left { (1, x - BRACKET_RADIUS) } else { (0, x + BRACKET_RADIUS) };
    let (top, bottom) = (area.y, area.bottom());
    let arc = format!("A{BRACKET_RADIUS} {BRACKET_RADIUS} 0 0 {sweep}");
    let (first, last) = (num(top + BRACKET_RADIUS), num(bottom - BRACKET_RADIUS));
    let (x, tip) = (num(x), num(tip));
    format!("M{tip} {}{arc} {x} {first}L{x} {last}{arc} {tip} {}", num(top), num(bottom))
}

/// Draws the marks. Those that overlap have an edge in the colour of the plot, so that two are never seen as one.
fn draw_marks(canvas: &mut Canvas, marks: &[Mark], names: &[Name]) {
    let theme = canvas.theme;
    for mark in marks {
        let color = if mark.is_strong() { &theme.accent } else { &theme.link };
        let mut disc = |radius: f64, fill: &str, edge: Option<(&str, f64)>| {
            canvas.rect(Rect::centered(mark.at, 2.0 * radius, 2.0 * radius), radius, fill, edge);
        };
        if mark.has_ring() {
            disc(RING - 1.0, "none", Some((color, 2.0)));
        }
        if mark.is_crowded {
            let is_tinted = names.iter().any(|name| name.is_strong && name.corner == mark.corner());
            let backdrop = if is_tinted { theme.group(0) } else { &theme.canvas };
            disc(mark.radius() + EDGE / 2.0, color, Some((backdrop, EDGE)));
        } else {
            disc(mark.radius(), color, None);
        }
    }
}

fn draw_texts(canvas: &mut Canvas, labels: &[Label]) {
    let theme = canvas.theme;
    for Label { text, side, area, .. } in labels {
        let (x, anchor) = match side {
            Side::Right => (area.x, Anchor::Start),
            Side::Left => (area.right(), Anchor::End),
            Side::Top | Side::Bottom => (area.center().x, Anchor::Middle),
        };
        for line in &text.lines {
            let color = match line.style.weight {
                _ if line.is_strong => &theme.accent,
                Weight::Regular => &theme.secondary,
                _ => &theme.ink,
            };
            canvas.text(&line.text, Point::new(x, area.y + line.baseline), line.style, color, anchor);
        }
    }
}
