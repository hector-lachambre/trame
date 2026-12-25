//! The way of the dependencies between the rows: around every bar, with as few bends and crossings as possible.
//!
//! A link leaves a task under or beside its end, and reaches the next one on its left side or above its start. The search
//! goes along the lanes between the rows and on both sides of the shapes, so there is always a way that hides nothing.

use std::cmp::Reverse;
use std::collections::BinaryHeap;

use crate::geometry::Point;

/// Clear space between a link and the shapes it goes around.
const CLEARANCE: f64 = 6.0;
/// Between two links that go side by side, and the least there can be.
const APART: f64 = 10.0;
const CLOSEST: f64 = 5.0;
/// Between a link and the mark that ends a slack.
const CROWDED: f64 = 8.0;
/// Places are rounded to a hundredth, the edges they are compared with are not.
const ROUNDING: f64 = 0.011;
/// The lanes that a link can take: how far they are from each other, and how many on each side of a shape.
const LANE: f64 = 5.0;
const LANES: usize = 7;
/// Two places closer than this make a step that looks like a mistake: a link only knows one of them.
const STEP: f64 = 3.0;
/// The radius of the corners of a bar, when there is room.
pub const CORNER: f64 = 4.0;
/// From the end of a bar to where a link leaves it, or reaches it from above.
const INSET: f64 = 6.0;
/// The least of it, and the most: how far a bar can be left from its end, and reached from its start.
const EDGE: f64 = 2.0;
const REACH: f64 = 44.0;
/// The part of a diamond that a link can touch, on both sides of its point.
const DIAMOND_REACH: f64 = 0.65;
/// From the last bend to the shape: the bend itself, a straight run, the arrowhead and the space after it.
const LANDING: f64 = 21.0;
/// Up to there from its end, a crossing costs more and more: it hides the arrowhead.
const HEAD: f64 = 20.0;
/// How far on the left of the first bar a link may have to go.
pub const MARGIN: f64 = 32.0;

/// What a bend, a crossing and the crossing of a slack are worth, in units of length.
const BEND: f64 = 40.0;
const CROSSING: f64 = 60.0;
const SLACK: f64 = 12.0;
/// Each unit out of the middle of the space between two rows, out of the usual place on a bar, and on a diamond.
const OFF_CENTER: f64 = 0.5;
const OFF_BAR: f64 = 1.2;
const OFF_POINT: f64 = 3.0;
/// Each unit along a graduation, where a link looks like a part of the scale, and beside a link that could be shared.
const ON_GRADUATION: f64 = 0.3;
const UNSHARED: f64 = 0.5;
/// A link that goes with another one from the same task, or to the same task, adds less to the drawing.
const SHARED: f64 = 0.7;
/// Two links with no end in common cannot share a lane, unless there is no other way.
const OVERLAP: f64 = 2000.0;
/// Rounds where each link looks again for its way, once the others have theirs.
const ROUNDS: usize = 2;

/// What a row shows: its bar or its diamond, and the slack after it.
#[derive(Debug, Clone, Copy)]
pub struct Shape {
    pub left: f64,
    pub right: f64,
    pub middle: f64,
    pub half_height: f64,
    pub is_diamond: bool,
    /// Where the slack stops.
    pub slack: Option<f64>,
}

impl Shape {
    fn top(self) -> f64 {
        self.middle - self.half_height
    }

    fn bottom(self) -> f64 {
        self.middle + self.half_height
    }

    fn center(self) -> f64 {
        f64::midpoint(self.left, self.right)
    }

    /// From its middle to its edge, at this abscissa.
    fn half_height_at(self, x: f64) -> f64 {
        if self.is_diamond { self.half_height - (x - self.center()).abs() } else { self.half_height }
    }

    /// Where a link can leave it from above or from under.
    fn exits(self) -> Ports {
        let Self { left, right, .. } = self;
        let usual = self.center().max(right - INSET);
        self.point().unwrap_or(Ports {
            first: usual.min((left + EDGE).max(right - REACH)),
            last: right - EDGE,
            usual,
            off: OFF_BAR,
        })
    }

    /// The same, on the way to another shape. A diamond right after the end of a bar is reached straight on its point: the
    /// link then goes along the edge of the bar.
    fn exits_to(self, next: Shape) -> Ports {
        let exits = self.exits();
        let is_next = next.is_diamond && !self.is_diamond && (next.center() - self.right).abs() < EDGE;
        if is_next { Ports { last: self.right, ..exits } } else { exits }
    }

    /// Where a link can reach it from above or from under.
    fn entries(self) -> Ports {
        let Self { left, right, .. } = self;
        let usual = self.center().min(left + INSET);
        // In the first half of the bar, where it starts, unless it is a short one.
        let half = self.center().max(left + 2.0 * INSET);
        self.point().unwrap_or(Ports {
            first: left + EDGE,
            last: usual.max((right - EDGE).min(half).min(left + REACH)),
            usual,
            off: OFF_BAR,
        })
    }

    /// The point of a diamond, and what is close to it on its sides.
    fn point(self) -> Option<Ports> {
        let (usual, reach) = (self.center(), DIAMOND_REACH * self.half_height);
        self.is_diamond.then_some(Ports { first: usual - reach, last: usual + reach, usual, off: OFF_POINT })
    }
}

/// Where a link can touch the top or the bottom of a shape.
#[derive(Debug, Clone, Copy)]
struct Ports {
    first: f64,
    last: f64,
    usual: f64,
    /// The cost of each unit out of the usual place.
    off: f64,
}

impl Ports {
    fn cost(self, x: f64) -> f64 {
        self.off * (x - self.usual).abs()
    }

    fn nearest(self, x: f64) -> f64 {
        x.clamp(self.first, self.last)
    }

    fn contains(self, x: f64) -> bool {
        (self.first - ROUNDING..=self.last + ROUNDING).contains(&x)
    }
}

/// The parts whose place is between two others.
fn between(parts: &[Part], from: f64, to: f64) -> &[Part] {
    let first = parts.partition_point(|part| part.at < from);
    &parts[first..first + parts[first..].partition_point(|part| part.at <= to)]
}

/// To a hundredth, as the drawing is written: two places that should be the same are.
pub fn snap(at: f64) -> f64 {
    (at * 100.0).round() / 100.0
}

/// Where the links can go: they stay between two limits, and out of the graduations when they can.
pub struct Plot {
    pub left: f64,
    pub right: f64,
    pub graduations: Vec<f64>,
}

type Line = Vec<Point>;

/// The line of each link, from the edge of a shape to the edge of another one. `links` are ranks of `shapes`, which go from
/// top to bottom.
pub fn route(shapes: &[Shape], links: &[(usize, usize)], plot: &Plot) -> Vec<Line> {
    let mut order: Vec<usize> = (0..links.len()).collect();
    order.sort_by_key(|&link| (links[link].0.abs_diff(links[link].1), link));
    let mut lines: Vec<Line> = vec![Vec::new(); links.len()];
    for round in 0..=ROUNDS {
        // Each link first takes its own best way: only then can it be worth sharing.
        let shared = if round == 0 { 1.0 } else { SHARED };
        for &link in &order {
            let others = Others::of(links, &lines, link, shared);
            lines[link] = Search::new(shapes, links[link], others, plot).run();
        }
    }
    lines
}

/// The links that already have their way, in straight parts ordered by place.
struct Others {
    uprights: Vec<Part>,
    levels: Vec<Part>,
    /// The part of its length that a link pays where it goes with another one.
    shared: f64,
}

struct Part {
    /// Its place on the other axis.
    at: f64,
    from: f64,
    to: f64,
    /// Whether both links start or stop at the same task: they can go together.
    is_kin: bool,
    /// The end that holds its arrowhead.
    tip: Option<f64>,
}

impl Others {
    fn of(links: &[(usize, usize)], lines: &[Line], link: usize, shared: f64) -> Self {
        let mut others = Self { uprights: Vec::new(), levels: Vec::new(), shared };
        for (other, line) in lines.iter().enumerate().filter(|(other, _)| *other != link) {
            let is_kin = links[other].0 == links[link].0 || links[other].1 == links[link].1;
            for (rank, pair) in line.windows(2).enumerate() {
                let (a, b) = (pair[0], pair[1]);
                let is_last = rank + 2 == line.len();
                let part = |at: f64, from: f64, to: f64| {
                    let tip = is_last.then_some(to);
                    Part { at, from: from.min(to), to: from.max(to), is_kin, tip }
                };
                if a.x == b.x {
                    others.uprights.push(part(a.x, a.y, b.y));
                } else {
                    others.levels.push(part(a.y, a.x, b.x));
                }
            }
        }
        others.uprights.sort_by(|a, b| a.at.total_cmp(&b.at));
        others.levels.sort_by(|a, b| a.at.total_cmp(&b.at));
        others
    }

    /// The cost of a step: its length, what it goes along and what it crosses.
    fn cost(&self, is_upright: bool, at: f64, from: f64, to: f64) -> f64 {
        let (beside, crossed) =
            if is_upright { (&self.uprights, &self.levels) } else { (&self.levels, &self.uprights) };
        let beside = between(beside, at - LANDING, at + LANDING);
        let is_with = |other: &Part| other.is_kin && other.at == at && other.from <= from && to <= other.to;
        let length = if beside.iter().any(is_with) { self.shared * (to - from) } else { to - from };
        let company: f64 = beside.iter().map(|other| other.cost_beside((other.at - at).abs(), from, to)).sum();
        // A crossing on a point of the lattice belongs to the step that ends there. Kin join on such a point.
        let is_crossed =
            |other: &&Part| other.at > from && !(other.is_kin && other.at == to) && other.from < at && at < other.to;
        let crossings = between(crossed, from, to).iter().filter(is_crossed);
        length + company + crossings.map(|other| other.cost_across(at)).sum::<f64>()
    }
}

impl Part {
    /// What it adds to a step that goes along it, at some distance.
    fn cost_beside(&self, away: f64, from: f64, to: f64) -> f64 {
        if from >= self.to + CLOSEST || self.from >= to + CLOSEST || self.is_kin && away == 0.0 {
            return 0.0;
        }
        let is_landing = self.tip.is_some_and(|tip| from <= tip && tip <= to);
        // Two links that reach the same task share an arrowhead, or are far enough for two.
        if self.is_kin && is_landing && away < LANDING {
            2.0 * CROSSING
        } else if away > APART - 0.1 {
            0.0
        } else if self.is_kin {
            UNSHARED * (to.min(self.to) - from.max(self.from)).max(0.0)
        } else if away < CLOSEST - 0.1 {
            OVERLAP
        } else {
            CROSSING
        }
    }

    fn cost_across(&self, at: f64) -> f64 {
        let to_the_head = self.tip.map_or(HEAD, |tip| (tip - at).abs().min(HEAD));
        CROSSING * (4.0 - 3.0 * to_the_head / HEAD)
    }
}

/// A point of the lattice, and whether the line comes there along a row.
type State = (usize, usize, bool);

/// The search for the way of one link.
struct Search<'a> {
    /// The rows from one end of the link to the other.
    shapes: &'a [Shape],
    from: Shape,
    to: Shape,
    exits: Ports,
    others: Others,
    graduations: &'a [f64],
    /// The lattice: the places where the link can go, on both axes.
    xs: Vec<f64>,
    ys: Vec<f64>,
}

impl<'a> Search<'a> {
    fn new(shapes: &'a [Shape], (from, to): (usize, usize), others: Others, plot: &'a Plot) -> Self {
        let shapes = &shapes[from.min(to)..=from.max(to)];
        let (from, to) =
            if from < to { (shapes[0], shapes[shapes.len() - 1]) } else { (shapes[shapes.len() - 1], shapes[0]) };

        // The places that the ends need, and those of the links that can be shared, come before the lanes.
        let (exits, entries, beside) = (from.exits_to(to), to.entries(), from.right + INSET);
        let mut xs = vec![from.right, beside, to.left, to.left - LANDING, exits.usual, entries.usual];
        xs.push(exits.nearest(entries.usual));
        let kin = |parts: &[Part]| parts.iter().filter(|part| part.is_kin).map(|part| part.at).collect::<Vec<_>>();
        let away = |lane: usize| CLEARANCE + LANE * lane as f64;
        let lanes_beside = |shape: &Shape| {
            let Shape { left, right, .. } = *shape;
            (0..LANES).flat_map(move |lane| [left - away(lane), right + away(lane)])
        };
        xs.extend(kin(&others.uprights));
        keep_apart(&mut xs, shapes.iter().flat_map(lanes_beside).filter(|x| (plot.left..=plot.right).contains(x)));

        let mut ys = vec![from.middle, to.middle];
        let between = shapes.windows(2).flat_map(|pair| lanes_between(pair[0].bottom(), pair[1].top()));
        let landings = [to.top() - LANDING, to.bottom() + LANDING];
        let is_free =
            |y: &f64| shapes.iter().all(|shape| *y <= shape.top() - CLEARANCE || *y >= shape.bottom() + CLEARANCE);
        let is_between = |y: &f64| shapes[0].middle < *y && *y < shapes[shapes.len() - 1].middle;
        ys.extend(landings.into_iter().filter(|y| is_free(y) && is_between(y)));
        let shared = kin(&others.levels).into_iter().filter(|y| is_free(y) && is_between(y));
        keep_apart(&mut ys, shared.chain(between));
        Self { shapes, from, to, exits, others, graduations: &plot.graduations, xs, ys }
    }

    /// The cheapest way, by Dijkstra's algorithm.
    fn run(&self) -> Line {
        let slot = |(x, y, is_level): State| 2 * (y * self.xs.len() + x) + usize::from(is_level);
        let mut best: Vec<Option<(u64, State)>> = vec![None; 2 * self.xs.len() * self.ys.len()];
        let mut queue = BinaryHeap::new();
        for (state, cost) in self.starts() {
            best[slot(state)] = Some((cost, state));
            queue.push(Reverse((cost, state)));
        }
        while let Some(Reverse((cost, state))) = queue.pop() {
            if self.is_arrived(state) {
                return self.line(state, |state| best[slot(state)].map_or(state, |(_, before)| before));
            }
            if best[slot(state)].is_some_and(|(known, _)| known < cost) {
                continue;
            }
            for (next, step) in self.steps(state) {
                let cost = cost + hundredths(step);
                if best[slot(next)].is_none_or(|(known, _)| cost < known) {
                    best[slot(next)] = Some((cost, state));
                    queue.push(Reverse((cost, next)));
                }
            }
        }
        unreachable!("the lanes between the rows go around every shape")
    }

    /// Under or above the end of the first task, or beside it when no slack follows it.
    fn starts(&self) -> Vec<(State, u64)> {
        let row = index(&self.ys, self.from.middle);
        let is_port = |(_, x): &(usize, &f64)| self.exits.contains(**x);
        let upright = self.xs.iter().enumerate().filter(is_port);
        let mut starts: Vec<(State, u64)> =
            upright.map(|(x, at)| ((x, row, false), hundredths(self.exits.cost(*at)))).collect();
        if self.from.slack.is_none() {
            starts.push(((index(&self.xs, self.from.right), row, true), 0));
        }
        starts
    }

    fn is_arrived(&self, (x, y, is_level): State) -> bool {
        let x = self.xs[x];
        self.ys[y] == self.to.middle && if is_level { x == self.to.left } else { self.to.entries().contains(x) }
    }

    /// Where a line can go from a point, with the cost.
    fn steps(&self, (x, y, is_level): State) -> Vec<(State, f64)> {
        let mut steps = Vec::with_capacity(3);
        if self.can_turn(x, y) {
            steps.push(((x, y, !is_level), BEND + OFF_CENTER * self.off_center(self.ys[y])));
        }
        let (at, count) = if is_level { (x, self.xs.len()) } else { (y, self.ys.len()) };
        for next in [at.checked_sub(1), Some(at + 1).filter(|next| *next < count)].into_iter().flatten() {
            let low = at.min(next);
            let (state, cost) = if is_level {
                ((next, y, true), self.along(self.ys[y], self.xs[low], self.xs[low + 1]))
            } else {
                ((x, next, false), self.across(self.xs[x], self.ys[low], self.ys[low + 1]))
            };
            steps.extend(cost.map(|cost| (state, cost)));
        }
        steps
    }

    /// Whether a bend leaves enough room for what comes before and after it.
    fn can_turn(&self, x: usize, y: usize) -> bool {
        let (x, y) = (self.xs[x], self.ys[y]);
        if y == self.from.middle {
            return x >= self.from.right + INSET - ROUNDING;
        }
        if y == self.to.middle {
            return x <= self.to.left - LANDING + ROUNDING;
        }
        let is_landing = self.to.entries().contains(x) && self.lands_from(y);
        !is_landing || (y - self.to.middle).abs() >= self.to.half_height + LANDING - ROUNDING
    }

    /// Whether nothing but the space beside its row separates a lane from the second task.
    fn lands_from(&self, y: f64) -> bool {
        let is_between = |shape: &Shape| {
            shape.middle != self.to.middle && (shape.middle - y).signum() == (self.to.middle - shape.middle).signum()
        };
        !self.shapes.iter().any(is_between)
    }

    /// The distance of a lane to the middle of the space between two rows.
    fn off_center(&self, y: f64) -> f64 {
        let is_around = |pair: &&[Shape]| pair[0].middle < y && y < pair[1].middle;
        let around = self.shapes.windows(2).find(is_around);
        around.map_or(0.0, |pair| (y - f64::midpoint(pair[0].bottom(), pair[1].top())).abs())
    }

    /// The cost of a level step, if it is possible: only a lane goes on both sides of a shape.
    fn along(&self, y: f64, from: f64, to: f64) -> Option<f64> {
        let leaves = y == self.from.middle;
        if leaves && (from < self.from.right || self.from.slack.is_some()) || y == self.to.middle && to > self.to.left {
            return None;
        }
        Some(self.others.cost(false, y, from, to))
    }

    /// The cost of an upright step, if no shape is in the way.
    fn across(&self, x: f64, from: f64, to: f64) -> Option<f64> {
        let is_on_graduation = self.graduations.iter().any(|at| (at - x).abs() < APART - 0.1);
        let mut extra = if is_on_graduation { ON_GRADUATION * (to - from) } else { 0.0 };
        let is_met = |shape: &&Shape| shape.bottom() + CLEARANCE > from && shape.top() - CLEARANCE < to;
        for shape in self.shapes.iter().filter(is_met) {
            let is_first = shape.middle == self.from.middle && self.exits.contains(x);
            let is_last = shape.middle == self.to.middle && self.to.entries().contains(x);
            if is_last {
                extra += self.to.entries().cost(x);
            } else if !is_first && x > shape.left - CLEARANCE + ROUNDING && x < shape.right + CLEARANCE - ROUNDING {
                return None;
            }
            // Once for the two steps that share a middle.
            if let Some(end) = shape.slack.filter(|_| to > shape.middle && x > shape.right) {
                extra += cost_of_slack(x, end);
            }
        }
        Some(extra + self.others.cost(true, x, from, to))
    }

    /// The corners of the way that ends in this state, from edge to edge.
    fn line(&self, last: State, before: impl Fn(State) -> State) -> Line {
        let mut states = vec![last];
        while let Some(&state) = states.last()
            && before(state) != state
        {
            states.push(before(state));
        }
        states.reverse();
        let point = |state: &State| Point::new(self.xs[state.0], self.ys[state.1]);
        let mut line = vec![point(&states[0])];
        // A bend is the same point twice, along each of its two directions.
        line.extend(states.windows(2).filter(|pair| pair[0].2 != pair[1].2).map(|pair| point(&pair[0])));
        line.push(point(&last));
        let edge = |at: Point, toward: Point, shape: Shape| {
            Point::new(at.x, shape.middle + shape.half_height_at(at.x) * (toward.y - shape.middle).signum())
        };
        let end = line.len() - 1;
        if !states[0].2 {
            line[0] = edge(line[0], line[1], self.from);
            // Along the edge of a bar, it starts beside the round corner, which would leave a gap above it.
            if line[0].x > self.from.right - ROUNDING && !self.from.is_diamond {
                line[0].y -= CORNER * (line[1].y - self.from.middle).signum();
            }
        }
        if !last.2 {
            line[end] = edge(line[end], line[end - 1], self.to);
        }
        line
    }
}

/// The cost of a link that goes through a slack, or next to the mark that ends it.
fn cost_of_slack(x: f64, end: f64) -> f64 {
    match (x - end).abs() {
        away if away < CROWDED / 2.0 => 2.0 * CROSSING,
        away if away < CROWDED => CROSSING,
        _ if x < end => SLACK,
        _ => 0.0,
    }
}

fn index(places: &[f64], at: f64) -> usize {
    places.iter().position(|&place| place == snap(at)).expect("the ends are on the lattice")
}

/// Costs are whole, so that two ways can be compared exactly.
fn hundredths(cost: f64) -> u64 {
    (cost * 100.0).round() as u64
}

/// Adds the places that are not too close to a known one, then puts them in order.
fn keep_apart(places: &mut Vec<f64>, others: impl Iterator<Item = f64>) {
    places.iter_mut().for_each(|place| *place = snap(*place));
    for other in others.map(snap) {
        if places.iter().all(|place| (place - other).abs() >= STEP) {
            places.push(other);
        }
    }
    places.sort_by(f64::total_cmp);
    places.dedup();
}

/// The lanes between two shapes, from the middle of the space.
fn lanes_between(top: f64, bottom: f64) -> Vec<f64> {
    let (middle, room) = (f64::midpoint(top, bottom), (bottom - top) / 2.0 - CLEARANCE);
    let away = (0..LANES).map(|lane| LANE * lane as f64).filter(|&away| away == 0.0 || away <= room);
    away.flat_map(|away| [middle - away, middle + away]).collect()
}
