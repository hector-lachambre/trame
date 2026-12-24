//! Label placement along the links.
//!
//! Each label tries positions along its own link, on both sides. A position is valid only when the
//! label touches nothing: no node, no title, no frame, no link, no other label.

use crate::geometry::{Point, Rect, Size, resample};

/// Space between a label and its own link.
const GAP: f64 = 9.0;
const SIDE_GAP: f64 = 15.0;
const LINK_CLEARANCE: f64 = 5.0;
const NODE_CLEARANCE: f64 = 9.0;
const FRAME_CLEARANCE: f64 = 9.0;
const SYMBOL_CLEARANCE: f64 = 5.0;
/// Below this distance from a node or a frame, a label starts to look cramped.
const COMFORT: f64 = 16.0;
const STRANGER_CLEARANCE: f64 = 16.0;
/// Room that a label takes between its own upright link and the next one.
pub const BESIDE: f64 = SIDE_GAP + STRANGER_CLEARANCE + 1.0;
/// Distance between two positions tried for a label.
const SAMPLING: f64 = 4.0;
const CONDITION_REACH: f64 = 64.0;
/// Space that two labels always need.
pub const LABEL_CLEARANCE: Size = Size { width: 6.0, height: 6.0 };
/// Room kept free of labels at both ends of a link.
const END: f64 = 10.0;
/// Cost of a label on two lines that could take one.
const BROKEN: f64 = 5.0;

pub struct Obstacles<'a> {
    pub nodes: &'a [Rect],
    pub titles: &'a [Rect],
    pub frames: &'a [Rect],
    /// The labels that already have a place.
    pub labels: &'a [Rect],
    /// The symbols at the ends of the links.
    pub symbols: &'a [Rect],
    /// For each link, the frames that hold neither of its ends.
    pub foreign: &'a [Vec<usize>],
    /// The drawing without its labels.
    pub bounds: Rect,
    /// Space to leave between two labels when there is room, side by side and one above the other.
    pub between_labels: Size,
}

/// A link and the box around it, which spares most of the intersection tests.
struct Line<'a> {
    points: &'a [Point],
    bounds: Rect,
}

impl<'a> Line<'a> {
    fn new(points: &'a [Point]) -> Self {
        let (mut low, mut high) = (points[0], points[0]);
        for point in points {
            low = Point::new(low.x.min(point.x), low.y.min(point.y));
            high = Point::new(high.x.max(point.x), high.y.max(point.y));
        }
        Self { points, bounds: Rect::new(low.x, low.y, high.x - low.x, high.y - low.y).inflate(1.0) }
    }

    fn hits(&self, rect: Rect) -> bool {
        self.bounds.overlaps(rect) && rect.hit_by_line(self.points)
    }
}

/// Places every label, or returns the links whose label has no valid position.
///
/// When `strict`, a position that another link could claim is not valid either, nor one right under another label.
pub fn place(
    links: &[Vec<Point>],
    [sizes, narrow]: [&[Option<Size>]; 2],
    conditions: &[bool],
    obstacles: &Obstacles,
    strict: bool,
) -> Result<Vec<Option<Rect>>, Vec<usize>> {
    let sampled: Vec<Vec<Point>> = links.iter().map(|link| resample(link, SAMPLING)).collect();
    let lines: Vec<Line> = links.iter().map(|link| Line::new(link)).collect();
    let mut choices: Vec<(usize, Vec<(f64, Rect)>)> = sizes
        .iter()
        .enumerate()
        .filter_map(|(link, size)| {
            size.map(|size| {
                (link, {
                    let mut found = candidates(link, size, false, conditions[link], &lines, &sampled, obstacles);
                    if let Some(size) = narrow[link] {
                        found.extend(candidates(link, size, true, conditions[link], &lines, &sampled, obstacles));
                        found.sort_by(|a, b| a.0.total_cmp(&b.0));
                    }
                    found.retain(|choice| !(strict && is_ambiguous(choice.1, link, &lines)));
                    found
                })
            })
        })
        .collect();
    let stuck: Vec<usize> = choices.iter().filter(|(_, c)| c.is_empty()).map(|(link, _)| *link).collect();
    if !stuck.is_empty() {
        return Err(stuck);
    }
    // The label with the fewest options chooses first.
    choices.sort_by_key(|(link, candidates)| (candidates.len(), *link));
    let mut placed: Vec<Option<Rect>> = vec![None; links.len()];
    let mut failed = Vec::new();
    for (link, candidates) in choices {
        let find = |Size { width, height }: Size| {
            let around =
                |rect: Rect| Rect::centered(rect.center(), rect.width + 2.0 * width, rect.height + 2.0 * height);
            let others = || placed.iter().flatten().chain(obstacles.labels);
            let is_free = |rect: &Rect| others().all(|other| !around(*other).overlaps(*rect));
            candidates.iter().map(|(_, rect)| *rect).find(is_free)
        };
        // Two labels side by side can do with less, but one under the other they would read as a single text.
        let stacked = Size { height: obstacles.between_labels.height, ..LABEL_CLEARANCE };
        let least = if strict { stacked } else { LABEL_CLEARANCE };
        match find(obstacles.between_labels).or_else(|| find(least)) {
            Some(rect) => placed[link] = Some(rect),
            None => failed.push(link),
        }
    }
    if failed.is_empty() { Ok(placed) } else { Err(failed) }
}

/// Valid positions, best first. A narrow label is on two lines to fit beside its link, where nothing is comfortable.
fn candidates(
    link: usize,
    size: Size,
    is_narrow: bool,
    is_condition: bool,
    links: &[Line],
    sampled: &[Vec<Point>],
    obstacles: &Obstacles,
) -> Vec<(f64, Rect)> {
    let line = &sampled[link];
    let mut found = Vec::new();
    let steps = line.len() - 1;
    let stride = line.windows(2).map(|pair| pair[0].distance(pair[1])).fold(1.0, f64::max);
    for (i, &anchor) in line.iter().enumerate() {
        let t = i as f64 / steps as f64;
        if anchor.distance(line[0]) < END || anchor.distance(line[steps]) < END {
            continue;
        }
        for (penalty, rect) in around(anchor, size, line, stride).into_iter().skip(if is_narrow { 2 } else { 0 }) {
            // A label far from the point it annotates reads as someone else's.
            let detachment = distance_to(rect, anchor) - GAP;
            if detachment > 12.0 || !is_free(rect, links, obstacles) {
                continue;
            }
            // Between two links, a narrow label would be halfway.
            if is_narrow && is_ambiguous(rect.inflate(STRANGER_CLEARANCE), link, links) {
                continue;
            }
            let cramped = match is_narrow {
                true => BROKEN,
                false if is_cramped(rect, obstacles) => 24.0,
                false => 0.0,
            };
            let ambiguous = if is_ambiguous(rect, link, links) { 45.0 } else { 0.0 };
            // Inside a group that the link only goes through, the label seems to belong to it.
            let strays = obstacles.foreign[link].iter().any(|&frame| obstacles.frames[frame].overlaps(rect));
            let astray = if strays { 45.0 } else { 0.0 };
            // A label outside makes the whole drawing larger.
            let outside = if inside(obstacles.bounds, rect) { 0.0 } else { 40.0 };
            // The outcome of a decision is written where the link leaves it.
            let travelled = i as f64 * SAMPLING;
            let away = if is_condition {
                (travelled - CONDITION_REACH).max(0.0) / 4.0 + 10.0 * (t - 0.5).abs()
            } else {
                60.0 * (t - 0.5).abs()
            };
            found.push((away + penalty + cramped + ambiguous + astray + outside + 1.5 * detachment.max(0.0), rect));
        }
    }
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    found
}

/// The four ways to sit next to a point of the line without touching the line: above, below, then on each side.
fn around(anchor: Point, size: Size, line: &[Point], stride: f64) -> [(f64, Rect); 4] {
    let Size { width, height } = size;
    let beside_x = Rect::new(anchor.x - width / 2.0, f64::MIN / 4.0, width, f64::MAX / 2.0);
    let beside_y = Rect::new(f64::MIN / 4.0, anchor.y - height / 2.0, f64::MAX / 2.0, height);
    let reach = width + 24.0;
    let (mut top, mut bottom) = (anchor.y, anchor.y);
    let (mut left, mut right) = (anchor.x, anchor.x);
    let mut i = 0;
    while let Some(p) = line.get(i) {
        let beyond = p.distance(anchor) - reach;
        if beyond >= 0.0 {
            // Points are at most a stride apart, so the next ones are out of reach too.
            i += ((beyond / stride) as usize).max(1);
            continue;
        }
        if p.x >= beside_x.x && p.x <= beside_x.right() {
            (top, bottom) = (top.min(p.y), bottom.max(p.y));
        }
        if p.y >= beside_y.y && p.y <= beside_y.bottom() {
            (left, right) = (left.min(p.x), right.max(p.x));
        }
        i += 1;
    }
    [
        (0.0, Rect::new(anchor.x - width / 2.0, top - GAP - height, width, height)),
        (5.0, Rect::new(anchor.x - width / 2.0, bottom + GAP, width, height)),
        (3.0, Rect::new(right + SIDE_GAP, anchor.y - height / 2.0, width, height)),
        (6.0, Rect::new(left - SIDE_GAP - width, anchor.y - height / 2.0, width, height)),
    ]
}

fn distance_to(rect: Rect, point: Point) -> f64 {
    let dx = (rect.x - point.x).max(point.x - rect.right()).max(0.0);
    let dy = (rect.y - point.y).max(point.y - rect.bottom()).max(0.0);
    dx.hypot(dy)
}

fn inside(bounds: Rect, rect: Rect) -> bool {
    rect.x >= bounds.x && rect.y >= bounds.y && rect.right() <= bounds.right() && rect.bottom() <= bounds.bottom()
}

fn is_free(rect: Rect, links: &[Line], obstacles: &Obstacles) -> bool {
    let near_node = rect.inflate(NODE_CLEARANCE);
    if obstacles.nodes.iter().chain(obstacles.titles).any(|node| node.overlaps(near_node)) {
        return false;
    }
    if obstacles.symbols.iter().any(|symbol| symbol.overlaps(rect.inflate(SYMBOL_CLEARANCE))) {
        return false;
    }
    let near_line = rect.inflate(LINK_CLEARANCE);
    if links.iter().any(|link| link.hits(near_line)) {
        return false;
    }
    let near_frame = rect.inflate(FRAME_CLEARANCE);
    obstacles.frames.iter().all(|frame| !near_frame.hit_by_line(&outline(*frame)))
}

/// Whether another link passes close enough to claim the label.
fn is_ambiguous(rect: Rect, own: usize, links: &[Line]) -> bool {
    let around = rect.inflate(STRANGER_CLEARANCE);
    links.iter().enumerate().any(|(link, line)| link != own && line.hits(around))
}

fn is_cramped(rect: Rect, obstacles: &Obstacles) -> bool {
    let around = rect.inflate(COMFORT);
    obstacles.nodes.iter().any(|node| node.overlaps(around))
        || obstacles.frames.iter().any(|frame| around.hit_by_line(&outline(*frame)))
}

pub fn outline(rect: Rect) -> [Point; 5] {
    let (left, top, right, bottom) = (rect.x, rect.y, rect.right(), rect.bottom());
    [
        Point::new(left, top),
        Point::new(right, top),
        Point::new(right, bottom),
        Point::new(left, bottom),
        Point::new(left, top),
    ]
}
