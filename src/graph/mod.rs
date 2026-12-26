//! Graphs: generate compositions, draw each one, keep the best, relax its links.

mod audit;
mod bands;
mod ends;
mod families;
mod labels;
mod lanes;
mod layout;
mod place;
mod profile;
mod relax;
mod render;
mod route;
mod tracks;
mod trunks;

pub use ends::Ends;
pub use families::Families;
use families::Kinship;
pub use labels::outline;
pub use lanes::{flow as lane_flow, phases_are_mixed};
pub use layout::{Frames, Needs};
pub use place::{Random, alike_groups};
pub use profile::{Flow, Numbered, Profile, Traits};
pub use render::{FRAME_ICON, render};
pub use trunks::{Hierarchy, Trunks};

use std::collections::{HashMap, HashSet};
use std::sync::Mutex;

use crate::diagnostic::{Diagnostic, Result};
use crate::geometry::{Point, Rect, Side, Size, corner_radii, rounded};
use crate::loops::{self, Loop, Surroundings};
use crate::model::{Cells, Diagram, Edge, Endpoint, GroupId, LinkStyle, NodeId};
use crate::pool;
use crate::svg::END_RUN;
use crate::table::{SYMBOL, SYMBOL_INK};
use layout::{Dimensioner, Layout, Slack};
use route::Route;
use tracks::{Track, TrackGrid};

/// Rounds of growth before a composition is given up.
const GROWTH_ROUNDS: usize = 60;
/// The first of these rounds, where every label also stays away from the other links.
const STRICT_ROUNDS: usize = 16;
/// Local search on finished drafts: rounds, drafts explored in each round, neighbours of each one.
const REFINING_ROUNDS: usize = 24;
/// Rounds without any progress before the search stops.
const PATIENCE: usize = 4;
const EXPLORING_ROUNDS: usize = 4;
const REFINED: usize = 32;
/// Leads followed at first: one for each restart.
const LEADS: usize = 32;
const NEIGHBOURS: usize = 64;
const KEPT: usize = 128;
/// A draft this far behind the best one is dropped before its labels are placed.
const HOPELESS: f64 = 60.0;
const CROSSING: f64 = 90.0;
/// Ways to route the links of a swimlane that are drawn to the end.
const WAYS: usize = 3;
const FINISHED_TOGETHER: usize = 4;
const BEND_RADIUS: f64 = 32.0;
const TITLE_CLEARANCE: f64 = 10.0;
/// A link over the title of a group: the audit refuses it unless relaxing the link frees the title.
const BLOCKED_TITLE: f64 = 300.0;
/// A link that goes through a group it has nothing to do with.
const INTRUSION: f64 = 30.0;
/// A link that leaves the group of both its ends, and comes back.
const EXCURSION: f64 = 60.0;
/// Room around a loop where no label of a link goes, on top of the usual one.
const LOOP_CLEARANCE: f64 = 7.0;
const WIDEST: f64 = 1440.0;
/// From there, on a page of 1200 pixels, a name falls under 12 pixels and a label under 10.
const UNREADABLE: f64 = 2400.0;
/// Past this length, the eye loses the other end of a link.
const FARTHEST: f64 = 1000.0;

/// A link ready to be drawn.
#[derive(Debug, Clone)]
pub enum Path {
    /// Corners to join with straight lines and rounded angles.
    Angular(Vec<Point>),
    /// The same, between two entities: straight along the symbols of its ends.
    Relation(Vec<Point>),
    /// Close points of a smooth curve.
    Curve(Vec<Point>),
}

impl Path {
    pub fn points(&self) -> &[Point] {
        match self {
            Path::Angular(points) | Path::Relation(points) | Path::Curve(points) => points,
        }
    }

    /// The line the reader sees, with its corners rounded.
    pub fn drawn(&self) -> Vec<Point> {
        match self {
            Path::Angular(corners) => rounded(corners, &corner_radii(corners, BEND_RADIUS, END_RUN)),
            Path::Relation(corners) => rounded(corners, &corner_radii(corners, BEND_RADIUS, SYMBOL)),
            Path::Curve(points) => points.clone(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Drawing {
    pub size: Size,
    pub nodes: Vec<Rect>,
    pub groups: Vec<Rect>,
    /// Where the title of each group is written.
    pub titles: Vec<Rect>,
    /// Room kept for the titles of the lanes.
    pub lane_header: Size,
    pub links: Vec<Path>,
    pub labels: Vec<Option<Rect>>,
    /// The transitions of the states to themselves.
    pub loops: Vec<Loop>,
    /// Where the cells of each phase start and end, along the process.
    pub phases: Vec<(f64, f64)>,
    /// Cell of each node, to report the composition that was chosen.
    pub cells: Vec<Cells>,
}

impl Drawing {
    /// The same drawing, with room for the labels and the links that run around it.
    fn enlarged(mut self) -> Self {
        let areas = self.labels.iter().flatten().copied().chain(self.loops.iter().flat_map(Loop::areas));
        let labels = areas.flat_map(|l| [Point::new(l.x, l.y), Point::new(l.right(), l.bottom())]);
        let points: Vec<Point> = self.links.iter().flat_map(Path::drawn).chain(labels).collect();
        let (mut low, mut high) = (Point::new(0.0, 0.0), Point::new(self.size.width, self.size.height));
        for point in points {
            low = Point::new(low.x.min(point.x.floor()), low.y.min(point.y.floor()));
            high = Point::new(high.x.max(point.x.ceil()), high.y.max(point.y.ceil()));
        }
        self.size = Size { width: high.x - low.x, height: high.y - low.y };
        self.translated(Point::new(-low.x, -low.y))
    }

    pub fn translated(self, by: Point) -> Self {
        let rect = |rect: Rect| rect.translate(by.x, by.y);
        let line = |points: Vec<Point>| points.into_iter().map(|p| Point::new(p.x + by.x, p.y + by.y)).collect();
        Self {
            nodes: self.nodes.into_iter().map(rect).collect(),
            groups: self.groups.into_iter().map(rect).collect(),
            titles: self.titles.into_iter().map(rect).collect(),
            labels: self.labels.into_iter().map(|label| label.map(rect)).collect(),
            loops: self
                .loops
                .into_iter()
                .map(|own| Loop { line: line(own.line), label: rect(own.label), ..own })
                .collect(),
            links: self
                .links
                .into_iter()
                .map(|path| match path {
                    Path::Angular(points) => Path::Angular(line(points)),
                    Path::Relation(points) => Path::Relation(line(points)),
                    Path::Curve(points) => Path::Curve(line(points)),
                })
                .collect(),
            ..self
        }
    }
}

/// A link with right angles.
fn angular(diagram: &Diagram, corners: Vec<Point>) -> Path {
    let Traits { symbol, trunk, .. } = diagram.kind.traits;
    if symbol > 0.0 || trunk.is_some() { Path::Relation(corners) } else { Path::Angular(corners) }
}

/// Finds compositions, from nothing or around one that looks good.
trait Search: Sync {
    fn compose(&self) -> Vec<place::Candidate>;
    fn neighbours(&self, origin: &place::Candidate, count: usize, seed: u64) -> Vec<place::Candidate>;
}

impl Search for place::Problem<'_> {
    fn compose(&self) -> Vec<place::Candidate> {
        place::compose(self)
    }

    fn neighbours(&self, origin: &place::Candidate, count: usize, seed: u64) -> Vec<place::Candidate> {
        place::neighbours(self, origin, count, seed)
    }
}

impl Search for lanes::Problem<'_> {
    fn compose(&self) -> Vec<place::Candidate> {
        self.compose()
    }

    fn neighbours(&self, origin: &place::Candidate, count: usize, seed: u64) -> Vec<place::Candidate> {
        // Fewer than for a graph: the lanes leave less to choose, and each one is routed in several ways.
        self.neighbours(origin, count / 2, seed)
    }
}

struct Draft {
    candidate: place::Candidate,
    grid: TrackGrid,
    routes: Vec<Route>,
    slack: Slack,
    layout: Layout,
    score: f64,
}

pub fn draw(diagram: &Diagram, needs: &Needs) -> Result<Drawing> {
    let search = |search: &dyn Search| {
        let mut drafts = drafts(diagram, needs, search.compose(), f64::INFINITY);
        refine(search, diagram, needs, &mut drafts);
        drafts
    };
    let mut drafts = match &diagram.grid {
        Some(cells) => drafts(diagram, needs, vec![place::Candidate::imposed(cells.clone())], f64::INFINITY),
        None if diagram.kind.traits.lanes => {
            // Each direction gets its best drawing before they are compared.
            let flows = [Flow::Rightward, Flow::Downward];
            let mut drafts: Vec<Draft> =
                flows.into_iter().flat_map(|flow| search(&lanes::Problem::new(diagram, flow))).collect();
            drafts.sort_by(|a, b| a.score.total_cmp(&b.score));
            drafts
        }
        None => search(&place::Problem::new(diagram)),
    };
    // The last steps can still refuse a composition: fall back on the next best one.
    let mut refusal = None;
    while !drafts.is_empty() {
        let batch: Vec<Draft> = drafts.drain(..drafts.len().min(FINISHED_TOGETHER)).collect();
        for drawing in in_parallel(batch, |draft| finish(diagram, needs, draft)) {
            match drawing {
                Ok(drawing) => return Ok(drawing),
                Err(error) => refusal = refusal.or(Some(error)),
            }
        }
    }
    Err(refusal.unwrap_or_else(|| {
        Diagnostic::new("no composition leaves enough room for every link and label")
            .help("shorten the labels, split the diagram in two, or place the elements yourself with `grid`")
    }))
}

/// Improves the best drafts by drawing their neighbours for real, until nothing gets better.
fn refine(search: &dyn Search, diagram: &Diagram, needs: &Needs, drafts: &mut Vec<Draft>) {
    let mut idle = 0;
    let mut seen: HashSet<Vec<Cells>> = drafts.iter().map(|draft| draft.candidate.cells.clone()).collect();
    for round in 0..REFINING_ROUNDS {
        let Some(best) = drafts.first().map(|draft| draft.score) else { return };
        // First follow several leads, then only the best drafts.
        let mut leads = HashSet::new();
        let spread = round < EXPLORING_ROUNDS;
        let origins = drafts.iter().filter(|draft| !spread || leads.insert(draft.candidate.lineage)).take(if spread {
            LEADS
        } else {
            REFINED
        });
        let origins: Vec<_> = origins.map(|draft| &draft.candidate).enumerate().collect();
        let around = |(i, origin)| search.neighbours(origin, NEIGHBOURS, (round * LEADS + i) as u64);
        let neighbours = in_parallel(origins, around)
            .into_iter()
            .flatten()
            .filter(|candidate| seen.insert(candidate.cells.clone()))
            .collect();
        drafts.extend(self::drafts(diagram, needs, neighbours, best + HOPELESS));
        drafts.sort_by(|a, b| a.score.total_cmp(&b.score));
        if !spread {
            drafts.truncate(KEPT);
        }
        idle = if drafts[0].score > best - 0.5 { idle + 1 } else { 0 };
        if !spread && idle >= PATIENCE {
            return;
        }
    }
}

/// Draws the candidates, best first.
fn drafts(diagram: &Diagram, needs: &Needs, candidates: Vec<place::Candidate>, limit: f64) -> Vec<Draft> {
    let drafts = in_parallel(candidates, |candidate| draft(diagram, needs, candidate, limit));
    let mut drafts: Vec<Draft> = drafts.into_iter().flatten().collect();
    drafts.sort_by(|a, b| a.score.total_cmp(&b.score));
    drafts
}

/// Runs `work` on every item with all the cores. Results keep the order of the items, so they do not
/// depend on timing.
fn in_parallel<T: Send, R: Send>(items: Vec<T>, work: impl Fn(T) -> R + Sync) -> Vec<R> {
    let workers = std::thread::available_parallelism().map_or(1, usize::from).min(items.len());
    let queue = Mutex::new(items.into_iter().enumerate());
    let next = || queue.lock().expect("taking an item does not panic").next();
    let run = || std::iter::from_fn(next).map(|(i, item)| (i, work(item))).collect::<Vec<_>>();
    let mut results: Vec<(usize, R)> = std::thread::scope(|scope| {
        let handles: Vec<_> = (0..workers).map(|_| scope.spawn(run)).collect();
        handles.into_iter().flat_map(|handle| handle.join().expect("drawing does not panic")).collect()
    });
    results.sort_by_key(|(i, _)| *i);
    results.into_iter().map(|(_, result)| result).collect()
}

/// Draws a candidate, unless its score is already past `limit`.
fn draft(diagram: &Diagram, needs: &Needs, candidate: place::Candidate, limit: f64) -> Option<Draft> {
    let grid = TrackGrid::new(diagram, &candidate.cells);
    let routes = route::route(diagram, &grid, route::Preference::default())?;
    if grid.flow.is_none() {
        return draft_routed(diagram, needs, &candidate, &grid, routes, limit);
    }
    // Little is left to choose in a swimlane but the way of its links, so several ways are compared.
    let sketch = |routes: &[Route]| {
        let layout = Dimensioner::new(diagram, &grid, needs, routes).layout(&Slack::new(&grid, routes.len()));
        // Its links are not sorted yet: most of the crossings can still go.
        let untangled = (CROSSING + lanes::CROSSING) * layout.crossings as f64;
        assess(diagram, needs, &candidate.cells, &layout, routes) + 0.5 * candidate.structure - untangled
    };
    if sketch(&routes) > limit + HOPELESS {
        return None;
    }
    let mut ways: Vec<_> =
        route::alternatives(diagram, &grid, routes).into_iter().map(|way| (sketch(&way), way)).collect();
    ways.sort_by(|a, b| a.0.total_cmp(&b.0));
    let promising = |way: &(f64, Vec<Route>)| way.0 <= limit + HOPELESS;
    let draft = |(_, routes)| draft_routed(diagram, needs, &candidate, &grid, routes, limit);
    let mut drafts: Vec<Draft> = ways.into_iter().take_while(promising).filter_map(draft).take(WAYS).collect();
    drafts.sort_by(|a, b| a.score.total_cmp(&b.score));
    drafts.into_iter().next()
}

/// Finishes a draft whose links are routed.
fn draft_routed(
    diagram: &Diagram,
    needs: &Needs,
    candidate: &place::Candidate,
    grid: &TrackGrid,
    routes: Vec<Route>,
    limit: f64,
) -> Option<Draft> {
    let mut slack = Slack::new(grid, routes.len());
    let mut dimensioner = Dimensioner::new(diagram, grid, needs, &routes);
    dimensioner.untangle(&slack);
    let score = |layout: &Layout| assess(diagram, needs, &candidate.cells, layout, &routes) + 0.5 * candidate.structure;
    // Making room for the labels is slow, and only makes a drawing larger.
    if score(&dimensioner.layout(&slack)) > limit {
        return None;
    }
    let (layout, loops) = grow(grid, needs, &dimensioner, &mut slack, |layout| {
        layout.links.iter().map(|link| angular(diagram, link.clone()).drawn()).collect()
    })?;
    let score = score(&layout) + 0.5 * loops.iter().map(|own| own.cost).sum::<f64>();
    Some(Draft { candidate: candidate.clone(), grid: grid.clone(), routes, slack, layout, score })
}

/// Cost of a finished drawing. Lower is better.
fn assess(diagram: &Diagram, needs: &Needs, cells: &[Cells], layout: &Layout, routes: &[Route]) -> f64 {
    let titles = place_titles(needs, layout, &layout.links);
    let moved =
        |(g, title): &(usize, &Rect)| title.x > layout.groups[*g].x + needs.frames.title(needs.group_heights[*g]).x;
    let displaced = titles.iter().enumerate().filter(|_| layout.flow.is_none()).filter(moved).count();
    let blocked = titles.iter().filter(|title| layout.links.iter().any(|link| title.hit_by_line(link))).count();
    geometry(layout, routes, &profile::Profile::of(diagram))
        + 45.0 * displaced as f64
        + BLOCKED_TITLE * blocked as f64
        + INTRUSION * intrusions(needs, layout) as f64
        + EXCURSION * excursions(diagram, layout) as f64
        + hugging(layout)
        + lanes::cost(diagram, layout, &needs.foreign_groups)
        + congestion(needs, layout)
        + 14.0 * bent_resources(diagram, routes) as f64
        + main_path_bends(diagram, routes)
        + widths(diagram, cells)
        + 20.0 * crowded_sides(diagram, needs, cells, routes) as f64
        + 6.0 * confusions(diagram, needs, layout) as f64
        + 16.0 * uneven_entries(diagram, cells, routes) as f64
}

/// Links that go through a group they have nothing to do with.
fn intrusions(needs: &Needs, layout: &Layout) -> usize {
    // The only way from a lane to another goes through the ones between them.
    if layout.flow.is_some() {
        return 0;
    }
    let through = |(line, foreign): (&Vec<Point>, &Vec<GroupId>)| {
        foreign.iter().filter(|&&group| layout.groups[group].hit_by_line(line)).count()
    };
    layout.links.iter().zip(&needs.foreign_groups).map(through).sum()
}

/// Links that leave a group that holds both of their ends.
fn excursions(diagram: &Diagram, layout: &Layout) -> usize {
    // Lanes have their own rule for the links that wander.
    if layout.flow.is_some() {
        return 0;
    }
    let holds = |group: GroupId, end: Endpoint| match end {
        Endpoint::Node(node) => diagram.group_contains(group, node),
        Endpoint::Group(other) => diagram.ancestors(Some(other)).skip(1).any(|ancestor| ancestor == group),
    };
    let leaves = |edge: &Edge, line: &[Point]| {
        let is_out = |frame: &Rect| line.iter().any(|&point| !frame.contains(point));
        (layout.groups.iter().enumerate())
            .any(|(group, frame)| holds(group, edge.from) && holds(group, edge.to) && is_out(frame))
    };
    diagram.edges().zip(&layout.links).filter(|(edge, line)| leaves(edge, line)).count()
}

/// Links that run along the side of a group for long enough to be taken for a second frame.
fn hugging(layout: &Layout) -> f64 {
    const CLOSE: f64 = 40.0;
    const TOGETHER: f64 = 160.0;
    if layout.flow.is_some() {
        return 0.0;
    }
    let cost = |run: &[Point], side: &[Point]| {
        let shared = |a: (f64, f64), b: (f64, f64)| a.0.max(a.1).min(b.0.max(b.1)) - a.0.min(a.1).max(b.0.min(b.1));
        let is_upright = |line: &[Point]| (line[0].x - line[1].x).abs() < 1.0;
        let along = match (is_upright(run), is_upright(side)) {
            (true, true) if (run[0].x - side[0].x).abs() < CLOSE => {
                shared((run[0].y, run[1].y), (side[0].y, side[1].y))
            }
            (false, false) if (run[0].y - side[0].y).abs() < CLOSE => {
                shared((run[0].x, run[1].x), (side[0].x, side[1].x))
            }
            _ => 0.0,
        };
        if along > TOGETHER { (4.0 + along / 40.0).min(18.0) } else { 0.0 }
    };
    let sides: Vec<[Point; 5]> = layout.groups.iter().map(|group| outline(*group)).collect();
    let runs = layout.links.iter().flat_map(|link| link.windows(2));
    runs.map(|run| sides.iter().flat_map(|sides| sides.windows(2)).map(|side| cost(run, side)).sum::<f64>()).sum()
}

/// For each link, the groups that hold this number of its ends.
pub fn groups_by_ends(diagram: &Diagram, count: usize) -> Vec<Vec<GroupId>> {
    let holds = |group: GroupId, end: Endpoint| match end {
        Endpoint::Node(node) => diagram.group_contains(group, node),
        Endpoint::Group(other) => diagram.ancestors(Some(other)).any(|ancestor| ancestor == group),
    };
    let held = |group: GroupId, edge: &Edge| [edge.from, edge.to].iter().filter(|&&end| holds(group, end)).count();
    let groups = |edge: &Edge| (0..diagram.groups.len()).filter(|&group| held(group, edge) == count).collect();
    diagram.edges().map(groups).collect()
}

/// Links past the third one on the same side of an element, for each cell it covers.
fn crowded_sides(diagram: &Diagram, needs: &Needs, cells: &[Cells], routes: &[Route]) -> usize {
    let mut sides: HashMap<(Endpoint, Side), usize> = HashMap::new();
    for (link, (edge, route)) in diagram.edges().zip(routes).enumerate() {
        *sides.entry((edge.from, route.exit())).or_default() += 1;
        // The branches of a trunk reach their element together.
        let is_counted = needs.trunks.of(link).is_none_or(|first| first == link);
        *sides.entry((edge.to, route.entry())).or_default() += usize::from(is_counted);
    }
    let room = |(end, side): &(Endpoint, Side)| match end {
        Endpoint::Node(_) if side.is_horizontal() => diagram.kind.traits.links_beside,
        Endpoint::Node(node) if !side.is_horizontal() => 3 * (cells[*node].right - cells[*node].left + 1),
        _ => 3,
    };
    sides.iter().map(|(side, links)| links.saturating_sub(room(side))).sum()
}

/// Links to elements that one element leads to, all of them on a line, that arrive on another side than the others: the
/// reader takes what looks alike for equivalent.
fn uneven_entries(diagram: &Diagram, cells: &[Cells], routes: &[Route]) -> usize {
    let mut branches: HashMap<Endpoint, Vec<(NodeId, Side)>> = HashMap::new();
    for (edge, route) in diagram.edges().zip(routes) {
        if let Endpoint::Node(node) = edge.to {
            branches.entry(edge.from).or_default().push((node, route.entry()));
        }
    }
    let is_line = |branches: &[(NodeId, Side)]| {
        let own = |place: fn(&Cells) -> usize| {
            branches.iter().all(|&(node, _)| place(&cells[node]) == place(&cells[branches[0].0]))
        };
        branches.len() > 2 && (own(|cells| cells.top) || own(|cells| cells.left))
    };
    let uneven = |branches: &Vec<(NodeId, Side)>| {
        let alike = |&(_, side): &(NodeId, Side)| branches.iter().filter(|other| other.1 == side).count();
        branches.len() - branches.iter().map(alike).max().unwrap_or(0)
    };
    branches.values().filter(|branches| is_line(branches)).map(uneven).sum()
}

/// Pairs of links that run side by side closely enough to be taken for one another.
fn congestion(needs: &Needs, layout: &Layout) -> f64 {
    const CLOSE: f64 = 40.0;
    const TOGETHER: f64 = 64.0;
    let runs = |link: &Vec<Point>| -> Vec<Rect> {
        let run = |ends: &[Point]| {
            let (a, b) = (ends[0], ends[1]);
            Rect::new(a.x.min(b.x), a.y.min(b.y), (a.x - b.x).abs(), (a.y - b.y).abs())
        };
        link.windows(2).map(run).collect()
    };
    let runs: Vec<Vec<Rect>> = layout.links.iter().map(runs).collect();
    let shared = |a: (f64, f64), b: (f64, f64)| (a.0 + a.1).min(b.0 + b.1) - a.0.max(b.0);
    // The longer two links stay close, the harder it is to follow one of them.
    let cost = |a: &Rect, b: &Rect| {
        let flat = a.height < 1.0 && b.height < 1.0 && (a.y - b.y).abs() < CLOSE;
        let upright = a.width < 1.0 && b.width < 1.0 && (a.x - b.x).abs() < CLOSE;
        let along = if flat { shared((a.x, a.width), (b.x, b.width)) } else { 0.0 };
        let along = if upright { along.max(shared((a.y, a.height), (b.y, b.height))) } else { along };
        if along > TOGETHER { (4.0 + along / 40.0).min(18.0) } else { 0.0 }
    };
    let pairs = (0..runs.len()).flat_map(|i| (i + 1..runs.len()).map(move |j| (i, j)));
    let pairs = pairs.filter(|&(i, j)| !needs.trunks.join(i, j)).map(|(i, j)| (&runs[i], &runs[j]));
    pairs.map(|(a, b)| a.iter().flat_map(|x| b.iter().map(move |y| (x, y))).map(|(x, y)| cost(x, y)).sum::<f64>()).sum()
}

/// Relatives that stand further from each other than from a stranger: the reader would group them wrongly.
fn confusions(diagram: &Diagram, needs: &Needs, layout: &Layout) -> usize {
    let apart = |a: usize, b: usize| {
        let (a, b) = (layout.nodes[a], layout.nodes[b]);
        let across = (a.x.max(b.x) - a.right().min(b.right())).max(0.0);
        across.hypot((a.y.max(b.y) - a.bottom().min(b.bottom())).max(0.0))
    };
    let together = |a: usize, b: usize| diagram.nodes[a].parent == diagram.nodes[b].parent;
    let misplaced = |&(a, b, _): &(usize, usize, f64)| {
        let distance = apart(a, b);
        let stranger = |n: usize| {
            together(a, n)
                && [(a, b), (b, a)].iter().any(|&(one, other)| {
                    let is_stranger = |x| needs.families.between(n, x) == Kinship::Stranger;
                    n != other && is_stranger(one) && is_stranger(other) && apart(one, n) < distance
                })
        };
        together(a, b) && (0..layout.nodes.len()).any(|n| n != a && n != b && stranger(n))
    };
    needs.families.relatives().iter().filter(|pair| misplaced(pair)).count()
}

/// Share of the cost that comes from the shape of the drawing alone.
fn geometry(layout: &Layout, routes: &[Route], profile: &profile::Profile) -> f64 {
    let Size { width, height } = layout.size;
    // Past two bends, a link weaves through the drawing.
    let bends = |route: &Route| profile.bend * route.bends() as f64 + 8.0 * route.bends().saturating_sub(2) as f64;
    let length: f64 = layout.links.iter().map(|link| crate::geometry::length(link)).sum();
    // The page adds its margins and its title.
    let ratio = (width + 96.0) / (height + 176.0);
    let stretch = place::excess(ratio, profile.ratio);
    CROSSING * layout.crossings as f64
        + routes.iter().map(bends).sum::<f64>()
        + length / 90.0
        + layout.links.iter().map(|link| detour(link) + remoteness(link)).sum::<f64>()
        + 110.0 * stretch
        + width_cost(width)
        + (width - UNREADABLE).max(0.0) / 2.0
        + (width * height).sqrt() / 10.0
}

/// A wide box takes room, and past two columns it weighs more than what it says, above all when it is highlighted.
fn widths(diagram: &Diagram, cells: &[Cells]) -> f64 {
    let profile = profile::Profile::of(diagram);
    let cost = |(node, cells): (&crate::model::Node, &Cells)| {
        let excess = if node.highlighted { 24.0 } else { 12.0 };
        let extra = cells.right - cells.left;
        profile.widening(node) * extra as f64 + excess * extra.saturating_sub(1) as f64
    };
    diagram.nodes.iter().zip(cells).map(cost).sum()
}

/// Links that turn on their way from an element to a resource of its own.
fn bent_resources(diagram: &Diagram, routes: &[Route]) -> usize {
    let links = families::node_links(diagram);
    let resources = place::resources(&links);
    links.iter().zip(routes).filter(|(link, route)| route.bends() > 0 && resources.contains(link)).count()
}

/// The eye follows the main path first, so its bends weigh more. Turning back on a disc is two of them.
fn main_path_bends(diagram: &Diagram, routes: &[Route]) -> f64 {
    let profile::Profile { turn, detour, .. } = profile::Profile::of(diagram);
    if turn == 0.0 && detour == 0.0 {
        return 0.0;
    }
    let path = place::main_path(diagram);
    let bends = || path.iter().map(|&link| routes[link].bends());
    let turns_back = |&&(before, after): &&(usize, usize)| routes[before].entry() == routes[after].exit();
    let reversals = place::passages(diagram).iter().filter(turns_back).count();
    let around: usize = bends().map(|bends| bends.saturating_sub(1)).sum();
    turn * (bends().sum::<usize>() + 2 * reversals) as f64 + detour * around as f64
}

fn remoteness(link: &[Point]) -> f64 {
    (crate::geometry::length(link) - FARTHEST).max(0.0) / 20.0
}

/// A link much longer than the distance it covers makes the reader go around the drawing.
fn detour(link: &[Point]) -> f64 {
    let (from, to) = (link[0], link[link.len() - 1]);
    let direct = (from.x - to.x).abs() + (from.y - to.y).abs();
    (crate::geometry::length(link) - 1.5 * direct - 200.0).max(0.0) / 20.0
}

/// Beyond some width the texts get too small once the diagram fits a page.
fn width_cost(width: f64) -> f64 {
    ((width - WIDEST).max(0.0) / 140.0).powi(2)
}

/// Lays the diagram out, giving more room to the labels that lack some until all of them fit.
fn grow(
    grid: &TrackGrid,
    needs: &Needs,
    dimensioner: &Dimensioner,
    slack: &mut Slack,
    draw_links: impl Fn(&Layout) -> Vec<Vec<Point>>,
) -> Option<(Layout, Vec<Loop>)> {
    let mut attempts = vec![0; needs.labels.len()];
    let start = slack.clone();
    for round in 0..GROWTH_ROUNDS {
        if round == STRICT_ROUNDS {
            // No room for that much clarity: accept a label close to another link.
            slack.clone_from(&start);
            attempts.fill(0);
        }
        let layout = dimensioner.layout(slack);
        let (links, strict) = (draw_links(&layout), round < STRICT_ROUNDS);
        let loops = match place_loops(needs, &layout, &links, strict) {
            Ok(loops) => loops,
            Err(stuck) => {
                for (node, side) in stuck {
                    let area = grid.nodes[node];
                    let (range, room) =
                        if side.is_horizontal() { (area.x, &mut slack.x) } else { (area.y, &mut slack.y) };
                    loops::make_room(room, (range.first, range.last), side);
                }
                continue;
            }
        };
        match place_labels(needs, &layout, &links, &loops, strict) {
            Ok(_) => return Some((layout, loops)),
            Err(stuck) => {
                for link in stuck {
                    let size = needs.labels[link].expect("only labelled links can be stuck");
                    make_room(grid, needs, &layout, slack, link, size, attempts[link]);
                    attempts[link] += 1;
                }
            }
        }
    }
    None
}

fn place_loops(
    needs: &Needs,
    layout: &Layout,
    links: &[Vec<Point>],
    strict: bool,
) -> std::result::Result<Vec<Loop>, Vec<(NodeId, Side)>> {
    let around = Surroundings {
        nodes: &layout.nodes,
        titles: &place_titles(needs, layout, links),
        frames: &layout.groups,
        links,
        bounds: Rect::new(0.0, 0.0, layout.size.width, layout.size.height),
    };
    loops::place_loops(&needs.loops, &around, strict)
}

fn place_labels(
    needs: &Needs,
    layout: &Layout,
    links: &[Vec<Point>],
    loops: &[Loop],
    strict: bool,
) -> std::result::Result<Vec<Option<Rect>>, Vec<usize>> {
    // The header of a lane is kept for its title, even where the title leaves room.
    let titles = match layout.flow {
        Some(flow) => layout.groups.iter().map(|lane| pool::header(*lane, needs.lane_header, flow)).collect(),
        None => place_titles(needs, layout, links),
    };
    let mut symbols: Vec<Rect> =
        if needs.symbol > 0.0 { links.iter().flat_map(|link| symbols(link)).collect() } else { Vec::new() };
    symbols.extend(links.iter().enumerate().flat_map(|(link, line)| needs.ends.areas(link, line)));
    symbols.extend(loops.iter().flat_map(Loop::areas).map(|area| area.inflate(LOOP_CLEARANCE)));
    let obstacles = labels::Obstacles {
        labels: &loops.iter().map(|own| own.label).collect::<Vec<_>>(),
        symbols: &symbols,
        bare_signs: &needs.bare_signs,
        nodes: &layout.nodes,
        titles: &titles,
        frames: &layout.groups,
        foreign: &needs.foreign_groups,
        entered: &needs.entered_groups,
        bounds: Rect::new(0.0, 0.0, layout.size.width, layout.size.height),
        between_labels: needs.between_labels,
    };
    labels::place(links, [&needs.labels, &needs.narrow_labels], &needs.conditions, &obstacles, strict)
}

/// Where the symbols at both ends of a relation are drawn.
fn symbols(link: &[Point]) -> [Rect; 2] {
    let (along, across) = SYMBOL_INK;
    let last = link.len() - 1;
    [(link[0], link[1]), (link[last], link[last - 1])].map(|(tip, before)| {
        let center = tip.lerp(before, along / 2.0 / tip.distance(before).max(1.0));
        let is_flat = (tip.y - before.y).abs() < (tip.x - before.x).abs();
        let (width, height) = if is_flat { (along, across) } else { (across, along) };
        Rect::centered(center, width, height)
    })
}

/// Writes each group title at the left of its strip, or at the first place no link goes through.
fn place_titles(needs: &Needs, layout: &Layout, links: &[Vec<Point>]) -> Vec<Rect> {
    let place = |(g, group): (usize, &Rect)| {
        if let Some(flow) = layout.flow {
            let elements = layout.nodes.iter().filter(|node| group.contains(node.center()));
            let content = elements.copied().reduce(Rect::union).unwrap_or(*group);
            return pool::place_title(
                pool::header(*group, needs.lane_header, flow),
                content,
                needs.group_titles[g],
                flow,
            );
        }
        let (start, title) = (needs.frames.title(needs.group_heights[g]), needs.group_titles[g]);
        let left = Rect::new(group.x + start.x, group.y + start.y, title.width, title.height);
        let room = (group.width - 2.0 * start.x - title.width).max(0.0);
        (0..=(room / 8.0) as usize)
            .map(|step| left.translate(8.0 * step as f64, 0.0))
            .find(|area| links.iter().all(|link| !area.inflate(TITLE_CLEARANCE).hit_by_line(link)))
            .unwrap_or(left)
    };
    layout.groups.iter().enumerate().map(place).collect()
}

/// Widens the lane where the label of `link` lacks room.
fn make_room(
    grid: &TrackGrid,
    needs: &Needs,
    layout: &Layout,
    slack: &mut Slack,
    link: usize,
    label: Size,
    attempt: usize,
) {
    let own: Vec<(usize, &layout::Segment)> = layout.segments.iter().filter(|s| s.link == link).enumerate().collect();
    let run = |position: usize| layout.links[link][position].distance(layout.links[link][position + 1]);
    let longest = |horizontal: bool| {
        own.iter()
            .filter(|(_, s)| s.horizontal == horizontal)
            .max_by(|a, b| run(a.0).total_cmp(&run(b.0)).then(b.0.cmp(&a.0)))
            .copied()
    };
    let (along, position, segment) = match (longest(true), longest(false)) {
        (Some((position, segment)), None) => (true, position, segment),
        (None, Some((position, segment))) => (false, position, segment),
        (Some(flat), Some(upright)) => {
            if attempt % 3 == 2 {
                (false, upright.0, upright.1)
            } else {
                (true, flat.0, flat.1)
            }
        }
        (None, None) => return,
    };
    let need = if along { label.width + 40.0 } else { label.height + 32.0 };
    let (axis, room) = if along { (&grid.x, &mut slack.x) } else { (&grid.y, &mut slack.y) };
    let (low, high) = (segment.from.min(segment.to), segment.from.max(segment.to));
    // Between two frames, a relation needs its label in the space that separates them.
    let framed = |track: usize| matches!(axis.tracks[track], Track::Lane { frame: Some(_), .. });
    let leaves_a_frame = needs.symbol > 0.0 && (low..=high).any(framed);
    // A label stands in a single lane, so only the longest piece of the run in one of them counts.
    let (a, b) = (layout.links[link][position], layout.links[link][position + 1]);
    let piece = |lane: &Rect| {
        let (low, high) = if along { (lane.x, lane.right()) } else { (lane.y, lane.bottom()) };
        let (a, b) = if along { (a.x, b.x) } else { (a.y, b.y) };
        (a.max(b).min(high) - a.min(b).max(low)).max(0.0)
    };
    let clear = layout.flow.and_then(|_| layout.groups.iter().map(piece).reduce(f64::max));
    let missing = need + 2.0 * needs.symbol - clear.unwrap_or(run(position));
    if missing <= 0.0 && !leaves_a_frame && attempt.is_multiple_of(2) {
        // Long enough, but a neighbour is in the way.
        let is_twin = |other: &&layout::Segment| {
            let meets = other.from.min(other.to) < high && low < other.from.max(other.to);
            other.link != link && !other.horizontal && other.track == segment.track && meets
        };
        let in_column = needs.outer_labels && !along && !matches!(grid.x.tracks[segment.track], Track::Lane { .. });
        if let Some(twin) = layout.segments.iter().find(is_twin).filter(|_| in_column) {
            let x = |link: usize| layout.links[link].iter().map(|point| point.x).fold(0.0, f64::max);
            let side = if x(link) < x(twin.link) { Side::Left } else { Side::Right };
            return loops::make_room(&mut slack.x, (segment.track, segment.track), side);
        }
        slack.apart[link] =
            (slack.apart[link] + 8.0).min(if along { label.height + 24.0 } else { label.width + labels::BESIDE });
        return;
    }
    let lane = |track: &usize| matches!(axis.tracks[*track], Track::Lane { .. });
    let turns_at = |track: usize| (track == segment.to && !segment.last) || (track == segment.from && !segment.first);
    // Prefer a lane the link goes straight through, then the one where it turns.
    let Some(track) = (low..=high).filter(lane).min_by_key(|&t| (turns_at(t), leaves_a_frame && framed(t), t)) else {
        return;
    };
    let amount = missing.clamp(8.0, 64.0);
    if !turns_at(track) {
        room[track][0] += amount / 2.0;
        room[track][1] += amount / 2.0;
    } else {
        // Widen the side of the turn where the straight run is.
        let run_is_before = (track == segment.to) == (segment.to >= segment.from) && low != high
            || (low == high && segment_comes_from_low(layout, link, position, along));
        room[track][usize::from(!run_is_before)] += amount;
    }
}

/// For a run that stays in one lane: whether it lies before the turn, in coordinates.
fn segment_comes_from_low(layout: &Layout, link: usize, position: usize, along: bool) -> bool {
    let points = &layout.links[link];
    let (a, b) = (points[position], points[position + 1]);
    let forward = if along { b.x > a.x } else { b.y > a.y };
    // The first segment ends at the turn, the last one starts from it.
    forward == (position == 0)
}

fn finish(diagram: &Diagram, needs: &Needs, draft: Draft) -> Result<Drawing> {
    let Draft { candidate, grid, routes, mut slack, mut layout, .. } = draft;
    let mut dimensioner = Dimensioner::new(diagram, &grid, needs, &routes);
    dimensioner.untangle(&Slack::new(&grid, routes.len()));
    let shape = |layout: &Layout| -> Vec<Path> {
        let angular = || layout.links.iter().map(|link| angular(diagram, link.clone()));
        if diagram.links == LinkStyle::Orthogonal {
            return angular().collect();
        }
        let mut obstacles = layout.nodes.clone();
        obstacles.extend(place_titles(needs, layout, &layout.links).into_iter().map(|t| t.inflate(-6.0)));
        let curves = relax::relax(&layout.links, &obstacles);
        curves.into_iter().zip(angular()).map(|(curve, angular)| curve.map_or(angular, Path::Curve)).collect()
    };
    let has_empty_tops = dimensioner.close_rows();
    if has_empty_tops || diagram.links == LinkStyle::Curved {
        let relaxed = |layout: &Layout| shape(layout).iter().map(Path::drawn).collect();
        if let Some((roomier, _)) = grow(&grid, needs, &dimensioner, &mut slack, relaxed) {
            layout = roomier;
        } else {
            return Err(crowded(diagram));
        }
    }
    let links = shape(&layout);
    let lines: Vec<Vec<Point>> = links.iter().map(Path::drawn).collect();
    let loops = place_loops(needs, &layout, &lines, false).map_err(|_| crowded(diagram))?;
    let labels = place_labels(needs, &layout, &lines, &loops, false).map_err(|_| crowded(diagram))?;
    let titles = place_titles(needs, &layout, &lines);
    let drawing = Drawing {
        size: layout.size,
        nodes: layout.nodes,
        groups: layout.groups,
        titles,
        lane_header: needs.lane_header,
        links,
        labels,
        loops,
        phases: layout.phases,
        cells: candidate.cells,
    };
    match audit::audit(diagram, &drawing).into_iter().next() {
        None => Ok(drawing.enlarged()),
        Some(defect) => Err(Diagnostic::new(format!("this composition cannot be drawn cleanly: {defect}"))
            .help("split the diagram in two, or place the elements yourself with `grid`")),
    }
}

fn crowded(diagram: &Diagram) -> Diagnostic {
    let longest = diagram.edges().filter(|e| e.label.is_some()).max_by_key(|e| e.label.as_ref().map(String::len));
    let error = match longest {
        Some(edge) => Diagnostic::at(edge.span, "a label of this diagram has no room next to its link"),
        None => Diagnostic::new("the links of this diagram have no room"),
    };
    error.help("shorten the labels, or split the diagram in two")
}
