//! What stands at the ends of a link: a symbol, how many take part, and what they are called.

use std::collections::{BTreeMap, BTreeSet};

use super::BEND_RADIUS;
use super::render::BRIDGE;
use crate::geometry::{Point, Rect, corner_radii, rounded};
use crate::model::{Diagram, Edge, Tip};
use crate::shapes::ceil8;
use crate::svg::{Anchor, Canvas, Link};
use crate::text::{Fonts, LABEL};

/// Space between a text and the border of its element, along a flat link.
const INSET: f64 = 16.0;
/// Space between an upright link and its texts, with a symbol at one of its ends or not.
const BESIDE: (f64, f64) = (24.0, 16.0);
/// Half of the space between two upright links without any text.
const BARE: f64 = 16.0;
/// From the border of an element to the baseline of a text: under it, then above it.
const DROP: (f64, f64) = (30.0, 16.0);
/// Height of the capitals above the baseline, and room of the descenders under it.
const RISE: f64 = 15.0;
const FALL: f64 = 5.0;
/// A symbol goes a little further than a bare line.
const REACH: f64 = 1.0;
/// Straight line between a symbol and the first bend.
pub const SHAFT: f64 = 16.0;
/// Space kept around a text.
const CLEARANCE: f64 = 16.0;
/// Between a text and the flat link above or under it.
const NEXT: f64 = 7.0;

impl Tip {
    /// Room of its ink along the link and across it.
    fn ink(self) -> (f64, f64) {
        match self {
            Tip::Triangle => (20.0, 22.0),
            Tip::FilledDiamond | Tip::HollowDiamond => (28.0, 18.0),
            Tip::Open => (15.0, 16.0),
        }
    }

    /// Where the line stops, from the tip.
    fn shaft(self) -> f64 {
        if self == Tip::Open { 0.0 } else { self.ink().0 }
    }

    fn is_diamond(self) -> bool {
        matches!(self, Tip::FilledDiamond | Tip::HollowDiamond)
    }
}

/// The width of the texts at both ends of each link: how many, then what they are called.
#[derive(Debug, Clone, Default)]
pub struct Ends {
    widths: Vec<[[Option<f64>; 2]; 2]>,
    tips: Vec<[Option<Tip>; 2]>,
    /// The texts leave room for the diamonds, on all the links alike.
    has_diamonds: bool,
}

impl Ends {
    pub fn new(diagram: &Diagram, fonts: &Fonts) -> Self {
        let width = |text: &Option<String>| text.as_ref().map(|text| fonts.width(text, LABEL).ceil());
        let ends = |edge: &Edge| edge.ends.as_deref().cloned().unwrap_or_default();
        let tips: Vec<_> = diagram.edges().map(|edge| ends(edge).map(|end| end.tip)).collect();
        Self {
            widths: diagram.edges().map(|edge| ends(edge).map(|end| [width(&end.bounds), width(&end.role)])).collect(),
            has_diamonds: tips.iter().flatten().flatten().any(|tip| tip.is_diamond()),
            tips,
        }
    }

    fn widest(&self, link: usize) -> Option<f64> {
        self.widths[link].iter().flatten().flatten().copied().reduce(f64::max)
    }

    pub fn has_texts(&self, link: usize) -> bool {
        self.widest(link).is_some()
    }

    /// The shortest straight link that holds the texts of both ends.
    pub fn room(&self, link: usize) -> f64 {
        if !self.has_texts(link) {
            return 0.0;
        }
        let [from, to] = self.widths[link];
        // Two texts on the same side of the line meet, and one alone can go a little past the middle.
        let bounds = match (from[0], to[0]) {
            (Some(a), Some(b)) => 48.0 + 2.0 * a.max(b),
            (a, b) => a.or(b).map_or(0.0, |width| 32.0 + 2.0 * width),
        };
        let roles = match (from[1], to[1]) {
            (Some(a), Some(b)) => 48.0 + 2.0 * a.max(b),
            (a, b) => a.or(b).map_or(0.0, |width| 2.0 * width),
        };
        ceil8(bounds.max(roles)).max(128.0)
    }

    /// How far from an element the symbol of an end goes.
    pub fn straight(&self, link: usize, end: usize) -> f64 {
        self.tips[link][end].map_or(0.0, |tip| tip.ink().0)
    }

    /// The least distance between two links on the same side of an element, both flat or both upright.
    pub fn between(&self, a: usize, b: usize, is_flat: bool) -> f64 {
        let (a, b) = (self.beside(a, is_flat), self.beside(b, is_flat));
        (a.1 + b.0).max(b.1 + a.0)
    }

    /// Room kept on each side of a link: above it then under it, or on its left then on its right.
    fn beside(&self, link: usize, is_flat: bool) -> (f64, f64) {
        let widest = |text: usize| self.widths[link].iter().filter_map(|end| end[text]).reduce(f64::max);
        let (bounds, role) = (widest(0), widest(1));
        if !is_flat {
            let side = |width: Option<f64>| width.map_or(BARE, |width| BESIDE.0 + width + CLEARANCE);
            return (side(role), side(bounds));
        }
        let (above, below) = self.baselines();
        let ink = self.tips[link].iter().flatten().map(|tip| tip.ink().1 / 2.0).fold(0.0, f64::max);
        (bounds.map_or(ink, |_| above + RISE + NEXT), role.map_or(ink, |_| below + FALL + NEXT))
    }

    /// From a flat link to the baselines of its texts: the one above it, then the one under it.
    fn baselines(&self) -> (f64, f64) {
        if self.has_diamonds { (20.0, 32.0) } else { (14.0, 26.0) }
    }

    /// Where the texts of an end are written, next to a line that leaves the element at `tip`.
    pub fn texts(&self, link: usize, end: usize, tip: Point, before: Point) -> [Option<Rect>; 2] {
        let [bounds, role] = self.widths[link][end];
        let area = |x: f64, baseline: f64, width: f64| Rect::new(x, baseline - RISE, width, RISE + FALL);
        // The line starts a little outside of the border.
        let inset = INSET - REACH;
        if (tip.y - before.y).abs() < (tip.x - before.x).abs() {
            let (above, below) = self.baselines();
            let start = |width: f64| if before.x > tip.x { tip.x + inset } else { tip.x - inset - width };
            return [
                bounds.map(|width| area(start(width), tip.y - above, width)),
                role.map(|width| area(start(width), tip.y + below, width)),
            ];
        }
        let is_bare = self.tips[link] == [None; 2];
        let beside = if is_bare { BESIDE.1 } else { BESIDE.0 };
        let baseline = if before.y > tip.y { tip.y + DROP.0 - REACH } else { tip.y - DROP.1 + REACH };
        [
            bounds.map(|width| area(tip.x + beside, baseline, width)),
            role.map(|width| area(tip.x - beside - width, baseline, width)),
        ]
    }

    /// Everything that the ends of a link draw beside its line.
    pub fn areas(&self, link: usize, line: &[Point]) -> Vec<Rect> {
        let last = line.len() - 1;
        let ends = [(0, line[0], line[1]), (1, line[last], line[last - 1])];
        let areas = ends.into_iter().flat_map(|(end, tip, before)| {
            let symbol = self.tips[link][end].map(|symbol| {
                let (along, across) = symbol.ink();
                let center = tip.lerp(before, along / 2.0 / tip.distance(before).max(1.0));
                let is_flat = (tip.y - before.y).abs() < (tip.x - before.x).abs();
                let (width, height) = if is_flat { (along, across) } else { (across, along) };
                Rect::centered(center, width, height)
            });
            self.texts(link, end, tip, before).into_iter().chain([symbol]).flatten()
        });
        areas.collect()
    }
}

/// Lines that share some of their way, as the pieces between the points where they meet.
fn pieces(lines: &[Vec<Point>]) -> Vec<Vec<Point>> {
    // Coordinates in tenths, which can be compared.
    type Key = (i64, i64);
    let key = |point: Point| -> Key { ((point.x * 10.0).round() as i64, (point.y * 10.0).round() as i64) };
    let point = |(x, y): Key| Point::new(x as f64 / 10.0, y as f64 / 10.0);
    let vertices: BTreeSet<Key> = lines.iter().flat_map(|line| line.iter().map(|&point| key(point))).collect();
    let mut joined: BTreeMap<Key, BTreeSet<Key>> = BTreeMap::new();
    for run in lines.iter().flat_map(|line| line.windows(2)) {
        let (a, b) = (key(run[0]), key(run[1]));
        let is_between = |&&(x, y): &&Key| {
            (x == a.0 && x == b.0 && y >= a.1.min(b.1) && y <= a.1.max(b.1))
                || (y == a.1 && y == b.1 && x >= a.0.min(b.0) && x <= a.0.max(b.0))
        };
        // In order, whichever way the run goes.
        let stops: Vec<Key> = vertices.iter().filter(is_between).copied().collect();
        for pair in stops.windows(2) {
            joined.entry(pair[0]).or_default().insert(pair[1]);
            joined.entry(pair[1]).or_default().insert(pair[0]);
        }
    }
    let is_junction = |at: &Key| joined[at].len() != 2;
    let mut pieces = Vec::new();
    for start in joined.keys().filter(|at| is_junction(at)) {
        for &next in &joined[start] {
            let mut piece = vec![*start, next];
            while !is_junction(&piece[piece.len() - 1]) {
                let (before, at) = (piece[piece.len() - 2], piece[piece.len() - 1]);
                let after = joined[&at].iter().find(|&&other| other != before).expect("two neighbours");
                piece.push(*after);
            }
            // Each piece is found from both of its ends.
            if start < &piece[piece.len() - 1] {
                let is_straight = |a: Key, b: Key, c: Key| (a.0 == b.0 && b.0 == c.0) || (a.1 == b.1 && b.1 == c.1);
                let corners = (0..piece.len()).filter(|&at| {
                    at == 0 || at + 1 == piece.len() || !is_straight(piece[at - 1], piece[at], piece[at + 1])
                });
                pieces.push(corners.map(|at| point(piece[at])).collect());
            }
        }
    }
    pieces
}

/// The point at `distance` from `tip`, away from its element.
fn away(tip: Point, before: Point, distance: f64) -> Point {
    tip.lerp(before, distance / tip.distance(before).max(1e-9))
}

/// Links that share a line: the branches of a trunk, or a single link.
pub struct Joined {
    pieces: Vec<Vec<Point>>,
    /// The symbols, each with its tip and the corner before it.
    tips: Vec<(Tip, Point, Point)>,
    dashed: bool,
}

impl Joined {
    pub fn new<'e>(links: impl Iterator<Item = (&'e Edge, &'e [Point])>) -> Self {
        let mut tips: Vec<(Tip, Point, Point)> = Vec::new();
        let mut lines: Vec<Vec<Point>> = Vec::new();
        let mut is_dashed = false;
        for (edge, corners) in links {
            is_dashed |= edge.dashed;
            let mut line = corners.to_vec();
            let last = line.len() - 1;
            for (end, at, next) in [(0, 0, 1), (1, last, last - 1)] {
                let Some(tip) = edge.ends.as_ref().and_then(|ends| ends[end].tip) else { continue };
                let (point, before) = (away(corners[at], corners[next], REACH), corners[next]);
                line[at] = away(point, before, tip.shaft());
                if !tips.iter().any(|(_, known, _)| known.distance(point) < 0.5) {
                    tips.push((tip, point, before));
                }
            }
            lines.push(line);
        }
        let pieces = if lines.len() == 1 { lines } else { pieces(&lines) };
        Self { pieces, tips, dashed: is_dashed }
    }

    /// The lines as they are drawn, bends included.
    pub fn drawn(&self) -> Vec<Vec<Point>> {
        self.pieces.iter().map(|piece| rounded(piece, &corner_radii(piece, BEND_RADIUS, SHAFT))).collect()
    }

    /// Draws the lines, each one hidden around its `cuts`, then the symbols.
    pub fn draw<'t>(
        &self,
        canvas: &mut Canvas,
        cuts: Vec<Vec<f64>>,
        backdrop: &impl Fn(Point) -> &'t str,
        stroke: (&str, f64),
    ) {
        for (piece, cuts) in self.pieces.iter().zip(cuts) {
            let link = Link::plain(piece, BEND_RADIUS, SHAFT).dashed(self.dashed);
            canvas.link_in(&link.interrupted(cuts, stroke.1 / 2.0 + BRIDGE), stroke.0, stroke.1);
        }
        for &(tip, at, before) in &self.tips {
            let angle = (at.y - before.y).atan2(at.x - before.x).to_degrees();
            let (data, fill) = match tip {
                Tip::Triangle => ("M0 0L-20 -11L-20 11Z", backdrop(before)),
                Tip::FilledDiamond => ("M0 0L-14 -9L-28 0L-14 9Z", stroke.0),
                Tip::HollowDiamond => ("M0 0L-14 -9L-28 0L-14 9Z", backdrop(before)),
                Tip::Open => ("M-15 -8L0 0L-15 8", "none"),
            };
            canvas.symbol(data, at, angle, fill, stroke);
        }
    }
}

/// Writes the texts at both ends of a link.
pub fn write(canvas: &mut Canvas, ends: &Ends, link: usize, edge: &Edge, line: &[Point]) {
    let Some([first, second]) = edge.ends.as_deref() else { return };
    let last = line.len() - 1;
    for (index, end, tip, before) in [(0, first, line[0], line[1]), (1, second, line[last], line[last - 1])] {
        let areas = ends.texts(link, index, tip, before);
        for (text, area) in [&end.bounds, &end.role].into_iter().zip(areas) {
            if let (Some(text), Some(area)) = (text, area) {
                let at = Point::new(area.x, area.y + RISE);
                canvas.text(text, at, LABEL, &canvas.theme.ink, Anchor::Start);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_split_where_they_meet() {
        let at = |x: f64, y: f64| Point::new(x, y);
        let left = [at(0.0, 100.0), at(0.0, 50.0), at(40.0, 50.0), at(40.0, 0.0)];
        let right = [at(80.0, 100.0), at(80.0, 50.0), at(40.0, 50.0), at(40.0, 0.0)];
        let pieces = pieces(&[left.to_vec(), right.to_vec()]);
        // Two arms with a corner each, and the trunk.
        assert_eq!(pieces.iter().map(Vec::len).collect::<Vec<_>>(), [3, 2, 3]);
    }
}
