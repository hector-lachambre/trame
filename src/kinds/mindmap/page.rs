//! The page: which branches go to the left and to the right, and how far each of them goes.

use super::branch::{CROWD, Curve, Fork};
use super::heights::Heights;
use super::idea::{Idea, Run};
use super::subject::Subject;
use crate::geometry::{Point, Size};
use crate::kinds::nesting::Nesting;
use crate::model::NodeId;
use crate::shapes::{ceil_to, ceil8};
use crate::svg::MARGIN;

/// Widest page before the texts get too small.
pub const WIDEST: f64 = 1584.0;
/// From a main run, then from another one, up to the top of a name on one line.
const MAIN_LINE: f64 = 32.0;
const LINE: f64 = 28.0;
/// Under the lowest run, for the end of its stroke.
const LAST_STROKE: f64 = 4.0;
/// Between a curve and what another branch holds.
const CLEARANCE: f64 = 16.0;
/// From so many main branches on, those of a side start from the same point.
const FAN: usize = 4;
/// How deep the branches start inside the subject, so that their ends are hidden.
const HIDDEN: f64 = 48.0;
/// Half of the width of a branch there, with a pixel more.
const HIDDEN_WIDTH: f64 = 7.0;
/// Below this distance, branches that start apart would look like one that is badly drawn.
const APART: f64 = 12.0;

/// The width of a curve: the least it takes, and what it takes when there is room.
#[derive(Debug, Clone, Copy, Default)]
struct Span {
    least: f64,
    wanted: f64,
}

const MAIN: Span = Span { least: 104.0, wanted: 168.0 };

impl Span {
    /// For ideas at this depth, on a main branch with so many levels.
    fn usual(levels: usize, depth: usize) -> Span {
        let (least, wanted) = match (levels, depth) {
            (..=2, _) => (80.0, 112.0),
            (3, 1) => (80.0, 80.0),
            (3, _) => (48.0, 48.0),
            (_, 1) => (56.0, 56.0),
            _ => (40.0, 40.0),
        };
        Span { least, wanted }
    }

    fn at_least(self, floor: f64) -> Span {
        Span { least: self.least.max(floor), wanted: self.wanted.max(floor) }
    }
}

/// Where everything stands. A run goes away from the subject.
pub struct Page {
    pub size: Size,
    pub center: Point,
    pub runs: Vec<Run>,
    /// Where each branch starts: under the subject for the main ones.
    pub forks: Vec<Fork>,
}

/// The main branches of a side, all measured outwards from the middle of the subject.
struct Side {
    mains: Vec<NodeId>,
    /// Where they start: how far from the middle, then how high for each of them.
    edge: f64,
    offsets: Vec<f64>,
    /// The width of the curve that leads to each of them.
    spans: Vec<Span>,
}

/// How far the branches go, whatever their side is.
struct Widths {
    /// The curves from an idea to those it holds.
    forks: Vec<Span>,
    /// From the start of the run of an idea to the farthest tip.
    reaches: Vec<f64>,
}

impl Page {
    pub fn new(nesting: &Nesting, ideas: &[Idea], subject: &Subject) -> Self {
        let mains: Vec<NodeId> = (0..ideas.len()).filter(|&id| nesting.depths[id] == 0).collect();
        let mut heights = Heights::new(nesting, ideas);
        let cut = best_cut(&mains, &heights, &Widths::new(nesting, ideas, &heights));
        let (left, right) = mains.split_at(cut);
        heights.balance([left, right]);
        if left.is_empty() {
            // The only branch goes straight on from the subject.
            heights.shifts[right[0]] = 0.0;
        }
        let widths = Widths::new(nesting, ideas, &heights);
        let sides = [left, right].map(|mains| Side::new(mains, &heights, subject));

        let radius = subject.radii.width;
        let [least_left, least_right] = sides.each_ref().map(|side| side.reach(&widths, |span| span.least));
        let wanted: f64 = sides.iter().map(|side| side.reach(&widths, |span| span.wanted)).sum();
        let around = 2.0 * (MARGIN + radius);
        let width = ceil_to(16.0, around + wanted).min(WIDEST).max(ceil_to(16.0, around + least_left + least_right));
        let room = width - around;
        let left_room = if left.is_empty() { 0.0 } else { (room / 2.0).min(room - least_right).max(least_left) };
        let rooms = [left_room, room - left_room];

        let mut signs = vec![1.0; ideas.len()];
        left.iter().for_each(|&main| signs[main] = -1.0);
        let mut runs = outward_runs(nesting, ideas, &heights, &widths, sides.iter().zip(rooms), radius);
        for id in 0..ideas.len() {
            signs[id] = nesting.nodes[id].holder.map_or(signs[id], |holder| signs[holder]);
        }

        let tops = (0..ideas.len())
            .map(|id| runs[id].y - ideas[id].extra - if nesting.depths[id] == 0 { MAIN_LINE } else { LINE });
        let half = MARGIN + subject.radii.height;
        let top = tops.fold(f64::INFINITY, f64::min);
        let bottom = runs.iter().map(|run| run.y).fold(0.0, f64::max);
        let middle = half.max(MARGIN - top).ceil();
        let height = ceil_to(4.0, middle + half.max(bottom + MARGIN + LAST_STROKE));
        // What a side does not use brings the subject closer to the middle of the page.
        let tip = |sign: f64| {
            runs.iter().zip(&signs).filter(|run| *run.1 == sign).map(|run| run.0.to).fold(radius, f64::max) - radius
        };
        let mut x = MARGIN + left_room + radius;
        if !left.is_empty() {
            x += (width / 2.0 - x).clamp(tip(-1.0) - rooms[0], rooms[1] - tip(1.0));
        }

        let center = Point::new(x, middle);
        for (run, sign) in runs.iter_mut().zip(&signs) {
            let across = |distance: f64| center.x + sign * distance;
            *run = Run { from: across(run.from), to: across(run.to), y: (center.y + run.y).round() };
        }
        let mut forks = vec![Fork { start: center, branches: 0 }; ideas.len()];
        for (id, children) in nesting.children.iter().enumerate() {
            let start = Point::new(runs[id].to, runs[id].y);
            children.iter().for_each(|&child| forks[child] = Fork { start, branches: children.len() });
        }
        for side in &sides {
            for (at, &main) in side.mains.iter().enumerate() {
                let Point { x, y } = side.start(at);
                let start = Point::new(center.x + signs[main] * x, center.y + y);
                forks[main] = Fork { start, branches: side.mains.len() };
            }
        }
        Self { size: Size { width, height }, center, runs, forks }
    }
}

/// The runs as if every branch went to the right of the middle of the subject. Each side has its room for the branches.
fn outward_runs<'s>(
    nesting: &Nesting,
    ideas: &[Idea],
    heights: &Heights,
    widths: &Widths,
    sides: impl Iterator<Item = (&'s Side, f64)>,
    radius: f64,
) -> Vec<Run> {
    let mut runs = vec![Run::default(); ideas.len()];
    let mut gaps: Vec<f64> = widths.forks.iter().map(|fork| fork.least).collect();
    for (side, room) in sides {
        for (&main, span) in side.mains.iter().zip(side.share(widths, room, &mut gaps)) {
            runs[main].from = radius + span;
        }
    }
    for (id, idea) in ideas.iter().enumerate() {
        let mut run = Run { y: heights.shifts[id], ..runs[id] };
        if let Some(holder) = nesting.nodes[id].holder {
            run.from = runs[holder].to + gaps[holder];
            run.y += runs[holder].y;
        }
        runs[id] = Run { to: run.from + idea.width, ..run };
    }
    runs
}

/// How many of the main branches go to the left, so that both sides have the same height, then the same width.
fn best_cut(mains: &[NodeId], heights: &Heights, widths: &Widths) -> usize {
    let (above, below) = heights.sides(mains);
    let farthest = |reach: &mut f64, main: &NodeId| {
        *reach = reach.max(MAIN.least + widths.reaches[*main]);
        Some(*reach)
    };
    let left: Vec<f64> = mains.iter().scan(0.0, farthest).collect();
    let mut right: Vec<f64> = mains.iter().rev().scan(0.0, farthest).collect();
    right.reverse();
    let flaws = |cut: usize| {
        let (heights, reaches) = ((above[cut - 1], below[cut]), (left[cut - 1], right[cut]));
        [
            heights.0.max(heights.1),
            (heights.0 - heights.1).abs(),
            reaches.0 + reaches.1,
            (reaches.0 - reaches.1).abs(),
            cut.abs_diff(mains.len() - cut) as f64,
        ]
    };
    let compare = |a: &usize, b: &usize| flaws(*a).partial_cmp(&flaws(*b)).expect("every length is a number");
    (1..mains.len()).min_by(compare).unwrap_or(0)
}

impl Widths {
    fn new(nesting: &Nesting, ideas: &[Idea], heights: &Heights) -> Self {
        let count = ideas.len();
        let mut levels = vec![1; count];
        for id in (0..count).rev() {
            if let Some(holder) = nesting.nodes[id].holder {
                levels[holder] = levels[holder].max(levels[id] + 1);
            }
        }
        for id in 0..count {
            // Those of the whole main branch.
            levels[id] = nesting.nodes[id].holder.map_or(levels[id], |holder| levels[holder]);
        }
        let mut forks = vec![Span::default(); count];
        let mut reaches: Vec<f64> = ideas.iter().map(|idea| idea.width).collect();
        for id in (0..count).rev().filter(|&id| !nesting.children[id].is_empty()) {
            let children = &nesting.children[id];
            let climb = children.iter().map(|&child| heights.shifts[child].abs()).fold(0.0, f64::max);
            forks[id] = Span::usual(levels[id], nesting.depths[id] + 1).at_least(ceil8(climb / 2.0));
            reaches[id] += forks[id].least + children.iter().map(|&child| reaches[child]).fold(0.0, f64::max);
        }
        Self { forks, reaches }
    }
}

impl Side {
    fn new(mains: &[NodeId], heights: &Heights, subject: &Subject) -> Self {
        let apart = (mains.len() < FAN).then(|| Self::apart(mains, heights, subject)).flatten();
        apart
            .filter(|side| side.is_clear(heights, subject.radii.width))
            .unwrap_or_else(|| Self::fan(mains, heights, subject))
    }

    /// Up to three branches, that start one under the other.
    fn apart(mains: &[NodeId], heights: &Heights, subject: &Subject) -> Option<Self> {
        let offsets: &[f64] = match mains.len() {
            0 => &[],
            1 => &[0.0],
            2 => &[-20.0, 20.0],
            _ => &[-36.0, 0.0, 36.0],
        };
        let Size { width, height } = subject.radii;
        let edge = width - HIDDEN;
        let highest = height * (1.0 - (edge / width).powi(2)).sqrt() - HIDDEN_WIDTH;
        let scale = offsets.first().map_or(1.0, |first| (highest / first.abs()).min(1.0));
        if mains.len() > 1 && highest < APART {
            return None;
        }
        let offsets: Vec<f64> = offsets.iter().map(|offset| scale * offset).collect();
        let span = |(&main, offset): (&NodeId, &f64)| MAIN.at_least(ceil8((heights.shifts[main] - offset).abs() / 3.0));
        let spans = mains.iter().zip(&offsets).map(span).collect();
        Some(Self { mains: mains.to_vec(), edge, offsets, spans })
    }

    /// Any number of branches, that start from the same point and go as far as each other: they never cross.
    fn fan(mains: &[NodeId], heights: &Heights, subject: &Subject) -> Self {
        let Size { width, height } = subject.radii;
        let inset = ceil8(width * (1.0 - (1.0 - (HIDDEN_WIDTH / height).powi(2)).sqrt())).max(8.0);
        let climb = mains.iter().map(|&main| heights.shifts[main].abs()).fold(0.0, f64::max);
        let steepest = if mains.len() < CROWD { 3.0 } else { 2.0 };
        let spans = vec![MAIN.at_least(ceil8(climb / steepest)); mains.len()];
        Self { mains: mains.to_vec(), edge: width - inset, offsets: vec![0.0; mains.len()], spans }
    }

    fn start(&self, at: usize) -> Point {
        Point::new(self.edge, self.offsets[at])
    }

    fn is_fan(&self) -> bool {
        self.offsets.len() > 1 && self.offsets[0] == 0.0
    }

    /// Whether each branch stays clear of the others and of what they hold, whichever widths they end up with.
    fn is_clear(&self, heights: &Heights, radius: f64) -> bool {
        let end = |at: usize, span: f64| Point::new(radius + span, heights.shifts[self.mains[at]]);
        let fork = |at: usize| Fork { start: self.start(at), branches: self.mains.len() };
        let pairs = (0..self.mains.len()).flat_map(|a| (0..self.mains.len()).map(move |b| (a, b)));
        pairs.filter(|(a, b)| a != b).all(|(far, near)| {
            let (nearest, farthest) = (self.spans[near].least, self.spans[far].wanted);
            let curve = Curve::main(fork(far), end(far, farthest));
            let other = Curve::main(fork(near), end(near, nearest));
            let extent = heights.extents[self.mains[near]];
            let y = other.y_at(radius + nearest);
            let sign = (far as f64 - near as f64).signum();
            let limit = if sign > 0.0 { y + extent.below } else { y - extent.above - MAIN_LINE };
            let is_beside = nearest >= farthest || sign * (curve.y_at(radius + nearest) - limit) >= CLEARANCE;
            let apart = (self.offsets[far] - self.offsets[near]).abs();
            is_beside
                && (1..=8).all(|step| {
                    let x = self.edge + (radius + nearest.min(farthest) - self.edge) * f64::from(step) / 8.0;
                    sign * (curve.y_at(x) - other.y_at(x)) >= apart - 0.5
                })
        })
    }

    /// From the subject to the farthest tip.
    fn reach(&self, widths: &Widths, width: impl Fn(Span) -> f64) -> f64 {
        let reach = |(&main, &span): (&NodeId, &Span)| {
            let fork = widths.forks[main];
            width(span) + widths.reaches[main] + width(fork) - fork.least
        };
        self.mains.iter().zip(&self.spans).map(reach).fold(0.0, f64::max)
    }

    /// Gives the room that is left to the first fork of each main branch, whose width is in `gaps`, then to the curve that
    /// leads to it. Returns the widths of these curves.
    fn share(&self, widths: &Widths, room: f64, gaps: &mut [f64]) -> Vec<f64> {
        let mut spans = Vec::with_capacity(self.mains.len());
        for (&main, span) in self.mains.iter().zip(&self.spans) {
            let mut left = room - span.least - widths.reaches[main];
            let mut take = |Span { least, wanted }: Span| {
                let more = ((left / 8.0).floor() * 8.0).clamp(0.0, wanted - least);
                left -= more;
                least + more
            };
            gaps[main] = take(widths.forks[main]);
            spans.push(take(*span));
        }
        if self.is_fan() {
            let shared = spans.iter().copied().fold(f64::INFINITY, f64::min);
            spans.fill(shared);
        }
        spans
    }
}
