//! Composition of a swimlane: the step of the process each element stands at, and its row in its lane.
//!
//! The lanes and their order come from the source, so little is left to choose. A small annealing explores it,
//! once for lanes that lie across the page and once for lanes that stand side by side, and the real drawings
//! decide, as for any other graph.

use std::cmp::Ordering;
use std::collections::{BTreeSet, HashSet};

use super::Layout;
use super::families::node_links;
use super::place::{Candidate, Random, backward_links, layers, parallels, returning};
use super::profile::Flow;
use crate::geometry::{Point, Rect, length};
use crate::model::{Cells, Change, Diagram, GroupId, NodeId, Phase};
use crate::svg::MARGIN;

const RESTARTS: usize = 16;
const STEPS: usize = 20_000;
/// As high as the usual cost of a mistake: rows and steps can only be rearranged through worse compositions.
const HOTTEST: f64 = 60.0;
const KEPT_PER_RESTART: usize = 5;
/// Cost of each row past the number that a restart is held to.
const THICK: f64 = 40.0;
/// How much worse than its origin the estimate of a neighbour can be: a real drawing may prove it wrong.
const NEARBY: f64 = 45.0;
/// On a page of 1200 pixels, the labels of a wider drawing fall under 11 pixels.
const READABLE: f64 = 1200.0 * 18.0 / 11.0 - 2.0 * MARGIN;
const UNREADABLE: f64 = 400.0;
/// What a crossing costs on top of its usual price: a handover has to be followed at a glance.
pub const CROSSING: f64 = 60.0;
/// A process reads from left to right: lanes that stand side by side are only for the ones that do not fit.
const DOWNWARD: f64 = 150.0;
/// Cost of each step that two phases share.
const MIXED: f64 = 200.0;
/// Cost of a link that goes back a step, on the way that a change removes.
const ASIDE: f64 = 8.0;
/// Cost of a step that a link goes around: it seems to belong to what the link joins.
const ENCLOSED: f64 = 60.0;
/// Usual extent of a step along the page, and of the titles of the lanes.
const COLUMN: f64 = 280.0;
const HEADER: f64 = 180.0;
/// What a lane adds around its elements, when it stands beside the others.
const BORDERS: f64 = 60.0;

/// The way the process reads: rightward when the lanes follow each other down the page, downward when they
/// follow each other across it. `None` when a lane is out of place.
pub fn flow(diagram: &Diagram, cells: &[Cells]) -> Option<Flow> {
    let in_order = |range: fn(&Cells) -> (usize, usize)| {
        let ranges = |lane: GroupId| {
            let members = cells.iter().zip(&diagram.nodes).filter(move |(_, node)| node.parent == Some(lane));
            members.map(|(cells, _)| range(cells)).reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
        };
        let lanes: Vec<_> = (0..diagram.groups.len()).filter_map(ranges).collect();
        lanes.windows(2).all(|pair| pair[0].1 < pair[1].0)
    };
    if in_order(|cells| (cells.top, cells.bottom)) {
        Some(Flow::Rightward)
    } else {
        in_order(|cells| (cells.left, cells.right)).then_some(Flow::Downward)
    }
}

/// The same, or nothing for the other kinds of diagram.
pub fn flow_of(diagram: &Diagram, cells: &[Cells]) -> Option<Flow> {
    if diagram.kind.traits.lanes { flow(diagram, cells) } else { None }
}

/// The first and the last step of each phase.
pub fn phase_steps(diagram: &Diagram, cells: &[Cells], flow: Flow) -> Vec<(usize, usize)> {
    spans(diagram, |node| steps(&cells[node], flow)).into_iter().map(|(a, b)| (a as usize, b as usize)).collect()
}

/// Whether two phases share a step or come in the wrong order, or something stands in a phase that does not hold it.
pub fn phases_are_mixed(diagram: &Diagram, cells: &[Cells], flow: Flow) -> bool {
    mixing(diagram, |node| steps(&cells[node], flow)) > 0
}

/// The steps that an element covers.
fn steps(cells: &Cells, flow: Flow) -> (i32, i32) {
    let (first, last) = if flow == Flow::Rightward { (cells.left, cells.right) } else { (cells.top, cells.bottom) };
    (first as i32, last as i32)
}

fn spans(diagram: &Diagram, steps: impl Fn(NodeId) -> (i32, i32)) -> Vec<(i32, i32)> {
    let span = |phase: &Phase| {
        let steps = phase.nodes.iter().map(|&node| steps(node));
        steps.reduce(|a, b| (a.0.min(b.0), a.1.max(b.1))).expect("the parser refuses empty phases")
    };
    diagram.phases.iter().map(span).collect()
}

/// How far the phases are from following each other: 0 once each one has its steps for itself, in order.
fn mixing(diagram: &Diagram, steps: impl Fn(NodeId) -> (i32, i32)) -> i32 {
    if diagram.phases.is_empty() {
        return 0;
    }
    let spans = spans(diagram, &steps);
    let pairs = spans.iter().enumerate().flat_map(|(i, span)| spans[i + 1..].iter().map(move |next| (span, next)));
    let overlaps = pairs.map(|(span, next)| (span.1 + 1 - next.0).max(0)).sum::<i32>();
    let is_free = |node: &NodeId| diagram.phases.iter().all(|phase| !phase.nodes.contains(node));
    let intrudes = |node: NodeId| {
        let (first, last) = steps(node);
        spans.iter().filter(|span| first <= span.1 && span.0 <= last).count() as i32
    };
    overlaps + (0..diagram.nodes.len()).filter(is_free).map(intrudes).sum::<i32>()
}

/// What only counts between lanes: a link that wanders in a lane it has nothing to do with, and a drawing too
/// wide for its texts.
pub fn cost(diagram: &Diagram, layout: &Layout, foreign: &[Vec<GroupId>]) -> f64 {
    let Some(flow) = layout.flow else { return 0.0 };
    let along = |a: Point, b: Point| if flow == Flow::Rightward { (a.x - b.x).abs() } else { (a.y - b.y).abs() };
    let wanders = |(link, foreign): (&Vec<Point>, &Vec<GroupId>)| {
        let runs = link.windows(2).filter(|run| along(run[0], run[1]) > 1.0);
        runs.filter(|run| foreign.iter().any(|&lane| layout.groups[lane].hit_by(run[0], run[1]))).count()
    };
    let too_wide = layout.size.width - READABLE;
    CROSSING * layout.crossings as f64
        + ENCLOSED * enclosed(diagram, layout) as f64
        + 90.0 * layout.links.iter().zip(foreign).map(wanders).sum::<usize>() as f64
        + if too_wide > 0.0 { UNREADABLE + too_wide } else { 0.0 }
        + if flow == Flow::Downward { DOWNWARD } else { 0.0 }
}

/// Counts the elements that a link goes around, once for each link. The ones that come from the same element as the
/// link, or lead to the same one, are alike: their links nest in each other.
fn enclosed(diagram: &Diagram, layout: &Layout) -> usize {
    let links = node_links(diagram);
    let around = |(link, &(from, to)): (&Vec<Point>, &(NodeId, NodeId))| {
        let is_alike = |node: NodeId| links.contains(&(from, node)) || links.contains(&(node, to));
        let is_inside = |&(node, rect): &(NodeId, &Rect)| is_within_loop(rect.center(), link) && !is_alike(node);
        layout.nodes.iter().enumerate().filter(is_inside).count()
    };
    layout.links.iter().zip(&links).filter(|(link, _)| is_loop(link)).map(around).sum()
}

/// Whether a link turns back on its way: any other one is as long as its two ends are far.
fn is_loop(link: &[Point]) -> bool {
    let (first, last) = (link[0], link[link.len() - 1]);
    length(link) > (first.x - last.x).abs() + (first.y - last.y).abs() + 1.0
}

/// Whether a point is between a link and the straight line that joins its ends.
fn is_within_loop(at: Point, link: &[Point]) -> bool {
    let sides = link.windows(2).map(|run| (run[0], run[1])).chain([(link[link.len() - 1], link[0])]);
    let is_past = |&(a, b): &(Point, Point)| {
        (a.y > at.y) != (b.y > at.y) && at.x < a.x + (at.y - a.y) / (b.y - a.y) * (b.x - a.x)
    };
    sides.filter(is_past).count() % 2 == 1
}

/// Where an element stands: its step in the process, and its row in its lane.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
struct Place {
    step: i32,
    row: i32,
}

pub struct Problem<'a> {
    diagram: &'a Diagram,
    flow: Flow,
    links: Vec<(NodeId, NodeId)>,
    /// Links that close a cycle, expected to run against the process.
    backward: Vec<bool>,
    /// Links to an element that only leads back: the way back starts there.
    returning: Vec<bool>,
    /// Elements that a change removes, and the links that go with them: the process that is read does without them.
    removed: Vec<bool>,
    removed_links: Vec<bool>,
    /// The step each element comes at when none is skipped.
    earliest: Vec<i32>,
    lanes: Vec<GroupId>,
    /// Elements of a lane that come after the same ones and lead to the same ones.
    parallels: Vec<(NodeId, NodeId)>,
    /// Two links from an element inside its lane: the first one ends there, the process goes on with the second one.
    endings: Vec<(usize, usize)>,
    /// For each element where a way back starts, the links of the process to it and from it.
    crossroads: Vec<(Vec<usize>, Vec<usize>)>,
    /// For each element, itself and everything that the process reaches from it.
    after: Vec<BTreeSet<NodeId>>,
}

impl<'a> Problem<'a> {
    /// The search of the best composition that reads in one direction.
    pub fn new(diagram: &'a Diagram, flow: Flow) -> Self {
        let links = node_links(diagram);
        let backward = backward_links(diagram.nodes.len(), &links);
        let lanes: Vec<GroupId> =
            diagram.nodes.iter().map(|node| node.parent.expect("an element is always in a lane")).collect();
        let returning = returning(&links, &backward);
        let is_removed = |change: Option<Change>| change == Some(Change::Removed);
        let removed: Vec<bool> = diagram.nodes.iter().map(|node| is_removed(node.change)).collect();
        let removed_links = diagram.edges().zip(&links);
        let removed_links =
            removed_links.map(|(edge, &(from, to))| is_removed(edge.change) || removed[from] || removed[to]).collect();
        Self {
            diagram,
            flow,
            removed,
            removed_links,
            earliest: layers(diagram.nodes.len(), &links, &backward),
            endings: endings(&links, &lanes, &returning),
            crossroads: crossroads(&links, &backward, &returning),
            returning,
            lanes,
            parallels: parallels(diagram, &links),
            after: (0..diagram.nodes.len()).map(|node| reached(node, &links, &backward)).collect(),
            links,
            backward,
        }
    }

    pub fn compose(&self) -> Vec<Candidate> {
        let run = |restart: usize| {
            // Some restarts are held to thin lanes: left alone, they would all settle on the same shape.
            let spare = (restart % 4) as i32;
            let held = (spare < 3).then_some(self.diagram.groups.len() as i32 + spare);
            self.anneal(held, &mut Random(0x6C61_6E65_0000 + restart as u64))
        };
        let pools = super::in_parallel((0..RESTARTS).collect(), run);
        let mut seen = HashSet::new();
        let mut candidates = Vec::new();
        for (lineage, pool) in pools.into_iter().enumerate() {
            let fresh = pool.into_iter().filter(|(_, places)| seen.insert(places.clone())).take(KEPT_PER_RESTART);
            let candidate =
                |(_, places): (f64, Vec<Place>)| self.candidate(&places, self.estimate(&places, None), lineage);
            candidates.extend(fresh.map(candidate).filter(|candidate| self.reads_as_meant(candidate)));
        }
        if candidates.is_empty() && !self.diagram.phases.is_empty() {
            // The start keeps the phases apart, whatever it is worth.
            let places = self.normalized(&self.start());
            candidates.push(self.candidate(&places, self.estimate(&places, None), 0));
            candidates.retain(|candidate| self.reads_as_meant(candidate));
        }
        candidates
    }

    /// Compositions one or two moves away from `origin`, the most promising ones first.
    pub fn neighbours(&self, origin: &Candidate, count: usize, seed: u64) -> Vec<Candidate> {
        let mut random = Random(0x6E65_6172_0000 + seed);
        let places = self.places(origin);
        let mut seen = HashSet::from([places.clone()]);
        let mut found = Vec::new();
        for attempt in 0..count * 12 {
            let mut next = places.clone();
            for _ in 0..=attempt % 3 {
                self.mutate(&mut next, &mut random);
            }
            let next = self.normalized(&next);
            let estimate = self.estimate(&next, None);
            if estimate < origin.estimate + NEARBY && seen.insert(next.clone()) {
                found.push(self.candidate(&next, estimate, origin.lineage));
            }
        }
        found.retain(|candidate| self.reads_as_meant(candidate));
        // Half of them for their estimate, half from the others, that only a real drawing can tell apart.
        found.sort_by(|a, b| a.estimate.total_cmp(&b.estimate));
        let others = found.split_off(found.len().min(count / 2));
        let stride = (others.len() / (count / 2)).max(1);
        found.extend(others.into_iter().step_by(stride).take(count / 2));
        found
    }

    /// Lanes that stand side by side can also happen to follow each other down the page, starting with a single lane:
    /// they would be drawn that way, and read across the process. The phases stay apart too.
    fn reads_as_meant(&self, candidate: &Candidate) -> bool {
        flow(self.diagram, &candidate.cells) == Some(self.flow)
            && !phases_are_mixed(self.diagram, &candidate.cells, self.flow)
    }

    fn candidate(&self, places: &[Place], estimate: f64, lineage: usize) -> Candidate {
        let rows = self.rows(places);
        let cell = |(place, row): (&Place, i32)| match self.flow {
            Flow::Rightward => Cells::single(place.step as usize, row as usize),
            Flow::Downward => Cells::single(row as usize, place.step as usize),
        };
        let cells = places.iter().zip(rows).map(cell).collect();
        Candidate { cells, estimate, structure: 2.0 * self.disorder(places), lineage, flow: self.flow }
    }

    fn places(&self, candidate: &Candidate) -> Vec<Place> {
        let place = |cells: &Cells| match candidate.flow {
            Flow::Rightward => Place { step: cells.left as i32, row: cells.top as i32 },
            Flow::Downward => Place { step: cells.top as i32, row: cells.left as i32 },
        };
        self.normalized(&candidate.cells.iter().map(place).collect::<Vec<_>>())
    }

    /// One element per step, each one on the first free row of its lane.
    fn start(&self) -> Vec<Place> {
        let mut taken = HashSet::new();
        let place = |(node, &step): (NodeId, &i32)| {
            let row = (0..).find(|&row| taken.insert((self.lanes[node], step, row))).expect("a lane has no end");
            Place { step, row }
        };
        self.apart().iter().enumerate().map(place).collect()
    }

    /// The earliest step of each element once the phases follow each other. Whatever belongs to none waits for the last
    /// phase that leads to it.
    fn apart(&self) -> Vec<i32> {
        let phases = &self.diagram.phases;
        if phases.is_empty() {
            return self.earliest.clone();
        }
        let leads_to = |phase: &Phase, node: NodeId| phase.nodes.iter().any(|&from| self.after[from].contains(&node));
        let part = |node: NodeId| match phases.iter().position(|phase| phase.nodes.contains(&node)) {
            Some(phase) => 2 * phase + 1,
            None => phases.iter().rposition(|phase| leads_to(phase, node)).map_or(0, |phase| 2 * phase + 2),
        };
        let keys: Vec<(usize, i32)> =
            self.earliest.iter().enumerate().map(|(node, &step)| (part(node), step)).collect();
        let steps: BTreeSet<_> = keys.iter().copied().collect();
        keys.iter().map(|key| steps.range(..key).count() as i32).collect()
    }

    fn anneal(&self, held: Option<i32>, random: &mut Random) -> Vec<(f64, Vec<Place>)> {
        let mut current = self.start();
        let mut cost = self.estimate(&current, held);
        let mut best = cost;
        let mut pool = vec![(cost, self.normalized(&current))];
        let size = (self.lanes.len() as f64 / 10.0).max(1.0);
        let steps = (STEPS as f64 * size.powi(2)) as usize;
        for step in 0..steps {
            let progress = step as f64 / steps as f64;
            let temperature = HOTTEST * (1.0 - progress).powi(3) + 0.05;
            let mut next = current.clone();
            self.mutate(&mut next, random);
            if next == current {
                continue;
            }
            let next_cost = self.estimate(&next, held);
            if next_cost < cost - temperature * random.unit().max(f64::MIN_POSITIVE).ln() {
                (current, cost) = (next, next_cost);
                if cost < best + 8.0 {
                    pool.push((cost, self.normalized(&current)));
                }
                best = best.min(cost);
            }
        }
        pool.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        pool.dedup();
        pool.truncate(4 * KEPT_PER_RESTART);
        pool
    }

    /// Tries one random change. A change that does not fit leaves the composition as it was.
    fn mutate(&self, places: &mut Vec<Place>, random: &mut Random) {
        let node = random.below(places.len());
        let aside = if random.below(2) == 0 { 1 } else { -1 };
        let from = places[node];
        match random.below(9) {
            0..=2 => self.settle(places, node, Place { step: from.step + aside, ..from }),
            3 | 4 => self.settle(places, node, Place { row: from.row + aside, ..from }),
            // Right beside an element it is linked to, or level with it.
            5 => {
                let (a, b) = self.links.get(random.below(self.links.len().max(1))).copied().unwrap_or((node, node));
                let step = places[a].step + random.below(2) as i32;
                let to = Place { step, ..places[b] };
                self.settle(places, b, to);
            }
            // Open a step before this one, or close it.
            6 => {
                let moved = |place: &Place| if place.step >= from.step { place.step + aside } else { place.step };
                let next: Vec<Place> = places.iter().map(|place| Place { step: moved(place), ..*place }).collect();
                if self.is_sound(&next) {
                    *places = next;
                }
            }
            // Hold back everything that follows this one, or bring it forward.
            7 => {
                let mut next = places.clone();
                self.after[node].iter().for_each(|&later| next[later].step += aside);
                if self.is_sound(&next) {
                    *places = next;
                }
            }
            // Exchange two rows of a lane.
            _ => {
                for (place, _) in places.iter_mut().zip(&self.lanes).filter(|(_, lane)| **lane == self.lanes[node]) {
                    if place.row == from.row {
                        place.row += aside;
                    } else if place.row == from.row + aside {
                        place.row = from.row;
                    }
                }
            }
        }
    }

    /// Moves an element, which trades places with the one already there.
    fn settle(&self, places: &mut [Place], node: NodeId, to: Place) {
        if let Some(other) = (0..places.len()).find(|&n| self.lanes[n] == self.lanes[node] && places[n] == to) {
            places[other] = places[node];
        }
        places[node] = to;
    }

    fn is_sound(&self, places: &[Place]) -> bool {
        let mut taken = HashSet::new();
        places.iter().zip(&self.lanes).all(|(place, lane)| taken.insert((lane, place)))
    }

    /// Drops the empty steps, and the empty rows of each lane.
    fn normalized(&self, places: &[Place]) -> Vec<Place> {
        let steps: BTreeSet<i32> = places.iter().map(|place| place.step).collect();
        let used = |lane: GroupId| -> BTreeSet<i32> {
            places.iter().zip(&self.lanes).filter(|(_, own)| **own == lane).map(|(place, _)| place.row).collect()
        };
        let rows: Vec<BTreeSet<i32>> = (0..self.diagram.groups.len()).map(used).collect();
        let index = |used: &BTreeSet<i32>, value: i32| used.range(..value).count() as i32;
        let place = |(place, &lane): (&Place, &GroupId)| Place {
            step: index(&steps, place.step),
            row: index(&rows[lane], place.row),
        };
        places.iter().zip(&self.lanes).map(place).collect()
    }

    /// The row of each element on the page, one lane after the other.
    fn rows(&self, places: &[Place]) -> Vec<i32> {
        let mut bounds = vec![(i32::MAX, i32::MIN); self.diagram.groups.len()];
        for (place, &lane) in places.iter().zip(&self.lanes) {
            bounds[lane] = (bounds[lane].0.min(place.row), bounds[lane].1.max(place.row));
        }
        let mut next = 0;
        let starts: Vec<i32> = bounds
            .iter()
            .map(|(low, high)| {
                let start = next - low;
                next += high - low + 1;
                start
            })
            .collect();
        places.iter().zip(&self.lanes).map(|(place, &lane)| starts[lane] + place.row).collect()
    }

    /// The share of the cost that a finished drawing cannot measure: whether the process reads in order.
    fn disorder(&self, places: &[Place]) -> f64 {
        let steps = |link: usize| places[self.links[link].1].step - places[self.links[link].0].step;
        let order = |link: usize| {
            let (from, to) = self.links[link];
            let (steps, together) = (steps(link), self.lanes[from] == self.lanes[to]);
            match (self.backward[link], steps) {
                (true, steps) => 8.0 * f64::from(steps.max(0)),
                (false, ..0) if self.returning[link] => 2.0,
                (false, ..0) if self.removed_links[link] => 4.0 - ASIDE * f64::from(steps),
                (false, ..0) => 160.0 - 20.0 * f64::from(steps),
                (false, 0) if self.endings.iter().any(|&(ending, _)| ending == link) => 4.0,
                // A lane reads along the process, so two of its steps never follow each other across it.
                (false, 0) if together => 90.0,
                (false, 0) => 4.0,
                (false, _) => 0.0,
            }
        };
        // Where a way back starts, the process goes straight through, so that the way back is the one that turns.
        let is_through = |link: usize, next: usize| {
            let ((from, to), (_, after)) = (self.links[link], self.links[next]);
            let line = |node: NodeId| (self.lanes[node], places[node].row);
            let turns = (line(from).cmp(&line(to)), line(to).cmp(&line(after)));
            match (steps(link), steps(next)) {
                (0, 0) => turns.0 == turns.1,
                (first, second) => first > 0 && second > 0 && turns == (Ordering::Equal, Ordering::Equal),
            }
        };
        let is_blocked = |(into, out): &&(Vec<usize>, Vec<usize>)| {
            !into.iter().any(|&link| out.iter().any(|&next| is_through(link, next)))
        };
        // Two other handovers in a row at the same step: the process would read across the lanes.
        let level = |link: usize| !self.backward[link] && steps(link) == 0;
        let is_held = |link: usize, next: usize| {
            let holds = |(into, out): &(Vec<usize>, Vec<usize>)| into.contains(&link) && out.contains(&next);
            self.crossroads.iter().any(holds) && is_through(link, next)
        };
        let falls = (0..self.links.len()).filter(|&link| level(link)).flat_map(|link| {
            (0..self.links.len())
                .filter(move |&next| self.links[next].0 == self.links[link].1 && level(next) && !is_held(link, next))
        });
        // Parallel elements stand on one line, along the process or across it.
        let scattered =
            |&&(a, b): &&(NodeId, NodeId)| places[a].step != places[b].step && places[a].row != places[b].row;
        // The process goes straight on, and what ends there steps aside.
        let ahead = |link: usize| steps(link) > 0 && places[self.links[link].0].row == places[self.links[link].1].row;
        let sidelined = |&&(ending, onward): &&(usize, usize)| ahead(ending) && !ahead(onward);
        // Read first, the start of a way back would pass for a step of the process.
        let hasty = |link: usize| {
            let (own, (_, node)) = (|other: NodeId| places[other], self.links[link]);
            let comes_later =
                |&other: &NodeId| self.lanes[other] == self.lanes[node] && self.earliest[other] < self.earliest[node];
            let is_first = |other: &NodeId| own(node).step < own(*other).step || own(node).row < own(*other).row;
            (0..places.len()).filter(comes_later).filter(is_first).count()
        };
        let hasty = (0..self.links.len()).filter(|&link| self.returning[link]).map(hasty).sum::<usize>();
        // Whatever nothing leads to belongs to the first step.
        let kept = places.iter().zip(&self.removed).filter(|(_, is_removed)| !**is_removed);
        let first = kept.map(|(place, _)| place.step).min().unwrap_or(0);
        let waits = places.iter().zip(&self.earliest).filter(|(_, earliest)| **earliest == 0);
        let mixed = mixing(self.diagram, |node| (places[node].step, places[node].step));
        (0..self.links.len()).map(order).sum::<f64>()
            + MIXED * f64::from(mixed)
            + 50.0 * falls.count() as f64
            + 60.0 * self.parallels.iter().filter(scattered).count() as f64
            + 40.0 * self.endings.iter().filter(sidelined).count() as f64
            + 60.0 * self.crossroads.iter().filter(is_blocked).count() as f64
            + 60.0 * hasty as f64
            + 20.0 * f64::from(self.spare_rows(places))
            + 6.0 * waits.map(|(place, _)| f64::from((place.step - first).max(0))).sum::<f64>()
    }

    /// Rows that the lanes have on top of their highest stack: a lane is as high as it needs.
    fn spare_rows(&self, places: &[Place]) -> i32 {
        // The height of each lane, and its highest stack.
        let mut lanes = vec![(i32::MAX, i32::MIN, 0); self.diagram.groups.len()];
        for (place, &lane) in places.iter().zip(&self.lanes) {
            let same = |(other, own): &(&Place, &GroupId)| **own == lane && other.step == place.step;
            let stack = places.iter().zip(&self.lanes).filter(same).count() as i32;
            let (low, high, highest) = lanes[lane];
            lanes[lane] = (low.min(place.row), high.max(place.row), highest.max(stack));
        }
        lanes.into_iter().map(|(low, high, stack)| high - low + 1 - stack).sum()
    }

    /// Estimated cost of a composition, held or not to a number of rows.
    fn estimate(&self, places: &[Place], held: Option<i32>) -> f64 {
        let rows = self.rows(places);
        let at = |node: NodeId| (places[node].step, rows[node]);
        let length = |(link, &(from, to)): (usize, &(NodeId, NodeId))| {
            let ((ax, ay), (bx, by)) = (at(from), at(to));
            let (dx, dy) = ((bx - ax).abs(), (by - ay).abs());
            let bend = if dx > 0 && dy > 0 { 10.0 } else { 0.0 };
            // The way back goes around the steps.
            let around = if self.backward[link] && dy == 0 { 12.0 } else { 0.0 };
            bend + around + 6.0 * f64::from((dx - 1).max(0)) + 3.0 * f64::from((dy - 1).max(0))
        };
        let crossed = |&(from, to): &(NodeId, NodeId)| {
            let ((ax, ay), (bx, by)) = (at(from), at(to));
            let is_between = |a: i32, b: i32, x: i32| a.min(b) < x && x < a.max(b);
            let is_on_the_way = |node: NodeId| {
                let (x, y) = at(node);
                (ax == bx && x == ax && is_between(ay, by, y)) || (ay == by && y == ay && is_between(ax, bx, x))
            };
            (0..places.len()).filter(|&node| is_on_the_way(node)).count()
        };
        let first =
            |values: &mut dyn Iterator<Item = i32>| values.fold((i32::MAX, i32::MIN), |b, v| (b.0.min(v), b.1.max(v)));
        let (low, high) = first(&mut places.iter().map(|place| place.step));
        let steps = f64::from(high - low + 1);
        let lines = rows.iter().max().map_or(0, |last| last + 1);
        let thick = held.map_or(0, |held| (lines - held).max(0));
        let lines = f64::from(lines);
        let width = match self.flow {
            Flow::Rightward => HEADER + COLUMN * steps,
            Flow::Downward => BORDERS * self.diagram.groups.len() as f64 + COLUMN * lines,
        };
        let too_wide = (width - READABLE).max(0.0);
        self.disorder(places)
            + self.links.iter().enumerate().map(length).sum::<f64>()
            + 35.0 * self.links.iter().map(crossed).sum::<usize>() as f64
            + 45.0 * self.crossings(&at) as f64
            + 10.0 * steps
            + 16.0 * lines
            + THICK * f64::from(thick)
            + too_wide.min(150.0)
            + too_wide / 2.0
    }

    /// Links that cut each other when they are drawn straight.
    fn crossings(&self, at: &impl Fn(NodeId) -> (i32, i32)) -> usize {
        let side = |p: (i32, i32), q: (i32, i32), r: (i32, i32)| {
            ((q.0 - p.0) * (r.1 - p.1) - (q.1 - p.1) * (r.0 - p.0)).signum()
        };
        let cross = |&(a, b): &(NodeId, NodeId), &(c, d): &(NodeId, NodeId)| {
            let [p, q, r, s] = [at(a), at(b), at(c), at(d)];
            ![c, d].contains(&a)
                && ![c, d].contains(&b)
                && side(p, q, r) * side(p, q, s) < 0
                && side(r, s, p) * side(r, s, q) < 0
        };
        let pairs = self.links.iter().enumerate().flat_map(|(i, a)| self.links[i + 1..].iter().map(move |b| (a, b)));
        pairs.filter(|(a, b)| cross(a, b)).count()
    }
}

/// Pairs of links from the same element to others of its lane, one that leads nowhere else and one that goes on.
/// A way back does not go on.
fn endings(links: &[(NodeId, NodeId)], lanes: &[GroupId], returning: &[bool]) -> Vec<(usize, usize)> {
    let inside = |&link: &usize| lanes[links[link].0] == lanes[links[link].1];
    let goes_on = |link: usize| links.iter().any(|next| next.0 == links[link].1);
    let (onward, ending): (Vec<usize>, Vec<usize>) =
        (0..links.len()).filter(inside).filter(|&link| !returning[link]).partition(|&link| goes_on(link));
    let siblings = |&ending: &usize| {
        let same = move |&onward: &usize| links[onward].0 == links[ending].0;
        onward.iter().copied().filter(same).map(move |onward| (ending, onward)).collect::<Vec<_>>()
    };
    ending.iter().flat_map(siblings).collect()
}

/// The links of the process to each element that also leads to a step that only goes back, and the ones from it.
fn crossroads(links: &[(NodeId, NodeId)], backward: &[bool], returning: &[bool]) -> Vec<(Vec<usize>, Vec<usize>)> {
    let onward = |link: &usize| !backward[*link] && !returning[*link];
    let around = |node: NodeId| {
        let of = |end: fn(&(NodeId, NodeId)) -> NodeId| {
            (0..links.len()).filter(onward).filter(|&link| end(&links[link]) == node).collect::<Vec<_>>()
        };
        (of(|link| link.1), of(|link| link.0))
    };
    let starts: BTreeSet<NodeId> = (0..links.len()).filter(|&link| returning[link]).map(|link| links[link].0).collect();
    starts.into_iter().map(around).filter(|(into, out)| !into.is_empty() && !out.is_empty()).collect()
}

/// An element, and all the ones that a path leads to without going back.
fn reached(from: NodeId, links: &[(NodeId, NodeId)], backward: &[bool]) -> BTreeSet<NodeId> {
    let mut found = BTreeSet::from([from]);
    let mut waiting = vec![from];
    while let Some(node) = waiting.pop() {
        let next = links.iter().zip(backward).filter(|((from, _), backward)| *from == node && !**backward);
        waiting.extend(next.map(|(link, _)| link.1).filter(|&to| found.insert(to)));
    }
    found
}
