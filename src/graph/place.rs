//! Composition: which cells each node covers.
//!
//! No single heuristic composes well for every diagram, so this stage works like a procedural
//! generator. It anneals many compositions from a fixed seed against a cheap estimate of the final
//! quality and returns the best distinct ones. The caller draws each of them for real and keeps the
//! winner. Same source, same seed, same result.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use super::families::{Families, node_links};
use super::profile::{Flow, Profile};
use super::trunks::{Hierarchy, is_branch};
use crate::geometry::{Point, Rect};
use crate::model::{Cells, Diagram, Endpoint, GroupId, Node, NodeId, Role};
use crate::shapes::keeps_own_size;

/// Half of them read rightward, the other half downward.
const RESTARTS: usize = 32;
/// Steps for a dozen elements. The space to explore grows faster than their number.
const STEPS: usize = 41_000;
const KEPT_PER_RESTART: usize = 5;
/// Numbers of columns tried on purpose, and the cost of each column more or less.
const SHAPES: i32 = 5;
const MISSHAPEN: f64 = 30.0;
/// How much worse than its origin the estimate of a neighbour can be: a real drawing may prove it wrong.
const NEARBY: f64 = 45.0;
/// Cost of a child that does not stand under its parent.
const INVERTED: f64 = 400.0;
/// Cost of two elements under the same one that do not read in the order of the source.
const DISORDER: f64 = 1.0;
/// Cost of a branch that a shared end does not stand after, and of each half cell between this end and their middle, or
/// the main path.
const EARLY: f64 = 40.0;
const OFF_CENTER: f64 = 10.0;
/// Cost of a numbered step that is before the previous one across or down the page, and of one that is before it in both
/// directions.
const ASIDE_IN_ORDER: f64 = 20.0;
const BACK_IN_ORDER: f64 = 110.0;
/// Cost of a way through a disc that the eye would not follow.
const MISREAD: f64 = 36.0;

/// A deterministic pseudo random generator (SplitMix64).
pub struct Random(pub u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    pub fn below(&mut self, bound: usize) -> usize {
        (self.next() % bound as u64) as usize
    }

    pub fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1_u64 << 53) as f64
    }
}

/// The cells a node covers, both bounds included. The origin moves freely during the search.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
struct Spot {
    x: (i32, i32),
    y: (i32, i32),
}

impl Spot {
    fn covering(cells: &Cells) -> Self {
        let range = |low: usize, high: usize| (low as i32, high as i32);
        Self { x: range(cells.left, cells.right), y: range(cells.top, cells.bottom) }
    }

    /// Whether it stands on the straight line that joins two others.
    fn is_between(self, a: Self, b: Self) -> bool {
        let covers = |own: (i32, i32), a: (i32, i32), b: (i32, i32)| steps(own, a) == 0 && steps(own, b) == 0;
        let splits =
            |own: (i32, i32), a: (i32, i32), b: (i32, i32)| steps(a, own).signum() * steps(own, b).signum() > 0;
        (covers(self.y, a.y, b.y) && splits(self.x, a.x, b.x)) || (covers(self.x, a.x, b.x) && splits(self.y, a.y, b.y))
    }

    fn single(x: i32, y: i32) -> Self {
        Self { x: (x, x), y: (y, y) }
    }

    fn moved(self, dx: i32, dy: i32) -> Self {
        Self { x: (self.x.0 + dx, self.x.1 + dx), y: (self.y.0 + dy, self.y.1 + dy) }
    }

    /// The same size, with its first cell where `other` has its own.
    fn at(self, other: Spot) -> Self {
        self.moved(other.x.0 - self.x.0, other.y.0 - self.y.0)
    }

    /// The same size, touching `other` on the side that the direction points to.
    fn beside(self, other: Spot, (dx, dy): (i32, i32)) -> Self {
        let first = |own: (i32, i32), other: (i32, i32), direction: i32| match direction {
            1 => other.1 + 1,
            -1 => other.0 - 1 - (own.1 - own.0),
            _ => other.0,
        };
        self.at(Self::single(first(self.x, other.x, dx), first(self.y, other.y, dy)))
    }

    fn overlaps(self, other: Spot) -> bool {
        self.x.0 <= other.x.1 && other.x.0 <= self.x.1 && self.y.0 <= other.y.1 && other.y.0 <= self.y.1
    }

    fn area(self) -> i32 {
        (self.x.1 - self.x.0 + 1) * (self.y.1 - self.y.0 + 1)
    }

    fn union(self, other: Spot) -> Self {
        let join = |a: (i32, i32), b: (i32, i32)| (a.0.min(b.0), a.1.max(b.1));
        Self { x: join(self.x, other.x), y: join(self.y, other.y) }
    }

    fn extra(self) -> i32 {
        self.x.1 - self.x.0 + self.y.1 - self.y.0
    }

    /// Exchanges rows and columns, to judge a downward composition with the rules of a rightward one.
    fn turned(self) -> Self {
        Self { x: self.y, y: self.x }
    }
}

/// An element with more links than this is the hub of the diagram.
const HUB: i32 = 8;

/// How many cells an element can cover. A hub reads better as a small box with links on its four sides than as
/// a long bar.
fn widest(degree: i32, limit: i32) -> i32 {
    if degree > HUB { 1 } else { degree.clamp(1, limit) }
}

/// Steps from one range to the other, zero when they share a position.
fn steps(from: (i32, i32), to: (i32, i32)) -> i32 {
    if to.0 > from.1 {
        to.0 - from.1
    } else if to.1 < from.0 {
        to.1 - from.0
    } else {
        0
    }
}

/// Twice the middle, to stay with whole numbers.
fn middle(range: (i32, i32)) -> i32 {
    range.0 + range.1
}

/// Where a link leaves a node and reaches the other, in half cells. Nodes that share a row or a column
/// are joined straight.
fn joint(a: Spot, b: Spot) -> ((i32, i32), (i32, i32)) {
    let along = |a: (i32, i32), b: (i32, i32)| {
        let (low, high) = (a.0.max(b.0), a.1.min(b.1));
        if low <= high { (low + high, low + high) } else { (middle(a), middle(b)) }
    };
    let (x, y) = (along(a.x, b.x), along(a.y, b.y));
    ((x.0, y.0), (x.1, y.1))
}

/// A composition and its estimated cost.
#[derive(Debug, Clone)]
pub struct Candidate {
    pub cells: Vec<Cells>,
    pub estimate: f64,
    /// The share of the estimate that a finished drawing cannot measure: order, symmetry, alignment.
    pub structure: f64,
    /// The restart it descends from.
    pub lineage: usize,
    pub flow: Flow,
}

/// The best compositions of a restart, with their costs.
type Pool = Vec<(f64, Vec<Spot>)>;

pub struct Problem<'a> {
    pub diagram: &'a Diagram,
    pub profile: Profile,
    /// Links between nodes. A link to a group stands for one link to its first element.
    links: Vec<(NodeId, NodeId)>,
    /// Links that close a cycle, expected to run against the flow.
    backward: Vec<bool>,
    /// Pairs of interchangeable links: same source, same style, no label, targets of the same role.
    twins: Vec<(usize, usize)>,
    /// Elements that come after the same ones and lead to the same ones.
    parallels: Vec<(NodeId, NodeId)>,
    /// The elements of one group that a same element leads to, when there are three or more and most of them
    /// lead nowhere else.
    ranks: Vec<Vec<NodeId>>,
    /// Elements used by a single other one, after it.
    resources: Vec<(NodeId, NodeId)>,
    /// Whether each link goes to an element that only leads back.
    returning: Vec<bool>,
    /// Elements that each element is linked to.
    neighbours: Vec<Vec<NodeId>>,
    /// In a numbered diagram, elements that are met one after the other. Going back to a known one breaks no order.
    in_order: Vec<(NodeId, NodeId)>,
    /// The ends that several elements lead to, with these elements.
    shared_ends: Vec<(NodeId, Vec<NodeId>)>,
    /// Links that leave the same element: one to an element that only leads back, the other one onwards.
    loops: Vec<(usize, usize)>,
    /// Whether each group holds each node.
    membership: Vec<bool>,
    /// Whether two links have no element in common, for each pair of them.
    disjoint: Vec<bool>,
    frames: Vec<Frame>,
    /// Elements that everything revolves around.
    hubs: Vec<NodeId>,
    /// Links of the longest path from the origin, without the parallel branches.
    spine: Vec<usize>,
    /// The links before and after each disc of a group.
    passages: Vec<(usize, usize)>,
    /// Pairs of elements that attract each other, with the cost of each cell between them.
    relatives: Vec<(NodeId, NodeId, f64)>,
    /// Members of two groups that play the same part, side by side.
    alike: Vec<(Vec<NodeId>, Vec<NodeId>)>,
    /// Where the reader starts, and the first links they follow.
    origin: NodeId,
    opening: Vec<usize>,
    /// How many cells a node can cover in a row.
    spans: Vec<i32>,
    /// The elements that stand under another one, and move with it.
    hierarchy: Hierarchy,
    /// Each child with the element it has to stand under.
    inherited: Vec<(NodeId, NodeId)>,
    length: i32,
    breadth: i32,
}

pub fn compose(problem: &Problem) -> Vec<Candidate> {
    let run = |restart: usize| {
        // A hierarchy only reads down.
        let is_rightward = restart.is_multiple_of(2) && problem.hierarchy.is_flat();
        let flow = if is_rightward { Flow::Rightward } else { Flow::Downward };
        // Some of them start from a folded path, which is hard to find by chance.
        let folded = restart.is_multiple_of(4).then(|| problem.folded(4 + restart as i32 / 4 % 4)).flatten();
        // Others are held to a number of columns: left alone, they would all settle on the same shape.
        let columns = (restart % 4 >= 2).then(|| problem.columns(restart / 4));
        // The holes of the groups can trap the search: only half of the restarts look at them.
        let watched = restart / 4 % 2 == 1;
        let random = &mut Random(0x7472_616D_6500 + restart as u64);
        (flow, problem.anneal(flow, folded, columns, watched, random))
    };
    // Each restart has its own seed and its own pool, so running them side by side changes nothing.
    let restarts = (0..RESTARTS * problem.effort()).collect();
    let pools: Vec<(Flow, Pool)> = super::in_parallel(restarts, run);
    // Every restart keeps its best ones, even when another restart did better: the estimate can be wrong.
    let mut seen = HashSet::new();
    let mut candidates = Vec::new();
    for (lineage, (flow, pool)) in pools.into_iter().enumerate() {
        let fresh = pool.into_iter().filter(|(_, spots)| seen.insert(spots.clone())).take(KEPT_PER_RESTART);
        // The cost of a shape held on purpose is not a fault of the composition.
        candidates
            .extend(fresh.map(|(_, spots)| Candidate::new(problem, problem.cost(&spots, flow), lineage, flow, &spots)));
    }
    candidates
}

/// Compositions one or two moves away from `origin`, for a search on finished drawings.
pub fn neighbours(problem: &Problem, origin: &Candidate, count: usize, seed: u64) -> Vec<Candidate> {
    let mut random = Random(0x6E65_6172_0000 + seed);
    let spots: Vec<Spot> = origin.cells.iter().map(Spot::covering).collect();
    let mut seen = HashSet::from([spots.clone()]);
    let mut found = Vec::new();
    for attempt in 0..count * 12 {
        let mut next = spots.clone();
        for _ in 0..=attempt % 3 {
            problem.mutate(&mut next, origin.flow, &mut random);
        }
        let next = normalized(&next);
        let estimate = problem.cost(&next, origin.flow);
        if estimate < origin.estimate + NEARBY && seen.insert(next.clone()) {
            found.push(Candidate::new(problem, estimate, origin.lineage, origin.flow, &next));
        }
    }
    found.sort_by(|a, b| a.estimate.total_cmp(&b.estimate));
    // The estimate can be wrong: only half of them are the most promising ones.
    let promising = count.div_ceil(2);
    if found.len() > count {
        let rest = found.split_off(promising);
        let step = rest.len() as f64 / (count - promising) as f64;
        found.extend((0..count - promising).map(|i| rest[(i as f64 * step) as usize].clone()));
    }
    found
}

impl Candidate {
    /// The composition written by the author.
    pub fn imposed(cells: Vec<Cells>) -> Self {
        Self { cells, estimate: 0.0, structure: 0.0, lineage: 0, flow: Flow::Downward }
    }

    fn new(problem: &Problem, estimate: f64, lineage: usize, flow: Flow, spots: &[Spot]) -> Self {
        let structure = estimate - problem.measured(spots) + problem.group_vacancy(spots);
        Self { estimate, structure, lineage, flow, cells: to_cells(spots) }
    }
}

/// Cells counted from the first row and the first column.
fn to_cells(spots: &[Spot]) -> Vec<Cells> {
    let shift = spots.iter().fold((0, 0), |s, spot| (s.0.min(spot.x.0), s.1.min(spot.y.0)));
    let index = |value: i32, shift: i32| (value - shift) as usize;
    spots
        .iter()
        .map(|spot| Cells {
            left: index(spot.x.0, shift.0),
            right: index(spot.x.1, shift.0),
            top: index(spot.y.0, shift.1),
            bottom: index(spot.y.1, shift.1),
        })
        .collect()
}

impl<'a> Problem<'a> {
    pub fn new(diagram: &'a Diagram) -> Self {
        let links = node_links(diagram);
        let count = diagram.nodes.len();
        let backward = backward_links(count, &links);
        let twins = twins(diagram, &links);
        let origin = (0..count).find(|&n| links.iter().all(|&(_, to)| to != n)).unwrap_or(0);
        let mut opening = Vec::new();
        let mut reached = origin;
        while let Some(next) = (0..links.len()).find(|&l| links[l].0 == reached && !backward[l]) {
            // Without a direction, there is no first step.
            if opening.len() == 2 || !diagram.kind.traits.is_directed {
                break;
            }
            opening.push(next);
            reached = links[next].1;
        }
        let degree = |node: NodeId| links.iter().filter(|&&(from, to)| from == node || to == node).count() as i32;
        let profile = Profile::of(diagram);
        let parallels = parallels(diagram, &links);
        let forks =
            |(from, to): (NodeId, NodeId)| parallels.iter().any(|&(a, b)| [a, b].iter().any(|&n| n == from || n == to));
        let alike = if profile.alike_groups { alike_groups(diagram) } else { Vec::new() };
        let spans = diagram.nodes.iter().enumerate();
        let shared_ends = shared_ends(diagram, &links);
        let spans = spans.map(|(n, node)| match keeps_own_size(node) {
            // Between two columns, an end stands in the middle of what leads to it.
            true if shared_ends.iter().any(|(end, _)| *end == n) => 2,
            true => 1,
            false => widest(degree(n), profile.span),
        });
        let spans = spans.collect();
        let returning = returning(&links, &backward);
        let hierarchy = Hierarchy::new(diagram);
        let branches = links.iter().copied().zip(diagram.edges()).filter(|(_, edge)| is_branch(diagram, edge));
        // A family has to fit in the search, whatever the number of the other elements.
        let widest = |size: fn(&super::trunks::Arrangement) -> i32| {
            let families = (0..count).filter(|&node| hierarchy.parents[node].is_none());
            families.map(|root| size(&hierarchy.arrange(root, &hierarchy.children))).max().unwrap_or(0)
        };
        let extent = if hierarchy.is_flat() { 0 } else { 2 + widest(|family| family.width).max(widest(|f| f.height)) };
        Self {
            diagram,
            profile,
            twins,
            membership: (0..diagram.groups.len())
                .flat_map(|group| (0..count).map(move |node| diagram.group_contains(group, node)))
                .collect(),
            disjoint: links.iter().flat_map(|a| links.iter().map(move |b| are_disjoint(a, b))).collect(),
            frames: (0..diagram.groups.len()).map(|group| Frame::new(diagram, &links, group)).collect(),
            hubs: hubs(diagram),
            // Parallel branches spread on both sides of the path, which is neither a turn nor a step back.
            passages: passages(diagram),
            spine: spine(diagram, &links, &backward).into_iter().filter(|&link| !forks(links[link])).collect(),
            alike: alike.into_iter().map(|(a, b)| (members(diagram, a), members(diagram, b))).collect(),
            parallels,
            ranks: ranks(diagram, &links),
            loops: loops(&links, &backward, &returning),
            returning,
            in_order: if diagram.is_numbered() { in_order(&links) } else { Vec::new() },
            shared_ends,
            neighbours: (0..count).map(|node| neighbours_of(node, &links)).collect(),
            resources: resources(&links),
            relatives: Families::new(diagram).relatives(),
            origin,
            opening,
            spans,
            // Past 20 elements, a page needs more lines, and the search some room to move them.
            length: extent.max(count.min(if count > 20 { 12 } else { 9 }) as i32),
            breadth: extent.max(count.min(if count > 20 { 8 } else { 7 }) as i32),
            inherited: branches.map(|(link, _)| link).collect(),
            hierarchy,
            links,
            backward,
        }
    }

    /// How much wider the search is on a small diagram, where every drawing is quick.
    pub fn effort(&self) -> usize {
        let effort = (48 / self.diagram.nodes.len().max(1)).clamp(1, 4);
        // Without a direction to follow, there are more ways to go wrong.
        if self.diagram.kind.traits.is_directed { effort } else { 2 * effort }
    }

    fn holds(&self, group: GroupId, node: NodeId) -> bool {
        self.membership[group * self.spans.len() + node]
    }

    /// Columns and rows of the search.
    fn bounds(&self, flow: Flow) -> (i32, i32) {
        match flow {
            Flow::Rightward => (self.length, self.breadth),
            Flow::Downward => (self.breadth, self.length),
        }
    }

    /// Starting point of a diagram with families: each one where it finds room, in declaration order.
    fn packed(&self, columns: i32) -> Vec<Spot> {
        let mut spots: Vec<Option<Spot>> = vec![None; self.spans.len()];
        for root in (0..spots.len()).filter(|&node| self.hierarchy.parents[node].is_none()) {
            let family = self.hierarchy.arrange(root, &self.hierarchy.children);
            let room = (columns - family.width).max(0);
            let anchors = (0..).flat_map(|y| (0..=room).map(move |x| (x, y)));
            let spot = |x: i32, y: i32| {
                let place = move |&(node, columns, row): &(NodeId, (i32, i32), i32)| {
                    (node, Spot { x: (columns.0 + x, columns.1 + x), y: (row + y, row + y) })
                };
                family.places.iter().map(place).collect::<Vec<_>>()
            };
            let is_free = |places: &Vec<(NodeId, Spot)>| {
                places.iter().all(|(_, own)| spots.iter().flatten().all(|other| !own.overlaps(*other)))
            };
            let found = anchors.map(|(x, y)| spot(x, y)).find(is_free).expect("there is room below");
            found.into_iter().for_each(|(node, spot)| spots[node] = Some(spot));
        }
        spots.into_iter().map(|spot| spot.expect("every element has a family")).collect()
    }

    /// Tries one random change that keeps every family together.
    fn mutate_families(&self, spots: &mut [Spot], flow: Flow, random: &mut Random) {
        const AROUND: [(i32, i32); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];
        let (columns, rows) = self.bounds(flow);
        let fits = |spot: &Spot| spot.x.0 >= 0 && spot.y.0 >= 0 && spot.x.1 < columns && spot.y.1 < rows;
        let family = |node: NodeId| {
            let root = self.hierarchy.root(node);
            (0..spots.len()).filter(|&other| self.hierarchy.root(other) == root).collect::<Vec<_>>()
        };
        let node = random.below(spots.len());
        let mut next = spots.to_vec();
        let shift = |next: &mut [Spot], members: &[NodeId], (dx, dy): (i32, i32)| {
            members.iter().for_each(|&member| next[member] = next[member].moved(dx, dy));
        };
        let around = AROUND[random.below(4)];
        match random.below(10) {
            0..=4 => {
                let by = |target: Spot| (target.x.0 - spots[node].x.0, target.y.0 - spots[node].y.0);
                let linked = &self.neighbours[node];
                let step = match random.below(5) {
                    0 => by(Spot::single(random.below(columns as usize) as i32, random.below(rows as usize) as i32)),
                    1 | 2 if !linked.is_empty() => {
                        by(spots[node].beside(spots[linked[random.below(linked.len())]], around))
                    }
                    _ => around,
                };
                shift(&mut next, &family(node), step);
            }
            // Trade places with another family.
            5..=6 => {
                let other = random.below(spots.len());
                let (own, others) = (family(node), family(other));
                if own.contains(&other) {
                    return;
                }
                let (dx, dy) = (spots[other].x.0 - spots[node].x.0, spots[other].y.0 - spots[node].y.0);
                shift(&mut next, &own, (dx, dy));
                shift(&mut next, &others, (-dx, -dy));
            }
            7 if !self.diagram.groups.is_empty() => {
                let group = random.below(self.diagram.groups.len());
                let members: Vec<NodeId> = (0..spots.len()).filter(|&node| self.holds(group, node)).collect();
                shift(&mut next, &members, around);
            }
            // Exchange two elements under the same one.
            _ => {
                let Some(parent) = self.hierarchy.parents[node] else { return };
                let mut children = self.hierarchy.children.clone();
                for siblings in &mut children {
                    siblings.sort_by_key(|&child| (spots[child].y, spots[child].x));
                }
                let siblings = &mut children[parent];
                let place = siblings.iter().position(|&child| child == node).expect("one of its children");
                let other = random.below(siblings.len());
                siblings.swap(place, other);
                let root = self.hierarchy.root(node);
                let members = family(node);
                let left = members.iter().map(|&member| spots[member].x.0).min().unwrap_or(0);
                for (member, (first, last), row) in self.hierarchy.arrange(root, &children).places {
                    let row = row + spots[root].y.0;
                    next[member] = Spot { x: (first + left, last + left), y: (row, row) };
                }
            }
        }
        let is_apart = |a: usize| next[a + 1..].iter().all(|other| !next[a].overlaps(*other));
        if next.iter().all(fits) && (0..next.len()).all(is_apart) {
            spots.copy_from_slice(&next);
        }
    }

    /// Starting point: one column per step of the flow, in declaration order.
    fn layered(&self) -> Vec<Spot> {
        let layer = layers(self.diagram.nodes.len(), &self.links, &self.backward);
        let mut taken = HashSet::new();
        layer
            .into_iter()
            .map(|layer| {
                let mut cell = (layer.min(self.length - 1), 0);
                while !taken.insert(cell) {
                    cell.1 += 1;
                    if cell.1 >= self.breadth {
                        cell = ((cell.0 + 1) % self.length, 0);
                    }
                }
                Spot::single(cell.0, cell.1)
            })
            .collect()
    }

    /// The steps in the order of the flow, folded into rows of `width` columns read in turn rightward and leftward.
    fn folded(&self, width: i32) -> Option<Vec<Spot>> {
        if self.profile.fold >= self.profile.reversal {
            return None;
        }
        let layer = layers(self.spans.len(), &self.links, &self.backward);
        let last = layer.iter().copied().max().unwrap_or(0);
        if last < width {
            return None;
        }
        let members = |step: i32| (0..layer.len()).filter(|&n| layer[n] == step).collect::<Vec<_>>();
        let mut spots = vec![Spot::single(0, 0); layer.len()];
        let mut top = 0;
        for (row, first) in (0..=last).step_by(width as usize).enumerate() {
            let steps: Vec<Vec<NodeId>> = (first..=last.min(first + width - 1)).map(members).collect();
            // An even number of branches leaves the median free for the path.
            let height = |count: usize| if count.is_multiple_of(2) { 2 * count as i32 - 1 } else { count as i32 };
            let highest = steps.iter().map(|step| height(step.len())).max().unwrap_or(1);
            for (column, step) in steps.iter().enumerate() {
                let x = if row.is_multiple_of(2) { column as i32 } else { width - 1 - column as i32 };
                let apart = if step.len().is_multiple_of(2) { 2 } else { 1 };
                let start = top + (highest - height(step.len())) / 2;
                for (i, &node) in step.iter().enumerate() {
                    spots[node] = Spot::single(x, start + apart * i as i32);
                }
            }
            top += highest;
        }
        let (columns, rows) = self.bounds(Flow::Rightward);
        (width <= columns && top <= rows).then_some(spots)
    }

    /// Simulated annealing. From a given `start`, it stays cool enough not to forget it.
    /// A number of columns to try, around that of a square.
    fn columns(&self, attempt: usize) -> i32 {
        let square = (self.diagram.nodes.len() as f64).sqrt().ceil() as i32;
        square - 1 + attempt as i32 % SHAPES
    }

    fn anneal(
        &self,
        flow: Flow,
        start: Option<Vec<Spot>>,
        columns: Option<i32>,
        watched: bool,
        random: &mut Random,
    ) -> Vec<(f64, Vec<Spot>)> {
        let misshapen = |spots: &[Spot]| {
            let first = spots.iter().map(|spot| spot.x.0).min().unwrap_or(0);
            let last = spots.iter().map(|spot| spot.x.1).max().unwrap_or(0);
            columns.map_or(0.0, |columns| MISSHAPEN * f64::from((last - first + 1 - columns).abs()))
        };
        let penalty = |spots: &[Spot]| misshapen(spots) + if watched { self.group_vacancy(spots) } else { 0.0 };
        let mut pool = Vec::new();
        let heat = if start.is_some() { 5.0 } else { 14.0 };
        let is_given = start.is_some();
        let is_flat = self.hierarchy.is_flat();
        let packed = || self.packed(columns.unwrap_or(self.length));
        let mut current = start.unwrap_or_else(|| if is_flat { self.layered() } else { packed() });
        if flow == Flow::Downward && !is_given && is_flat {
            current.iter_mut().for_each(|spot| *spot = spot.turned());
        }
        let mut cost = self.cost(&current, flow) + penalty(&current);
        let mut best = (cost, current.clone());
        let size = (self.diagram.nodes.len() as f64 / 12.0).max(1.0);
        let steps = (STEPS as f64 * size.powi(3)) as usize;
        for step in 0..steps {
            let progress = step as f64 / steps as f64;
            let temperature = heat * (1.0 - progress).powi(2) + 0.05;
            let mut next = current.clone();
            self.mutate(&mut next, flow, random);
            if next == current {
                continue;
            }
            // The highest cost that this step accepts.
            let limit = cost - temperature * random.unit().max(f64::MIN_POSITIVE).ln();
            let penalty = penalty(&next);
            if let Some(next_cost) = self.cost_within(&next, flow, limit - penalty) {
                (current, cost) = (next, next_cost + penalty);
                if cost < best.0 + 8.0 && progress > 0.5 {
                    pool.push((cost, normalized(&current)));
                }
                if cost < best.0 {
                    best = (cost, current.clone());
                }
            }
        }
        pool.push((best.0, normalized(&best.1)));
        pool.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        pool.dedup();
        pool.truncate(4 * KEPT_PER_RESTART);
        pool
    }

    /// Tries one random change. A change that does not fit leaves the composition as it was.
    fn mutate(&self, spots: &mut Vec<Spot>, flow: Flow, random: &mut Random) {
        const AROUND: [(i32, i32); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];
        if !self.hierarchy.is_flat() {
            return self.mutate_families(spots, flow, random);
        }
        let (columns, rows) = self.bounds(flow);
        let fits = |spot: Spot| spot.x.0 >= 0 && spot.y.0 >= 0 && spot.x.1 < columns && spot.y.1 < rows;
        if !self.shared_ends.is_empty() && random.below(16) == 0 {
            let (end, before) = &self.shared_ends[random.below(self.shared_ends.len())];
            let target = after(before.iter().map(|&node| spots[node]), flow);
            let is_free = |(n, spot): (usize, &Spot)| n == *end || !spot.overlaps(target);
            if fits(target) && spots.iter().enumerate().all(is_free) {
                spots[*end] = target;
            }
            return;
        }
        let node = random.below(spots.len());
        match random.below(12) {
            // Move one node, or trade places with the node already there.
            0..=4 => {
                let (dx, dy) = AROUND[random.below(4)];
                let target = match (random.below(6), self.neighbours[node].len()) {
                    (0, _) | (1, 0) => {
                        let (x, y) = (random.below(columns as usize), random.below(rows as usize));
                        spots[node].at(Spot::single(x as i32, y as i32))
                    }
                    // Right beside an element it is linked to.
                    (1, linked) => spots[node].beside(spots[self.neighbours[node][random.below(linked)]], (dx, dy)),
                    _ => spots[node].moved(dx, dy),
                };
                let mut inside = (0..spots.len()).filter(|&n| n != node && spots[n].overlaps(target));
                match (inside.next(), inside.next()) {
                    (None, _) if fits(target) => spots[node] = target,
                    (Some(other), None) if fits(target) => {
                        let freed = spots[other].at(spots[node]);
                        let is_free = |(n, spot): (usize, &Spot)| n == node || n == other || !spot.overlaps(freed);
                        if fits(freed) && !freed.overlaps(target) && spots.iter().enumerate().all(is_free) {
                            spots[node] = target;
                            spots[other] = freed;
                        }
                    }
                    _ => {}
                }
            }
            5..=6 => {
                let other = random.below(spots.len());
                let (a, b) = (spots[node].at(spots[other]), spots[other].at(spots[node]));
                let is_free =
                    |(n, spot): (usize, &Spot)| n == node || n == other || !(spot.overlaps(a) || spot.overlaps(b));
                if node != other && fits(a) && fits(b) && !a.overlaps(b) && spots.iter().enumerate().all(is_free) {
                    spots[node] = a;
                    spots[other] = b;
                }
            }
            // Slide a whole group.
            7 if !self.diagram.groups.is_empty() => {
                let group = random.below(self.diagram.groups.len());
                let (dx, dy) = AROUND[random.below(4)];
                let is_member = |n: usize| self.holds(group, n);
                let moved: Vec<Spot> = spots
                    .iter()
                    .enumerate()
                    .map(|(n, spot)| if is_member(n) { spot.moved(dx, dy) } else { *spot })
                    .collect();
                let collides = |a: usize, b: usize| is_member(a) && !is_member(b) && moved[a].overlaps(moved[b]);
                let count = moved.len();
                if moved.iter().all(|spot| fits(*spot)) && !(0..count).any(|a| (0..count).any(|b| collides(a, b))) {
                    *spots = moved;
                }
            }
            // Widen a node across a downward flow, or shrink it. A tall box would only waste room.
            8 | 9 if self.spans[node] > 1 && flow == Flow::Downward => {
                let mut spot = spots[node];
                let range = &mut spot.x;
                match random.below(4) {
                    0 => range.0 -= 1,
                    1 => range.1 += 1,
                    2 => range.0 += 1,
                    _ => range.1 -= 1,
                }
                let is_sound = range.0 <= range.1 && range.1 - range.0 < self.spans[node];
                let is_free = |(n, other): (usize, &Spot)| n == node || !other.overlaps(spot);
                if is_sound && fits(spot) && spots.iter().enumerate().all(is_free) {
                    spots[node] = spot;
                }
            }
            // Exchange two neighbouring rows or columns.
            10 => {
                let row = random.below(rows as usize - usize::from(rows > 1)) as i32;
                exchange(spots, row, rows, |spot| &mut spot.y);
            }
            _ => {
                let column = random.below(columns as usize - usize::from(columns > 1)) as i32;
                exchange(spots, column, columns, |spot| &mut spot.x);
            }
        }
    }

    /// Estimated cost of a composition, in the unit of one step away from a straight, forward link.
    fn cost(&self, spots: &[Spot], flow: Flow) -> f64 {
        self.cost_within(spots, flow, f64::INFINITY).expect("no cost is infinite")
    }

    /// The share of the cost that stands for lengths, bends, crossings and proportions.
    fn measured(&self, spots: &[Spot]) -> f64 {
        let length = |&(from, to): &(NodeId, NodeId)| {
            let (dx, dy) = (steps(spots[from].x, spots[to].x).abs(), steps(spots[from].y, spots[to].y).abs());
            let askew = if dx != 0 && dy != 0 { self.profile.askew } else { 0.0 };
            askew + 3.0 * f64::from(dx.min(dy)) + 6.0 * f64::from((dx.max(dy) - 1).max(0))
        };
        let joints = Joints::new(&self.links, spots);
        self.links.iter().map(length).sum::<f64>()
            + self.profile.crossing * self.crossings(&joints) as f64
            + self.profile.obstacle * self.nodes_crossed(spots, &joints, &Occupancy::new(spots)) as f64
            + self.stray_resources(spots)
            + self.proportions(spots)
            + width_cost(spots)
            + self.widened(spots)
    }

    /// A hole over a sixth of the page makes the drawing look unfinished.
    fn vacancy(&self, occupancy: &Occupancy) -> f64 {
        self.profile.vacancy * (occupancy.void_within(None) - 1.0 / 6.0).max(0.0)
    }

    /// Pairs of elements under the same one that are not in the order of the source.
    fn disorder(&self, spots: &[Spot]) -> usize {
        let place = |node: NodeId| (spots[node].y, spots[node].x);
        let swapped = |siblings: &Vec<NodeId>| {
            let after = |(at, &node): (usize, &NodeId)| {
                siblings[at + 1..].iter().filter(|&&other| place(other) < place(node)).count()
            };
            siblings.iter().enumerate().map(after).sum::<usize>()
        };
        self.hierarchy.children.iter().map(swapped).sum()
    }

    /// Same for the groups.
    fn group_vacancy(&self, spots: &[Spot]) -> f64 {
        let occupancy = Occupancy::new(spots);
        let cover = |frame: &Frame| frame.members.iter().map(|&node| spots[node]).reduce(Spot::union);
        let hole = |group: Spot| (occupancy.void_within(Some(group)) - 0.15).max(0.0);
        self.profile.group_vacancy * self.frames.iter().filter_map(cover).map(hole).sum::<f64>()
    }

    fn widened(&self, spots: &[Spot]) -> f64 {
        let extra = |(node, spot): (&Node, &Spot)| self.profile.widening(node) * f64::from(spot.x.1 - spot.x.0);
        self.diagram.nodes.iter().zip(spots).map(extra).sum()
    }

    /// The cost of a composition, or nothing as soon as it is past `limit`: every term adds to it.
    fn cost_within(&self, spots: &[Spot], flow: Flow, limit: f64) -> Option<f64> {
        let turned: Vec<Spot>;
        // From here on, the flow goes along x.
        let read = if flow == Flow::Downward {
            turned = spots.iter().map(|spot| spot.turned()).collect();
            &turned
        } else {
            spots
        };
        let mut cost = 0.0;
        for (link, (&(from, to), &backward)) in self.links.iter().zip(&self.backward).enumerate() {
            let (dx, dy) = (steps(read[from].x, read[to].x), steps(read[from].y, read[to].y));
            cost += 3.0 * f64::from(dy.abs());
            cost += if dx != 0 && dy != 0 { self.profile.askew } else { 0.0 };
            // Reading goes down as well as right, so going up is the exception.
            cost += if dx == 0 && dy < 0 && !backward { 9.0 } else { 0.0 };
            // The way to an element that only leads back is already the way back.
            let backward = backward || (dx < 0 && self.returning[link]);
            cost += match (dx, backward) {
                (0, _) => 3.5 + 4.0 * f64::from((dy.abs() - 1).max(0)),
                (1.., false) => 6.0 * f64::from(dx - 1),
                (..0, true) => 1.5 * f64::from(-dx - 1),
                (-1, false) if dy == 0 => self.profile.fold,
                (_, false) => self.profile.reversal + 6.0 * f64::from(-dx),
                (_, true) => 8.0 * f64::from(dx),
            };
        }
        cost += 6.0 * self.asymmetry(read);
        cost += self.broken_twins(read)
            + self.uneven_parallels(spots)
            + self.broken_ranks(spots)
            + self.misled(read)
            + self.stray_resources(spots)
            + self.opening(read)
            + self.spine(read)
            + self.unlike_groups(read);
        cost += self.scattering(read)
            + self.climbs(spots)
            + self.misplaced_ends(spots)
            + self.reversed_steps(spots)
            + self.misreadings(spots)
            + self.eccentricity(spots)
            + self.proportions(spots)
            + width_cost(spots)
            + self.widened(spots);
        let is_inverted = |&&(child, parent): &&(NodeId, NodeId)| spots[parent].y.0 >= spots[child].y.0;
        cost += INVERTED * self.inherited.iter().filter(is_inverted).count() as f64;
        cost += DISORDER * self.disorder(spots) as f64;
        let joints = Joints::new(&self.links, read);
        let occupancy = Occupancy::new(read);
        // The terms that take the longest come last.
        let terms: [&dyn Fn() -> f64; 6] = [
            &|| self.vacancy(&occupancy),
            &|| 4.0 * occupancy.empty_blocks() as f64 + 5.0 * occupancy.sparse_lines() as f64,
            &|| self.profile.crossing * self.crossings(&joints) as f64,
            &|| self.stretching(read),
            &|| {
                let price = self.profile.obstacle + self.profile.interposed;
                price * self.nodes_crossed(read, &joints, &occupancy) as f64
            },
            &|| self.framing(spots),
        ];
        for term in terms {
            if cost > limit {
                return None;
            }
            cost += term();
        }
        (cost <= limit).then_some(cost)
    }

    /// Links that cut each other. Two links that share an element meet there, which is no crossing.
    fn crossings(&self, joints: &Joints) -> usize {
        let Joints { from_x, from_y, to_x, to_y } = joints;
        let count = self.links.len();
        let mut crossings = 0;
        // Written without branches on small integers, so that several pairs are tested at once.
        for i in 0..count {
            let (ax, ay, bx, by) = (from_x[i], from_y[i], to_x[i], to_y[i]);
            let side =
                |px: i16, py: i16, qx: i16, qy: i16, rx: i16, ry: i16| (qx - px) * (ry - py) - (qy - py) * (rx - px);
            let opposite = |a: i16, b: i16| ((a < 0) & (b > 0)) | ((a > 0) & (b < 0));
            let others = from_x[i + 1..].iter().zip(&from_y[i + 1..]).zip(to_x[i + 1..].iter().zip(&to_y[i + 1..]));
            let found: i16 = others
                .zip(&self.disjoint[i * count + i + 1..(i + 1) * count])
                .map(|(((&cx, &cy), (&dx, &dy)), &disjoint)| {
                    let apart = opposite(side(ax, ay, bx, by, cx, cy), side(ax, ay, bx, by, dx, dy));
                    let across = opposite(side(cx, cy, dx, dy, ax, ay), side(cx, cy, dx, dy, bx, by));
                    i16::from(disjoint & apart & across)
                })
                .sum();
            crossings += found as usize;
        }
        crossings
    }

    /// Elements that the straight line of a link would go through.
    fn nodes_crossed(&self, spots: &[Spot], joints: &Joints, occupancy: &Occupancy) -> usize {
        let crossed = |(link, &(from, to)): (usize, &(NodeId, NodeId))| {
            let (a, b) = joints.of(link);
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            // The line passes at less than 0.4 cell of the middle of this one.
            let on_the_way = |x: i32, y: i32| {
                let (px, py) = (2 * x - a.0, 2 * y - a.1);
                let along = px * dx + py * dy;
                let off = (px * dy - py * dx).abs();
                along > 0 && along < dx * dx + dy * dy && 10 * off < 8 * dx.abs().max(dy.abs())
            };
            // Such cells lie between both ends, given in half cells.
            let between = |a: i32, b: i32| (a.min(b) + 1).div_euclid(2)..=a.max(b).div_euclid(2);
            let cells = between(a.1, b.1).flat_map(|y| between(a.0, b.0).map(move |x| (x, y)));
            let is_crossed = |&(x, y): &(i32, i32)| {
                let Some(node) = occupancy.at(x, y) else { return false };
                // A wide element counts once, for its first cell on the way.
                let is_first = || {
                    let Spot { x: columns, y: rows } = spots[node];
                    let mut own = (rows.0..=rows.1).flat_map(|y| (columns.0..=columns.1).map(move |x| (x, y)));
                    own.find(|&(x, y)| on_the_way(x, y)) == Some((x, y))
                };
                node != from && node != to && on_the_way(x, y) && (spots[node].extra() == 0 || is_first())
            };
            cells.filter(is_crossed).count()
        };
        self.links.iter().enumerate().map(crossed).sum()
    }

    /// Interchangeable links should mirror each other, or one would look more important.
    fn broken_twins(&self, spots: &[Spot]) -> f64 {
        let offset = |link: usize| {
            let (from, to) = self.links[link];
            (middle(spots[to].x) - middle(spots[from].x), middle(spots[to].y) - middle(spots[from].y))
        };
        let mirrored = |(a, b): &&(usize, usize)| {
            let (a, b) = (offset(*a), offset(*b));
            (a.0 == b.0 && a.1 == -b.1) || (a.1 == b.1 && a.0 == -b.0)
        };
        self.profile.twins * self.twins.iter().filter(|pair| !mirrored(pair)).count() as f64
    }

    /// The flow starts at the top left, then goes forward or down.
    /// What an element leads to in one group reads best on a single row or column.
    fn broken_ranks(&self, spots: &[Spot]) -> f64 {
        let lines = |rank: &Vec<NodeId>| {
            let count = |line: fn(&Spot) -> (i32, i32)| {
                rank.iter().map(|&node| line(&spots[node]).0).collect::<BTreeSet<_>>().len()
            };
            count(|spot| spot.x).min(count(|spot| spot.y))
        };
        60.0 * self.ranks.iter().map(|rank| lines(rank) - 1).sum::<usize>() as f64
    }

    /// A resource stands in line with the only element that uses it.
    fn stray_resources(&self, spots: &[Spot]) -> f64 {
        let askew = |&&(owner, resource): &&(NodeId, NodeId)| {
            steps(spots[owner].x, spots[resource].x) != 0 && steps(spots[owner].y, spots[resource].y) != 0
        };
        14.0 * self.resources.iter().filter(askew).count() as f64
    }

    /// The straight way out of an element leads to its destination, not to a loop back to an earlier element.
    fn misled(&self, spots: &[Spot]) -> f64 {
        let straight = |link: usize| {
            let (from, to) = self.links[link];
            steps(spots[from].y, spots[to].y) == 0 && steps(spots[from].x, spots[to].x) > 0
        };
        30.0 * self.loops.iter().filter(|&&(back, on)| straight(back) && !straight(on)).count() as f64
    }

    /// Parallel elements stand side by side, between what comes before and what comes after.
    fn uneven_parallels(&self, spots: &[Spot]) -> f64 {
        let cost = |&(a, b): &(NodeId, NodeId)| {
            let between = |line: fn(&Spot) -> (i32, i32)| {
                steps(line(&spots[a]), line(&spots[b])) == 0
                    && self.links.iter().all(|&(from, to)| {
                        let (joins, other) = if to == a { (true, from) } else { (from == a, to) };
                        let away = steps(line(&spots[a]), line(&spots[other]));
                        !joins || (to == a && away < 0) || (from == a && away > 0)
                    })
            };
            // What they share stands on their median, so that both branches weigh the same.
            let line: fn(&Spot) -> (i32, i32) = match (between(|spot| spot.x), between(|spot| spot.y)) {
                (true, _) => |spot| spot.y,
                (_, true) => |spot| spot.x,
                _ => return 150.0,
            };
            let median = middle(line(&spots[a])) + middle(line(&spots[b]));
            let shared = self.links.iter().filter_map(|&(from, to)| match a {
                a if a == from => Some(to),
                a if a == to => Some(from),
                _ => None,
            });
            50.0 * shared.filter(|&other| 2 * middle(line(&spots[other])) != median).count() as f64
        };
        self.parallels.iter().map(cost).sum()
    }

    fn opening(&self, spots: &[Spot]) -> f64 {
        let left = spots.iter().map(|spot| spot.x.0).min().unwrap_or(0);
        let top = spots.iter().map(|spot| spot.y.0).min().unwrap_or(0);
        let origin = spots[self.origin];
        let away = 3.0 * f64::from(origin.x.0 - left) + 4.0 * f64::from(origin.y.0 - top);
        let start = self.profile.corner * away;
        let turns = self.opening.iter().map(|&link| {
            let (from, to) = self.links[link];
            match (steps(spots[from].x, spots[to].x), steps(spots[from].y, spots[to].y)) {
                (1.., _) => 0.0,
                (0, 0..) => 1.0,
                (..0, _) => 12.0,
                (0, _) => 8.0,
            }
        });
        3.0 * (start + turns.sum::<f64>())
    }

    /// The members of a family stay next to each other.
    fn scattering(&self, spots: &[Spot]) -> f64 {
        let apart = |&(a, b, attraction): &(NodeId, NodeId, f64)| {
            let (dx, dy) = (steps(spots[a].x, spots[b].x).abs(), steps(spots[a].y, spots[b].y).abs());
            // Out of line, they do not read as a family even when they touch.
            let askew = if dx > 0 && dy > 0 { 1 } else { 0 };
            attraction * f64::from((dx + dy - 1).max(0) + askew)
        };
        self.relatives.iter().map(apart).sum()
    }

    /// A wide element is only worth it when several straight links leave from the same side.
    fn stretching(&self, spots: &[Spot]) -> f64 {
        let cost = |(node, spot): (NodeId, &Spot)| {
            let straight = |other: NodeId| other != node && steps(spot.y, spots[other].y) == 0;
            let ends = self.links.iter().zip(self.diagram.edges()).filter_map(|(&(from, to), edge)| match node {
                // A link to a group does not start from the element itself.
                n if edge.from == Endpoint::Node(n) => Some(to),
                n if edge.to == Endpoint::Node(n) => Some(from),
                _ => None,
            });
            let joined: HashSet<NodeId> = ends.filter(|&other| straight(other)).collect();
            // One link on each side would only hide a bend inside the box.
            let before = joined.iter().filter(|&&other| spots[other].x.0 < spot.x.0).count();
            let idle = (spot.extra() + 1 - before.max(joined.len() - before) as i32).max(0);
            // A lone link meets a wide element in its middle, unless the other one is wide too.
            let aside = |before: bool| {
                let mut side = joined.iter().filter(|&&other| (spots[other].x.0 < spot.x.0) == before);
                match (side.next(), side.next()) {
                    (Some(&other), None) if spots[other].extra() == 0 => {
                        (middle(spots[other].y) - middle(spot.y)).abs()
                    }
                    _ => 0,
                }
            };
            2.5 * f64::from(spot.extra()) + 80.0 * f64::from(idle) + 12.0 * f64::from(aside(true) + aside(false))
        };
        // An element that keeps its own size does not grow with its cells.
        let is_wide = |&(node, spot): &(NodeId, &Spot)| spot.extra() > 0 && !keeps_own_size(&self.diagram.nodes[node]);
        spots.iter().enumerate().filter(is_wide).map(cost).sum()
    }

    /// A hub stands in the middle of the page.
    fn eccentricity(&self, spots: &[Spot]) -> f64 {
        let (columns, rows) = extent(spots);
        let away = |&hub: &NodeId| {
            let (dx, dy) = (middle(spots[hub].x) - middle(columns), middle(spots[hub].y) - middle(rows));
            // As many neighbours on each side, so that the links spread around it.
            let mut balance = (0, 0);
            for &(from, to) in self.links.iter().filter(|&&(from, to)| from == hub || to == hub) {
                let other = if from == hub { to } else { from };
                balance.0 += steps(spots[hub].x, spots[other].x).signum();
                balance.1 += steps(spots[hub].y, spots[other].y).signum();
            }
            30.0 * f64::from(dx.abs() + dy.abs()) + 12.0 * f64::from(balance.0.abs() + balance.1.abs())
        };
        self.hubs.iter().map(away).sum()
    }

    /// The main path goes down or across the page, never up.
    fn climbs(&self, spots: &[Spot]) -> f64 {
        let goes_up = |&&link: &&usize| {
            let (from, to) = self.links[link];
            steps(spots[from].y, spots[to].y) < 0
        };
        self.profile.climb * self.spine.iter().filter(goes_up).count() as f64
    }

    /// A numbered step comes after the previous one, whether the page is read by rows or by columns.
    fn reversed_steps(&self, spots: &[Spot]) -> f64 {
        let cost = |&(before, after): &(NodeId, NodeId)| {
            let across = steps(spots[before].x, spots[after].x);
            let down = steps(spots[before].y, spots[after].y);
            match (across.min(down) < 0, across.max(down) > 0) {
                (false, _) => 0.0,
                (true, true) => ASIDE_IN_ORDER,
                (true, false) => BACK_IN_ORDER,
            }
        };
        self.in_order.iter().map(cost).sum()
    }

    /// An end that several branches reach stands after all of them, down or across the page: in the middle, or in line with
    /// the main path.
    fn misplaced_ends(&self, spots: &[Spot]) -> f64 {
        type Line = fn(&Spot) -> (i32, i32);
        let cost = |(end, before): &(NodeId, Vec<NodeId>)| {
            let toward = |along: Line, across: Line| {
                let early = before.iter().filter(|&&node| steps(along(&spots[node]), along(&spots[*end])) <= 0).count();
                let middles = before.iter().map(|&node| middle(across(&spots[node])));
                let (low, high) = middles.fold((i32::MAX, i32::MIN), |(low, high), at| (low.min(at), high.max(at)));
                let place = 2 * middle(across(&spots[*end]));
                let away = |axis: i32| f64::from((place - axis).abs()) / 2.0;
                let main = self.spine.last().map(|&link| self.links[link]).filter(|link| link.1 == *end);
                let off_path = main.map_or(f64::INFINITY, |(from, _)| away(2 * middle(across(&spots[from]))));
                EARLY * early as f64 + OFF_CENTER * away(low + high).min(off_path)
            };
            toward(|spot| spot.y, |spot| spot.x).min(toward(|spot| spot.x, |spot| spot.y))
        };
        self.shared_ends.iter().map(cost).sum()
    }

    /// The way through a disc of a group is in line with what is outside, without turning back. What only looks like its
    /// next step, because the arrow into the disc points at it, costs as much as turning back.
    fn misreadings(&self, spots: &[Spot]) -> f64 {
        let step = |link: usize| {
            let (from, to) = self.links[link];
            [steps(spots[from].x, spots[to].x).signum(), steps(spots[from].y, spots[to].y).signum()]
        };
        let misread = |&(before, after): &(usize, usize)| {
            let [into, out] = [before, after].map(step);
            let is_start = self.diagram.nodes[self.links[after].0].role == Role::Start;
            let turns_back = (0..2).any(|axis| into[axis] * out[axis] < 0);
            let is_askew = |step: [i32; 2]| step[0] != 0 && step[1] != 0;
            let is_rival =
                |&link: &usize| link != after && self.links[link].0 == self.links[after].0 && step(link) == into;
            // The arrow at the edge of the group points at the disc, not at an element in front of it.
            let (from, to) = self.links[if is_start { before } else { after }];
            let is_hidden = (0..spots.len())
                .any(|node| node != from && node != to && spots[node].is_between(spots[from], spots[to]));
            let rivals = (0..self.links.len()).filter(is_rival).count();
            let misleading = usize::from(turns_back) + usize::from(is_hidden) + rivals;
            // Another way in leads to the same disc, and not to the element that its arrow would point at.
            let disc = self.links[after].0;
            let group = self.diagram.nodes[disc].parent.expect("a passage goes through the disc of a group");
            let faces = |from: NodeId, node: NodeId| {
                let aligned = steps(spots[from].x, spots[node].x) == 0 || steps(spots[from].y, spots[node].y) == 0;
                node != disc && aligned && self.diagram.group_contains(group, node)
            };
            let strays = (0..self.links.len())
                .filter(|&link| {
                    is_start && link != before && self.links[link].1 == disc && {
                        let [x, y] = step(link);
                        x != 0 && y != 0 && (0..spots.len()).any(|node| faces(self.links[link].0, node))
                    }
                })
                .count();
            // The arrow of the disc itself is the shortest one, and has no reason to turn.
            let own = if is_start { out } else { into };
            2 * (misleading + usize::from(is_askew(own))) + strays + usize::from(is_askew(into) || is_askew(out))
        };
        MISREAD * self.passages.iter().map(misread).sum::<usize>() as f64
    }

    /// The main path is a straight line, as far as possible.
    fn spine(&self, spots: &[Spot]) -> f64 {
        let is_straight = |&&link: &&usize| {
            let (from, to) = self.links[link];
            steps(spots[from].y, spots[to].y) == 0
        };
        self.profile.spine * (self.spine.len() - self.spine.iter().filter(is_straight).count()) as f64
    }

    /// Two groups that play the same part have the same composition, and are lined up.
    fn unlike_groups(&self, spots: &[Spot]) -> f64 {
        let cost = |(a, b): &(Vec<NodeId>, Vec<NodeId>)| {
            let shift = |i: usize| {
                let (a, b) = (spots[a[i]], spots[b[i]]);
                (b.x.0 - a.x.0, b.y.0 - a.y.0)
            };
            let first = shift(0);
            let moved = (1..a.len()).filter(|&i| shift(i) != first).count();
            30.0 * moved as f64 + if first.0 != 0 && first.1 != 0 { 100.0 } else { 0.0 }
        };
        self.alike.iter().map(cost).sum()
    }

    /// Distance between each node and the middle of what it leads to, or of what leads to it.
    fn asymmetry(&self, spots: &[Spot]) -> f64 {
        // Sum of the rows of the neighbours after and before each element, and how many there are.
        let mut rows = vec![[(0, 0); 2]; spots.len()];
        for (&(from, to), backward) in self.links.iter().zip(&self.backward) {
            if !backward && steps(spots[from].x, spots[to].x) != 0 {
                for (side, this, other) in [(0, from, to), (1, to, from)] {
                    let (sum, count) = rows[this][side];
                    rows[this][side] = (sum + middle(spots[other].y), count + 1);
                }
            }
        }
        let off_center = |(spot, rows): (&Spot, &[(i32, i32); 2])| {
            let away = |&(sum, count): &(i32, i32)| {
                if count > 1 {
                    (f64::from(sum) / f64::from(count) - f64::from(middle(spot.y))).abs() / 2.0
                } else {
                    0.0
                }
            };
            rows.iter().map(away).sum::<f64>()
        };
        spots.iter().zip(&rows).map(off_center).sum()
    }

    /// Frames that hold strangers, overlap, or read as empty boxes.
    fn framing(&self, spots: &[Spot]) -> f64 {
        let around = |frame: &Frame| {
            let member = |&node: &NodeId| spots[node];
            frame.members.iter().map(member).reduce(Spot::union).expect("the parser refuses empty groups")
        };
        let covers: Vec<Spot> = self.frames.iter().map(around).collect();
        let mut entries = 0;
        let mut through = 0;
        for (frame, cover) in self.frames.iter().zip(&covers) {
            // The title is written above the only column, right where the link goes down.
            let enters = |&&above: &&NodeId| {
                let above = spots[above];
                above.y.1 < cover.y.0 && above.x.0 <= cover.x.0 && cover.x.0 <= above.x.1
            };
            if cover.x.0 == cover.x.1 {
                entries += frame.guests.iter().filter(enters).count();
            }
            // A link that goes through a frame seems to have something to do with it.
            let goes_through = |&&(from, to): &&(NodeId, NodeId)| {
                let (a, b) = joint(spots[from], spots[to]);
                let apart = |a: i32, b: i32, range: (i32, i32)| a.max(b) < 2 * range.0 || a.min(b) > 2 * range.1;
                if apart(a.0, b.0, cover.x) || apart(a.1, b.1, cover.y) {
                    return false;
                }
                let point = |(x, y): (i32, i32)| Point::new(f64::from(x), f64::from(y));
                let edges = |(low, high): (i32, i32)| (2.0 * f64::from(low) - 0.8, 2.0 * f64::from(high - low) + 1.6);
                let ((left, width), (top, height)) = (edges(cover.x), edges(cover.y));
                Rect::new(left, top, width, height).hit_by(point(a), point(b))
            };
            through += frame.foreign.iter().filter(goes_through).count();
        }
        let mut cost = self.profile.top_entry * entries as f64 + 10.0 * through as f64;
        for (frame, cover) in self.frames.iter().zip(&covers) {
            let strangers = frame.outsiders.iter().filter(|&&node| cover.overlaps(spots[node])).count();
            let overlaps = frame.unrelated.iter().filter(|&&other| cover.overlaps(covers[other])).count();
            cost += 90.0 * (strangers + overlaps) as f64;
            cost += 15.0 * f64::from(holes(&frame.direct, *cover, spots));
            let members: i32 = frame.members.iter().map(|&node| spots[node].area()).sum();
            cost += 1.2 * f64::from(cover.area() - members);
            // Below this density a frame reads as an empty box.
            cost += 30.0 * (0.55 - f64::from(members) / f64::from(cover.area())).max(0.0);
        }
        cost
    }

    /// A diagram is read on a screen or on a page: long strips are penalised.
    fn proportions(&self, spots: &[Spot]) -> f64 {
        let ((left, right), (top, bottom)) = extent(spots);
        let (columns, rows) = (f64::from(right - left + 1), f64::from(bottom - top + 1));
        let ratio = (columns * 320.0 + 96.0) / (rows * 224.0 + 176.0);
        let covered: i32 = spots.iter().map(|s| (s.x.1 - s.x.0 + 1) * (s.y.1 - s.y.0 + 1)).sum();
        1.6 * (columns * rows - f64::from(covered)) + 30.0 * excess(ratio, self.profile.ratio)
    }
}

/// A wide diagram ends up with small texts on a page: the same rule as the final score, on usual columns.
fn width_cost(spots: &[Spot]) -> f64 {
    const COLUMN: f64 = 320.0;
    let ((left, right), _) = extent(spots);
    super::width_cost(COLUMN * f64::from(right - left + 1))
}

/// How far a ratio is out of the accepted range, on a logarithmic scale.
pub fn excess(ratio: f64, (low, high): (f64, f64)) -> f64 {
    (low / ratio).ln().max((ratio / high).ln()).max(0.0)
}

/// First and last column, first and last row.
fn extent(spots: &[Spot]) -> ((i32, i32), (i32, i32)) {
    let start = ((i32::MAX, i32::MIN), (i32::MAX, i32::MIN));
    spots
        .iter()
        .fold(start, |(x, y), spot| ((x.0.min(spot.x.0), x.1.max(spot.x.1)), (y.0.min(spot.y.0), y.1.max(spot.y.1))))
}

/// Exchanges a row or a column with the next one, unless this would tear a node apart.
fn exchange(spots: &mut [Spot], first: i32, count: i32, axis: fn(&mut Spot) -> &mut (i32, i32)) {
    let torn = |range: (i32, i32)| range.0 != range.1 && (range.0 == first + 1 || range.1 == first);
    if first + 1 >= count || spots.iter_mut().any(|spot| torn(*axis(spot))) {
        return;
    }
    for spot in spots {
        let range = axis(spot);
        if range.0 == range.1 && (range.0 == first || range.0 == first + 1) {
            let other = 2 * first + 1 - range.0;
            *range = (other, other);
        }
    }
}

/// The step of the flow each node belongs to.
pub fn layers(count: usize, links: &[(NodeId, NodeId)], backward: &[bool]) -> Vec<i32> {
    let mut layer = vec![0; count];
    for _ in 0..count {
        for (&(from, to), &backward) in links.iter().zip(backward) {
            if !backward && from != to {
                layer[to] = layer[to].max(layer[from] + 1);
            }
        }
    }
    layer
}

/// The links of the main path of a diagram.
pub fn main_path(diagram: &Diagram) -> Vec<usize> {
    let links = node_links(diagram);
    spine(diagram, &links, &backward_links(diagram.nodes.len(), &links))
}

/// The way in through the initial disc of each group, and the way out through its final one: the links before and after
/// the disc. With several ways, the one of the main path counts, or else the first one that goes forward.
pub fn passages(diagram: &Diagram) -> Vec<(usize, usize)> {
    let links = node_links(diagram);
    let backward = backward_links(diagram.nodes.len(), &links);
    let spine = spine(diagram, &links, &backward);
    let is_inner = |&node: &NodeId| diagram.nodes[node].role.is_disc() && diagram.nodes[node].parent.is_some();
    let first = |is_there: &dyn Fn((NodeId, NodeId)) -> bool| {
        (0..links.len())
            .filter(|&link| is_there(links[link]))
            .min_by_key(|&link| (!spine.contains(&link), backward[link], link))
    };
    let around = |disc| Some((first(&|(_, to)| to == disc)?, first(&|(from, _)| from == disc)?));
    (0..diagram.nodes.len()).filter(is_inner).filter_map(around).collect()
}

/// The longest path that follows the flow, the first declared one when several are as long. A life goes to its end.
fn spine(diagram: &Diagram, links: &[(NodeId, NodeId)], backward: &[bool]) -> Vec<usize> {
    let count = diagram.nodes.len();
    let layer = layers(count, links, backward);
    let is_end = |n: NodeId| diagram.nodes[n].role == Role::End && diagram.nodes[n].parent.is_none();
    let mut node = (0..count).rev().max_by_key(|&n| (is_end(n), layer[n])).unwrap_or(0);
    let mut path = Vec::new();
    while let Some(link) = (0..links.len()).find(|&l| {
        let (from, to) = links[l];
        to == node && !backward[l] && layer[from] + 1 == layer[to]
    }) {
        path.push(link);
        node = links[link].0;
    }
    path.reverse();
    path
}

/// Pairs of sibling groups of the same kind that hold the same elements.
/// Elements linked to most of the others.
pub fn hubs(diagram: &Diagram) -> Vec<NodeId> {
    if diagram.kind.traits.is_single_path {
        return Vec::new();
    }
    let links = node_links(diagram);
    let count = diagram.nodes.len();
    // The branches of a trunk are a single line.
    let links: Vec<_> = links.into_iter().zip(diagram.edges()).filter(|(_, edge)| !is_branch(diagram, edge)).collect();
    let degree = |node: NodeId| links.iter().filter(|((from, to), _)| *from == node || *to == node).count();
    (0..count).filter(|&node| degree(node) > HUB as usize && degree(node) * 3 > 2 * count).collect()
}

fn members(diagram: &Diagram, group: GroupId) -> Vec<NodeId> {
    (0..diagram.nodes.len()).filter(|&node| diagram.group_contains(group, node)).collect()
}

pub fn alike_groups(diagram: &Diagram) -> Vec<(GroupId, GroupId)> {
    let groups = &diagram.groups;
    let pairs = (0..groups.len()).flat_map(|a| (a + 1..groups.len()).map(move |b| (a, b)));
    pairs
        .filter(|&(a, b)| groups[a].parent == groups[b].parent && groups[a].frame == groups[b].frame)
        .filter(|&(a, b)| {
            let (a, b) = (members(diagram, a), members(diagram, b));
            let same = |(a, b): (&NodeId, &NodeId)| diagram.nodes[*a].icon == diagram.nodes[*b].icon;
            a.len() == b.len() && a.iter().zip(&b).all(same)
        })
        .collect()
}

/// Each element that the links reach for the first time, after the one they leave and after the last one reached so.
fn in_order(links: &[(NodeId, NodeId)]) -> Vec<(NodeId, NodeId)> {
    let mut known = BTreeSet::new();
    let mut pairs = BTreeSet::new();
    let mut last = None;
    for &(from, to) in links {
        known.insert(from);
        if known.insert(to) {
            pairs.extend([(from, to), (last.unwrap_or(from), to)]);
            last = Some(to);
        }
    }
    pairs.into_iter().collect()
}

/// The place of an end after several elements: in the middle of them, between two cells when it falls there.
fn after(before: impl Iterator<Item = Spot>, flow: Flow) -> Spot {
    let turned = |spot: Spot| if flow == Flow::Downward { spot.turned() } else { spot };
    let bounds = before.map(turned).fold((i32::MIN, i32::MAX, i32::MIN), |(last, low, high), spot| {
        let at = middle(spot.y);
        (last.max(spot.x.1), low.min(at), high.max(at))
    });
    let (last, low, high) = bounds;
    let doubled = (low + high).div_euclid(2);
    turned(Spot { x: (last + 1, last + 1), y: (doubled.div_euclid(2), (doubled + 1).div_euclid(2)) })
}

/// The last events and the final discs that several elements lead to, with these elements.
fn shared_ends(diagram: &Diagram, links: &[(NodeId, NodeId)]) -> Vec<(NodeId, Vec<NodeId>)> {
    let is_end = |node: &NodeId| diagram.nodes[*node].role.is_terminal() && diagram.is_final(*node);
    let before = |end: NodeId| {
        let before: BTreeSet<NodeId> = links.iter().filter(|link| link.1 == end).map(|link| link.0).collect();
        (end, before.into_iter().collect::<Vec<_>>())
    };
    (0..diagram.nodes.len()).filter(is_end).map(before).filter(|(_, before)| before.len() > 1).collect()
}

/// Links from an element to what it alone uses.
pub fn resources(links: &[(NodeId, NodeId)]) -> Vec<(NodeId, NodeId)> {
    let is_only_used =
        |&(_, node): &(NodeId, NodeId)| links.iter().filter(|&&(a, b)| a == node || b == node).count() == 1;
    let own: Vec<_> = links.iter().copied().filter(is_only_used).collect();
    // The many neighbours of a hub cannot all be in line with it.
    let is_shared_out = |&&(owner, _): &&(NodeId, NodeId)| own.iter().filter(|link| link.0 == owner).count() <= 2;
    own.iter().filter(is_shared_out).copied().collect()
}

/// Whether each link goes to an element that only leads back to earlier ones.
pub fn returning(links: &[(NodeId, NodeId)], backward: &[bool]) -> Vec<bool> {
    let leads_back = |link: usize| {
        let mut next = (0..links.len()).filter(|&other| links[other].0 == links[link].1).peekable();
        next.peek().is_some() && next.all(|other| backward[other])
    };
    (0..links.len()).map(|link| !backward[link] && leads_back(link)).collect()
}

fn loops(links: &[(NodeId, NodeId)], backward: &[bool], returning: &[bool]) -> Vec<(usize, usize)> {
    let onwards = (0..links.len()).filter(|&link| !backward[link]);
    let pairs = onwards.clone().flat_map(|a| onwards.clone().map(move |b| (a, b)));
    pairs.filter(|&(a, b)| links[a].0 == links[b].0 && returning[a] && !returning[b]).collect()
}

fn ranks(diagram: &Diagram, links: &[(NodeId, NodeId)]) -> Vec<Vec<NodeId>> {
    let mut ranks: BTreeMap<(NodeId, GroupId), BTreeSet<NodeId>> = BTreeMap::new();
    for &(from, to) in links {
        if let Some(group) = diagram.nodes[to].parent.filter(|&group| !diagram.group_contains(group, from)) {
            ranks.entry((from, group)).or_default().insert(to);
        }
    }
    // Elements that lead further belong to their own chains first.
    let is_last = |node: &&NodeId| links.iter().all(|(from, _)| from != *node);
    let are_last = |rank: &BTreeSet<NodeId>| 2 * rank.iter().filter(is_last).count() > rank.len();
    ranks.into_values().filter(|rank| rank.len() > 2 && are_last(rank)).map(|rank| rank.into_iter().collect()).collect()
}

/// Elements of the same group that come after the same ones and lead to the same ones.
pub fn parallels(diagram: &Diagram, links: &[(NodeId, NodeId)]) -> Vec<(NodeId, NodeId)> {
    if diagram.kind.traits.is_single_path {
        return Vec::new();
    }
    let count = diagram.nodes.len();
    let together = |&(a, b): &(NodeId, NodeId)| diagram.nodes[a].parent == diagram.nodes[b].parent;
    let ends = |node: NodeId| {
        let before: BTreeSet<NodeId> = links.iter().filter(|link| link.1 == node).map(|link| link.0).collect();
        let after: BTreeSet<NodeId> = links.iter().filter(|link| link.0 == node).map(|link| link.1).collect();
        (before, after)
    };
    let ends: Vec<_> = (0..count).map(ends).collect();
    let pairs = (0..count).flat_map(|a| (a + 1..count).map(move |b| (a, b)));
    let pairs = pairs.filter(together);
    pairs.filter(|&(a, b)| ends[a] == ends[b] && !ends[a].0.is_empty() && !ends[a].1.is_empty()).collect()
}

fn twins(diagram: &Diagram, links: &[(NodeId, NodeId)]) -> Vec<(usize, usize)> {
    let edges: Vec<_> = diagram.edges().collect();
    let alike = |a: usize, b: usize| {
        links[a].0 == links[b].0
            && links[a].1 != links[b].1
            && edges[a].dashed == edges[b].dashed
            && edges[a].label.is_none()
            && edges[b].label.is_none()
            && diagram.nodes[links[a].1].role == diagram.nodes[links[b].1].role
    };
    // Only three links or fewer can all stand around the same axis.
    let is_fan = |a: usize| (0..links.len()).filter(|&b| alike(a, b)).count() > 2;
    let pairs = (0..links.len()).flat_map(|a| (a + 1..links.len()).map(move |b| (a, b)));
    pairs.filter(|&(a, b)| alike(a, b) && !is_fan(a)).collect()
}

/// The cells that hold an element.
/// The ends of every link in half cells, one list per coordinate.
struct Joints {
    from_x: Vec<i16>,
    from_y: Vec<i16>,
    to_x: Vec<i16>,
    to_y: Vec<i16>,
}

impl Joints {
    fn new(links: &[(NodeId, NodeId)], spots: &[Spot]) -> Self {
        let list = || Vec::with_capacity(links.len());
        let mut joints = Self { from_x: list(), from_y: list(), to_x: list(), to_y: list() };
        for &(from, to) in links {
            let (a, b) = joint(spots[from], spots[to]);
            joints.from_x.push(a.0 as i16);
            joints.from_y.push(a.1 as i16);
            joints.to_x.push(b.0 as i16);
            joints.to_y.push(b.1 as i16);
        }
        joints
    }

    fn of(&self, link: usize) -> ((i32, i32), (i32, i32)) {
        let point = |x: &[i16], y: &[i16]| (i32::from(x[link]), i32::from(y[link]));
        (point(&self.from_x, &self.from_y), point(&self.to_x, &self.to_y))
    }
}

/// What never changes about a group while its elements move.
struct Frame {
    members: Vec<NodeId>,
    /// Members that are not in a subgroup.
    direct: Vec<NodeId>,
    outsiders: Vec<NodeId>,
    /// Groups declared after this one, and not inside it.
    unrelated: Vec<GroupId>,
    /// Elements outside, once for each link with a member.
    guests: Vec<NodeId>,
    /// Links between two elements outside.
    foreign: Vec<(NodeId, NodeId)>,
}

impl Frame {
    fn new(diagram: &Diagram, links: &[(NodeId, NodeId)], group: GroupId) -> Self {
        let holds = |node: NodeId| diagram.group_contains(group, node);
        let (members, outsiders): (Vec<_>, Vec<_>) = (0..diagram.nodes.len()).partition(|&node| holds(node));
        let guest = |&(from, to): &(NodeId, NodeId)| match (holds(from), holds(to)) {
            (true, false) => Some(to),
            (false, true) => Some(from),
            _ => None,
        };
        let is_nested = |other: GroupId| diagram.ancestors(Some(other)).any(|ancestor| ancestor == group);
        Self {
            direct: members.iter().copied().filter(|&node| diagram.nodes[node].parent == Some(group)).collect(),
            members,
            outsiders,
            unrelated: (group + 1..diagram.groups.len()).filter(|&other| !is_nested(other)).collect(),
            guests: links.iter().filter_map(guest).collect(),
            foreign: links.iter().copied().filter(|&(from, to)| !holds(from) && !holds(to)).collect(),
        }
    }
}

/// Free cells between two elements of the same row or column of a frame.
fn holes(nodes: &[NodeId], cover: Spot, spots: &[Spot]) -> i32 {
    let gaps = |lines: (i32, i32), across: fn(Spot) -> (i32, i32), along: fn(Spot) -> (i32, i32)| {
        let gap = |line: i32| {
            let on_line =
                nodes.iter().map(|&node| spots[node]).filter(|&spot| across(spot).0 <= line && line <= across(spot).1);
            let (first, last, filled) =
                on_line.map(along).fold((i32::MAX, i32::MIN, 0), |(first, last, filled), range| {
                    (first.min(range.0), last.max(range.1), filled + range.1 - range.0 + 1)
                });
            if filled == 0 { 0 } else { last - first + 1 - filled }
        };
        (lines.0..=lines.1).map(gap).sum::<i32>()
    };
    gaps(cover.y, |spot| spot.y, |spot| spot.x) + gaps(cover.x, |spot| spot.x, |spot| spot.y)
}

struct Occupancy {
    left: i32,
    top: i32,
    width: usize,
    /// The element on each cell, or `FREE`.
    cells: Vec<u16>,
}

const FREE: u16 = u16::MAX;

impl Occupancy {
    fn new(spots: &[Spot]) -> Self {
        let ((left, right), (top, bottom)) = extent(spots);
        let width = (right - left + 1) as usize;
        let mut cells = vec![FREE; width * (bottom - top + 1) as usize];
        for (node, spot) in spots.iter().enumerate() {
            for y in spot.y.0..=spot.y.1 {
                let row = (y - top) as usize * width;
                cells[row + (spot.x.0 - left) as usize..=row + (spot.x.1 - left) as usize].fill(node as u16);
            }
        }
        Self { left, top, width, cells }
    }

    fn at(&self, x: i32, y: i32) -> Option<NodeId> {
        let (column, row) = (usize::try_from(x - self.left).ok()?, usize::try_from(y - self.top).ok()?);
        let node = *self.cells.get(row * self.width + column).filter(|_| column < self.width)?;
        (node != FREE).then_some(usize::from(node))
    }

    /// Rows and columns of three cells or more that are less than 40 % full.
    fn sparse_lines(&self) -> usize {
        let height = self.cells.len() / self.width;
        let is_sparse = |filled: usize, length: usize| length >= 3 && filled > 0 && 5 * filled < 2 * length;
        let count = |line: &mut dyn Iterator<Item = &u16>| line.filter(|&&node| node != FREE).count();
        let rows = self.cells.chunks(self.width).filter(|row| is_sparse(count(&mut row.iter()), self.width));
        let column = |x: &usize| is_sparse(count(&mut self.cells.iter().skip(*x).step_by(self.width)), height);
        rows.count() + (0..self.width).filter(column).count()
    }

    /// Share of an area, or of the whole page, that its largest rectangle without any element takes.
    fn void_within(&self, area: Option<Spot>) -> f64 {
        let (columns, rows) = area.map_or((0..=self.width - 1, 0..=self.cells.len() / self.width - 1), |area| {
            let range = |(first, last): (i32, i32), origin: i32| (first - origin) as usize..=(last - origin) as usize;
            (range(area.x, self.left), range(area.y, self.top))
        });
        let size = columns.clone().count() * rows.clone().count();
        // For each row, how many free cells stand above each column, that one included.
        let mut heights = vec![0; columns.clone().count()];
        let mut largest = 0;
        for row in rows.map(|row| &self.cells[row * self.width..][columns.clone()]) {
            for (height, &node) in heights.iter_mut().zip(row) {
                *height = if node == FREE { *height + 1 } else { 0 };
            }
            for start in 0..heights.len() {
                let mut lowest = usize::MAX;
                for (width, &height) in heights[start..].iter().enumerate().take_while(|(_, height)| **height > 0) {
                    lowest = lowest.min(height);
                    largest = largest.max(lowest * (width + 1));
                }
            }
        }
        largest as f64 / size as f64
    }

    /// Squares of two by two cells without any element.
    fn empty_blocks(&self) -> usize {
        let pairs = self.cells.chunks(self.width).zip(self.cells.chunks(self.width).skip(1));
        let empty = |(a, b): (&[u16], &[u16])| {
            a.windows(2).zip(b.windows(2)).filter(|(a, b)| [a[0], a[1], b[0], b[1]] == [FREE; 4]).count()
        };
        pairs.map(empty).sum()
    }
}

/// Drops the empty rows and columns, and starts at the origin.
fn normalized(spots: &[Spot]) -> Vec<Spot> {
    let compact = |axis: fn(&Spot) -> (i32, i32)| {
        let mut used: Vec<i32> = spots.iter().flat_map(|spot| axis(spot).0..=axis(spot).1).collect();
        used.sort_unstable();
        used.dedup();
        used
    };
    let (columns, rows) = (compact(|spot| spot.x), compact(|spot| spot.y));
    let index = |used: &[i32], value: i32| used.binary_search(&value).expect("value comes from the spots") as i32;
    let range = |used: &[i32], range: (i32, i32)| (index(used, range.0), index(used, range.1));
    spots.iter().map(|spot| Spot { x: range(&columns, spot.x), y: range(&rows, spot.y) }).collect()
}

fn are_disjoint(a: &(NodeId, NodeId), b: &(NodeId, NodeId)) -> bool {
    a.0 != b.0 && a.0 != b.1 && a.1 != b.0 && a.1 != b.1
}

fn neighbours_of(node: NodeId, links: &[(NodeId, NodeId)]) -> Vec<NodeId> {
    let other = |&(a, b): &(NodeId, NodeId)| if a == node { Some(b) } else { (b == node).then_some(a) };
    links.iter().filter_map(other).filter(|&other| other != node).collect()
}

/// Marks the links that close a cycle. A cycle starts where the author does: at its first declared element.
pub fn backward_links(count: usize, links: &[(NodeId, NodeId)]) -> Vec<bool> {
    #[derive(Clone, Copy, PartialEq)]
    enum State {
        New,
        Open,
        Done,
    }
    fn visit(node: NodeId, links: &[(NodeId, NodeId)], state: &mut [State], backward: &mut [bool]) {
        state[node] = State::Open;
        for (index, &(from, to)) in links.iter().enumerate() {
            if from == node {
                match state[to] {
                    State::New => visit(to, links, state, backward),
                    State::Open => backward[index] = true,
                    State::Done => {}
                }
            }
        }
        state[node] = State::Done;
    }
    let mut state = vec![State::New; count];
    let mut backward = vec![false; links.len()];
    for node in 0..count {
        if state[node] == State::New {
            visit(node, links, &mut state, &mut backward);
        }
    }
    backward
}
