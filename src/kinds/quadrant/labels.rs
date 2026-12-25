//! The marks of a quadrant, their texts, and what a label needs to stand somewhere.

use std::f64::consts::{FRAC_1_SQRT_2, SQRT_2};
use std::rc::Rc;

use super::language::Corner;
use crate::geometry::{Point, Rect, Side, Size, crossing, length};
use crate::model::Node;
use crate::svg::num;
use crate::text::{Fonts, Style, Weight};

const NAME: Style = Style { size: 20.0, weight: Weight::Medium, line_height: 26.0 };
const STRONG_NAME: Style = Style { size: 21.0, weight: Weight::SemiBold, line_height: 26.0 };
const DESCRIPTION: Style = Style { size: 18.0, weight: Weight::Regular, line_height: 24.0 };
/// The usual width of a text, then those it can take when the room is scarce.
const LIMITS: [f64; 4] = [288.0, 224.0, 176.0, 128.0];
/// Between the names of a list.
const LIST_GAP: f64 = 10.0;
/// From the top of a name to its baseline, and to its middle.
const ASCENT: f64 = 20.0;
const HALF_NAME: f64 = NAME.line_height / 2.0;

/// Outer radius of the ring around the highlighted mark.
pub const RING: f64 = 15.0;
const RADIUS: f64 = 7.0;
const STRONG_RADIUS: f64 = 9.0;
/// Closer than this to another one, a mark has no ring, and only a leader tells which name is its own.
pub const TOO_CLOSE: f64 = 24.0;
/// Between the outline of a cluster and its marks, and the radius of its corners.
const CLUSTER_PADDING: f64 = 10.0;
pub const CLUSTER_RADIUS: f64 = 12.0;

/// Clear space around a label, on its sides then over and under it, and around a leader.
const CLEARANCE: (f64, f64) = (16.0, 10.0);
/// Added over and under a text with a description, so that the next name is not read as one more line of it.
const DESCRIBED: f64 = 6.0;
const LEADER_CLEARANCE: f64 = 8.0;
/// What a label keeps free beyond its end, so that the next mark does not seem to be its own.
const END_CLEARANCE: f64 = 12.0;
/// A distance that is just enough is enough.
const ROUNDING: f64 = 0.01;
/// Between the end of a leader and the text.
const LEADER_GAP: f64 = 10.0;
/// Radius of the turn of a leader, and what it takes on both sides of the corner.
pub const TURN: f64 = 16.0;
pub const TURN_LENGTH: f64 = TURN * (SQRT_2 - 1.0);
/// The straight run of a leader before its end.
const END_RUN: f64 = 6.0;
/// The bracket of a list turns towards the text at both ends.
pub const BRACKET_RADIUS: f64 = 6.0;

/// A place on the axes, with the items that stand there.
pub struct Mark<'a> {
    pub score: Point,
    pub items: Vec<&'a Node>,
    pub at: Point,
    pub is_crowded: bool,
}

impl<'a> Mark<'a> {
    pub fn new(score: Point, items: Vec<&'a Node>) -> Self {
        Self { score, items, at: score, is_crowded: false }
    }

    pub fn is_strong(&self) -> bool {
        self.items.iter().any(|item| item.highlighted)
    }

    pub fn corner(&self) -> Corner {
        Corner::of(self.score)
    }

    /// The highlighted one has a ring around it.
    pub fn has_ring(&self) -> bool {
        self.is_strong() && !self.is_crowded
    }

    pub fn radius(&self) -> f64 {
        if self.has_ring() { STRONG_RADIUS } else { RADIUS }
    }

    pub fn reach(&self) -> f64 {
        if self.has_ring() { RING } else { RADIUS }
    }

    pub fn area(&self) -> Rect {
        Rect::centered(self.at, 2.0 * self.reach(), 2.0 * self.reach())
    }

    /// From its centre to a label that needs no leader.
    pub fn beside(&self, side: Side) -> f64 {
        match side {
            Side::Top | Side::Bottom => self.reach() + 12.0,
            _ if self.has_ring() => RING + 11.0,
            _ => RADIUS + 13.0,
        }
    }
}

/// What has a label of its own: a mark, or a cluster of marks too close to be named one by one.
pub struct Spot {
    /// The marks it holds, by their rank.
    pub marks: Vec<usize>,
    /// The same text, narrower and narrower.
    pub texts: Vec<Rc<Text>>,
}

pub struct Line {
    pub text: String,
    pub style: Style,
    /// From the top of the label.
    pub baseline: f64,
    pub is_strong: bool,
}

pub struct Text {
    pub lines: Vec<Line>,
    pub size: Size,
    /// Whether it names several items, behind a bracket.
    pub is_list: bool,
    is_described: bool,
}

impl Text {
    /// Writes items one under the other, each with its name.
    fn new(items: &[(String, &Node)], limit: f64, fonts: &Fonts) -> Self {
        let mut lines = Vec::new();
        let mut bottom = -LIST_GAP;
        for (name, item) in items {
            bottom += LIST_GAP;
            let is_strong = item.highlighted;
            let style = if is_strong { STRONG_NAME } else { NAME };
            for text in fonts.wrap(name, style, limit) {
                lines.push(Line { text, style, baseline: bottom + ASCENT, is_strong });
                bottom += style.line_height;
            }
            for text in item.description.iter().flat_map(|text| fonts.wrap(text, DESCRIPTION, limit)) {
                lines.push(Line { text, style: DESCRIPTION, baseline: bottom + ASCENT - 1.0, is_strong: false });
                bottom += DESCRIPTION.line_height;
            }
        }
        let width = lines.iter().map(|line| fonts.width(&line.text, line.style)).fold(0.0, f64::max);
        let is_described = items.iter().any(|(_, item)| item.description.is_some());
        Self { lines, size: Size { width, height: bottom }, is_list: items.len() > 1, is_described }
    }
}

impl Spot {
    /// The names of a cluster come with their numbers, from top to bottom: nothing else tells its marks apart.
    fn new(mut ranks: Vec<usize>, marks: &[Mark], fonts: &Fonts) -> Self {
        let is_cluster = ranks.len() > 1;
        ranks.sort_by(|&a, &b| {
            let (a, b) = (marks[a].score, marks[b].score);
            b.y.total_cmp(&a.y).then(a.x.total_cmp(&b.x))
        });
        let named = |mark: &Mark, title: &str| {
            let Point { x, y } = mark.score;
            if is_cluster { format!("{title}\u{a0}({},\u{a0}{})", num(x), num(y)) } else { title.to_owned() }
        };
        let items = ranks.iter().flat_map(|&rank| marks[rank].items.iter().map(move |item| (rank, *item)));
        let items: Vec<_> = items.map(|(rank, item)| (named(&marks[rank], &item.title), item)).collect();
        // A list keeps its usual width: broken names would hide where each one starts.
        let limits = if items.len() > 1 { &LIMITS[..1] } else { &LIMITS };
        let mut texts: Vec<Rc<Text>> = limits.iter().map(|&limit| Rc::new(Text::new(&items, limit, fonts))).collect();
        texts.dedup_by(|narrow, wide| narrow.size == wide.size);
        Self { marks: ranks, texts }
    }

    /// A spot for each mark, but for those closer than `distance`, which make clusters.
    pub fn gather(marks: &[Mark], distance: f64, fonts: &Fonts) -> Vec<Self> {
        let marked: Vec<&Mark> = marks.iter().collect();
        neighbours(&marked, distance).into_iter().map(|ranks| Self::new(ranks, marks, fonts)).collect()
    }

    pub fn size(&self) -> Size {
        self.texts[0].size
    }

    pub fn is_list(&self) -> bool {
        self.texts[0].is_list
    }

    /// The outline of a cluster.
    pub fn outline(&self, marks: &[Mark]) -> Option<Rect> {
        let area = self.marks.iter().map(|&mark| marks[mark].area()).reduce(Rect::union)?;
        (self.marks.len() > 1).then(|| area.inflate(CLUSTER_PADDING))
    }
}

/// The marks of a same quarter that are at most at this `distance` from each other, directly or through others.
pub fn neighbours(marks: &[&Mark], distance: f64) -> Vec<Vec<usize>> {
    let mut groups: Vec<Vec<usize>> = Vec::new();
    for (rank, mark) in marks.iter().enumerate() {
        let is_near =
            |&other: &usize| marks[other].corner() == mark.corner() && marks[other].at.distance(mark.at) <= distance;
        let (near, mut others): (Vec<_>, Vec<_>) = groups.into_iter().partition(|group| group.iter().any(is_near));
        others.push(near.into_iter().flatten().chain([rank]).collect());
        groups = others;
    }
    groups
}

/// A text at its place.
#[derive(Clone)]
pub struct Label {
    /// The rank of the spot it names.
    pub spot: usize,
    pub text: Rc<Text>,
    /// Where it stands from its mark.
    pub side: Side,
    pub area: Rect,
    /// From the edge of the mark to the text or its bracket, with its corner in the middle.
    pub leader: Option<[Point; 3]>,
}

impl Label {
    /// Places a text on a `side` of its mark, at a `distance`, and `offset` along this side. Nothing when no leader can be
    /// drawn between them.
    pub fn around(mark: &Mark, spot: usize, text: &Rc<Text>, side: Side, distance: f64, offset: f64) -> Option<Self> {
        let Size { width, height } = text.size;
        let edge = beyond(mark.at, side, distance, offset);
        let area = match side {
            Side::Right => Rect::new(edge.x, edge.y - HALF_NAME, width, height),
            Side::Left => Rect::new(edge.x - width, edge.y - HALF_NAME, width, height),
            Side::Top => Rect::new(edge.x - width / 2.0, edge.y - height, width, height),
            Side::Bottom => Rect::new(edge.x - width / 2.0, edge.y, width, height),
        };
        let is_beside = offset == 0.0 && distance <= RING + 12.0;
        let leader =
            if is_beside { None } else { Some(leader(mark.at, mark.reach(), side, distance - LEADER_GAP, offset)?) };
        Some(Self { spot, text: Rc::clone(text), side, area, leader })
    }

    /// Places a list on the left or on the right of the `outline` of its marks, `gap` away, as close to their middle as the
    /// `room` allows. The outline has round corners.
    pub fn along(
        outline: Rect,
        radius: f64,
        spot: usize,
        text: &Rc<Text>,
        side: Side,
        gap: f64,
        room: Rect,
    ) -> Option<Self> {
        let Size { width, height } = text.size;
        let middle = outline.center().y;
        let (x, center) = match side {
            Side::Left => (outline.x - gap - width, outline.x + radius),
            _ => (outline.right() + gap, outline.right() - radius),
        };
        let y = (middle - height / 2.0).min(room.bottom() - height).max(room.y);
        // The leader goes straight to the bracket when it can, and otherwise leaves from a corner of the outline.
        let end = middle.max(y + BRACKET_RADIUS).min(y + height - BRACKET_RADIUS);
        let start = Point::new(center, end.max(outline.y + radius).min(outline.bottom() - radius));
        let offset = end - start.y;
        let offset =
            if offset == 0.0 { 0.0 } else { offset.signum() * offset.abs().max((radius + TURN_LENGTH) / SQRT_2) };
        let leader = leader(start, radius, side, radius + gap - LEADER_GAP, offset)?;
        Some(Self { spot, text: Rc::clone(text), side, area: Rect::new(x, y, width, height), leader: Some(leader) })
    }

    pub fn length(&self) -> f64 {
        self.leader.map_or(0.0, |leader| length(&leader))
    }

    /// Whether two labels are too close, leaders included.
    pub fn clashes(&self, other: &Label) -> bool {
        let is_reached = |label: &Label, by: &Label| {
            by.leader.is_some_and(|leader| label.area.inflate(LEADER_CLEARANCE).hit_by_line(&leader))
        };
        let is_described = self.text.is_described || other.text.is_described;
        cleared(self.area, if is_described { DESCRIBED } else { 0.0 }).overlaps(other.area)
            || is_reached(self, other)
            || is_reached(other, self)
            || self.leader.zip(other.leader).is_some_and(|(a, b)| leaders_are_close(a, b))
    }

    /// Whether it stays in its `room`.
    pub fn is_inside(&self, room: Rect) -> bool {
        let Rect { x, y, .. } = self.area;
        let room = room.inflate(ROUNDING);
        x > room.x && y > room.y && self.area.right() < room.right() && self.area.bottom() < room.bottom()
    }

    /// Whether it is too close to a mark which is not its own.
    pub fn covers(&self, mark: &Mark) -> bool {
        let is_passed = |leader: [Point; 3]| {
            let distance = |segment: &[Point]| mark.at.distance_to_segment(segment[0], segment[1]);
            leader.windows(2).any(|segment| distance(segment) < mark.reach() + LEADER_CLEARANCE)
        };
        self.reserved().overlaps(mark.area()) || self.leader.is_some_and(is_passed)
    }

    pub fn covers_cluster(&self, outline: Rect) -> bool {
        let is_entered = |leader: [Point; 3]| outline.inflate(LEADER_CLEARANCE).hit_by_line(&leader);
        self.reserved().overlaps(outline) || self.leader.is_some_and(is_entered)
    }

    /// The area that no other mark can enter.
    fn reserved(&self) -> Rect {
        let beyond = END_CLEARANCE * self.side.step().0 as f64;
        cleared(self.area.union(self.area.translate(beyond, 0.0)), 0.0)
    }
}

/// An area with the space around it, and `more` over and under it.
fn cleared(area: Rect, more: f64) -> Rect {
    let (beside, over) = (CLEARANCE.0 - ROUNDING, CLEARANCE.1 + more - ROUNDING);
    Rect::new(area.x - beside, area.y - over, area.width + 2.0 * beside, area.height + 2.0 * over)
}

/// The point at a `distance` from another one on one `side`, and `offset` along this side.
fn beyond(from: Point, side: Side, distance: f64, offset: f64) -> Point {
    let (dx, dy) = side.step();
    let (dx, dy) = (dx as f64, dy as f64);
    Point::new(from.x + dx * distance + dy.abs() * offset, from.y + dy * distance + dx.abs() * offset)
}

/// Goes from a disc to a point, straight or leaving at 45 degrees before it turns towards the text.
fn leader(center: Point, radius: f64, side: Side, distance: f64, offset: f64) -> Option<[Point; 3]> {
    let point = |distance, offset| beyond(center, side, distance, offset);
    let end = point(distance, offset);
    if offset == 0.0 {
        return (distance >= radius + END_RUN).then(|| [point(radius, 0.0), end, end]);
    }
    let bend = offset.abs();
    let has_room = bend * SQRT_2 - TURN_LENGTH >= radius - ROUNDING && distance - bend >= TURN_LENGTH + END_RUN;
    let start = radius * FRAC_1_SQRT_2;
    has_room.then(|| [point(start, start * offset.signum()), point(bend, offset), end])
}

fn leaders_are_close(a: [Point; 3], b: [Point; 3]) -> bool {
    let segments = |line: [Point; 3]| [(line[0], line[1]), (line[1], line[2])];
    let is_near = |ends: [Point; 3], line: [Point; 3]| {
        ends.iter().any(|end| segments(line).iter().any(|(a, b)| end.distance_to_segment(*a, *b) < LEADER_CLEARANCE))
    };
    let crosses = segments(a).iter().any(|a| segments(b).iter().any(|b| crossing(*a, *b).is_some()));
    crosses || is_near(a, b) || is_near(b, a)
}
