//! Dimensions: turns tracks and routes into coordinates.
//!
//! Sizes come last on purpose. Once the topology is known, each lane is given exactly the room its
//! links and labels need, so nothing has to be squeezed or moved afterwards.

use std::collections::HashMap;

use super::bands::Bands;
use super::ends::Ends;
use super::families::{Families, Kinship, weighted_median};
use super::labels::BESIDE;
use super::place::hubs;
use super::profile::Flow;
use super::route::Route;
use super::tracks::{Area, Axis, Range, Track, TrackGrid};
use super::trunks::{Hierarchy, Trunks};
use crate::geometry::{Point, Rect, Side, Size, crossing};
use crate::model::{Diagram, Endpoint, NodeId, Role};
use crate::shapes;

/// Between two rows of a hierarchy, when a trunk or the texts of a link stand there, when a link goes through, or nothing.
const TRUNK_GAP: f64 = 128.0;
const UPRIGHT_GAP: f64 = 72.0;
const ROW_GAP: f64 = 48.0;
/// Cost of a crossing while the links of a track are sorted.
const CROSSED: f64 = 1_000.0;

/// Distances of the composition, in SVG units.
pub mod spacing {
    pub const GRID: f64 = 8.0;
    /// Space between a frame and what surrounds it.
    pub const FRAME_MARGIN: f64 = 64.0;
    /// Space between two links that run side by side.
    pub const LINK_GAP: f64 = 24.0;
    /// Space between two links on the same side of an element.
    pub const PORT_GAP: f64 = 32.0;
    /// The same on an element with room to spare.
    pub const WIDEST_PORT_GAP: f64 = 56.0;
    /// Straight run kept between a turn and an element, long enough for an arrowhead.
    pub const RUN: f64 = 40.0;
}
use spacing::*;

/// Weight of a link that can only stand in the middle of its track.
const ON_A_DISC: f64 = 1e6;

/// The inside of the frames.
#[derive(Debug, Clone, Copy)]
pub struct Frames {
    /// Space between a frame and what it holds.
    padding: f64,
    /// Space above, where the title is written.
    strip: f64,
    /// Where the title starts, from the corner of the frame.
    title: Point,
    /// What each level of nested groups adds: a frame always has more air than the ones it holds.
    step: f64,
}

impl Frames {
    pub const ROOMY: Self = Self { padding: 32.0, strip: 72.0, title: Point { x: 32.0, y: 24.0 }, step: 16.0 };
    /// For the many nested groups of an AWS diagram. The title starts with an icon in the corner.
    pub const TIGHT: Self = Self { padding: 24.0, strip: 56.0, title: Point { x: 0.0, y: 0.0 }, step: 8.0 };

    /// Lanes touch each other, and their titles stand apart.
    pub const LANES: Self = Self { padding: 32.0, strip: 32.0, title: Point { x: 0.0, y: 0.0 }, step: 0.0 };

    pub fn padding(self, height: usize) -> f64 {
        self.padding + self.step(height)
    }

    fn strip(self, height: usize) -> f64 {
        self.strip + self.step(height)
    }

    /// The title lines up with the content.
    pub fn title(self, height: usize) -> Point {
        if self.title.x == 0.0 {
            return self.title;
        }
        Point::new(self.title.x + self.step(height), self.title.y + self.step(height) / 2.0)
    }

    fn step(self, height: usize) -> f64 {
        self.step * height as f64
    }
}

/// What the elements need, measured with the real font.
#[derive(Debug, Clone)]
pub struct Needs {
    pub nodes: Vec<Size>,
    /// Whether a node keeps its own size inside its cell. The others share the size of their row and column.
    pub own_size: Vec<bool>,
    /// The empty part of each node, above what it shows.
    pub headrooms: Vec<f64>,
    pub labels: Vec<Option<Size>>,
    /// For each link, whether its label is the sign of a change without a text.
    pub bare_signs: Vec<bool>,
    /// The same labels on two lines, for the ones that can stand so beside an upright link.
    pub narrow_labels: Vec<Option<Size>>,
    /// The transitions of a state to itself: the state, and the size of the label.
    pub loops: Vec<(NodeId, Size)>,
    /// Whether a link is the outcome of a decision: its label is read before the link is followed.
    pub conditions: Vec<bool>,
    pub group_titles: Vec<Size>,
    /// The least room for the name of each phase: across the page, and down it.
    pub phase_titles: Vec<Size>,
    /// Levels of groups nested in each group.
    pub group_heights: Vec<usize>,
    pub families: Families,
    /// For each link, the groups that hold neither of its ends.
    pub foreign_groups: Vec<Vec<usize>>,
    /// For each link, the groups that hold only one of its ends.
    pub entered_groups: Vec<Vec<usize>>,
    /// Pairs of groups that play the same part, and take the same size.
    pub alike_groups: Vec<(usize, usize)>,
    pub frames: Frames,
    /// Room for the titles of the lanes: its width when they are stacked, its height when they stand side by side.
    pub lane_header: Size,
    /// Share of the usual spacing. A large diagram is tighter, so that its texts stay readable on a page.
    pub spacing: f64,
    /// Length of the symbol at both ends of a link, 0 for a plain arrow.
    pub symbol: f64,
    /// Smallest space between two elements that a link goes across, 0 for none.
    pub shortest_link: f64,
    /// Space between the last link on a side and the corner of the element.
    pub corner: f64,
    /// Space to leave between two labels when there is room, side by side and one above the other.
    pub between_labels: Size,
    /// Whether two links between the same elements have their labels on both sides of the pair, even in a narrow group.
    pub outer_labels: bool,
    pub trunks: Trunks,
    pub hierarchy: Hierarchy,
    /// The texts at both ends of the links.
    pub ends: Ends,
}

impl Needs {
    fn widest_label(&self) -> f64 {
        self.labels.iter().flatten().map(|label| label.width).fold(0.0, f64::max)
    }
}

/// Extra room granted while labels look for a place.
#[derive(Debug, Clone)]
pub struct Slack {
    /// Added before and after the links of each lane.
    pub x: Vec<[f64; 2]>,
    pub y: Vec<[f64; 2]>,
    /// Minimal distance between each link and its neighbours.
    pub apart: Vec<f64>,
}

impl Slack {
    pub fn new(grid: &TrackGrid, links: usize) -> Self {
        Self {
            x: vec![[0.0; 2]; grid.x.tracks.len()],
            y: vec![[0.0; 2]; grid.y.tracks.len()],
            apart: vec![LINK_GAP; links],
        }
    }
}

/// A straight piece of a route.
#[derive(Debug, Clone)]
pub struct Segment {
    pub link: usize,
    pub horizontal: bool,
    /// The track it runs in, across its direction.
    pub track: usize,
    /// Tracks it covers along its direction, in travel order.
    pub from: usize,
    pub to: usize,
    pub first: bool,
    pub last: bool,
}

impl Segment {
    fn extent(&self) -> (f64, f64) {
        (self.from.min(self.to) as f64, self.from.max(self.to) as f64)
    }
}

#[derive(Debug, Clone, Copy, Default)]
struct Placed {
    start: f64,
    size: f64,
    /// Size of the boxes in the middle of a cell.
    boxes: f64,
}

#[derive(Debug, Clone)]
pub struct Layout {
    pub size: Size,
    pub nodes: Vec<Rect>,
    pub groups: Vec<Rect>,
    /// Corners of each link, from its source to its target.
    pub links: Vec<Vec<Point>>,
    pub segments: Vec<Segment>,
    /// Distance of each segment from the middle of its track.
    pub offsets: Vec<f64>,
    pub crossings: usize,
    /// Where the cells of each phase start and end, along the process.
    pub phases: Vec<(f64, f64)>,
    /// The way a swimlane reads.
    pub flow: Option<Flow>,
}

pub struct Dimensioner<'a> {
    diagram: &'a Diagram,
    grid: &'a TrackGrid,
    needs: &'a Needs,
    routes: &'a [Route],
    ends: Vec<(Endpoint, Endpoint)>,
    segments: Vec<Segment>,
    /// Segments of each link, in travel order.
    chains: Vec<Vec<usize>>,
    /// The segment that each one follows: itself, or the first one of its trunk in the same track.
    leaders: Vec<usize>,
    /// The elements that each segment touches, with the ones that follow it.
    touched: Vec<Vec<Endpoint>>,
    /// Order of the segments that share a track, per orientation.
    rows: Vec<Vec<usize>>,
    columns: Vec<Vec<usize>>,
    /// Links on the busiest side of each element, above or below it then beside it.
    ports: HashMap<Endpoint, [usize; 2]>,
    hubs: Vec<usize>,
    /// Preferred size of each channel that no frame goes through.
    gaps_x: Vec<f64>,
    gaps_y: Vec<f64>,
    /// Whether the rows lose what is empty at their top.
    is_closed: bool,
}

impl<'a> Dimensioner<'a> {
    pub fn new(diagram: &'a Diagram, grid: &'a TrackGrid, needs: &'a Needs, routes: &'a [Route]) -> Self {
        let mut segments = Vec::new();
        let mut chains = Vec::new();
        for (link, route) in routes.iter().enumerate() {
            let start = segments.len();
            split(link, route, &mut segments);
            chains.push((start..segments.len()).collect::<Vec<_>>());
        }
        let mut rows = vec![Vec::new(); grid.y.tracks.len()];
        let mut columns = vec![Vec::new(); grid.x.tracks.len()];
        let leads = |index: usize, other: usize| {
            let (own, other): (&Segment, &Segment) = (&segments[index], &segments[other]);
            needs.trunks.join(own.link, other.link) && (own.horizontal, own.track) == (other.horizontal, other.track)
        };
        let leader = |index: usize| (0..index).find(|&other| leads(index, other)).unwrap_or(index);
        let leaders: Vec<usize> = (0..segments.len()).map(leader).collect();
        for (index, segment) in segments.iter().enumerate().filter(|&(index, _)| leaders[index] == index) {
            let tracks = if segment.horizontal { &mut rows } else { &mut columns };
            tracks[segment.track].push(index);
        }
        let ends: Vec<(Endpoint, Endpoint)> = diagram.edges().map(|edge| (edge.from, edge.to)).collect();
        let mut touched = vec![Vec::new(); segments.len()];
        for (segment, &leader) in segments.iter().zip(&leaders) {
            let (from, to) = ends[segment.link];
            touched[leader].extend([segment.first.then_some(from), segment.last.then_some(to)].into_iter().flatten());
        }
        let (gaps_x, gaps_y) = (gaps(diagram, grid, needs, true), gaps(diagram, grid, needs, false));
        let mut dimensioner = Self {
            diagram,
            grid,
            needs,
            routes,
            ends,
            segments,
            chains,
            leaders,
            touched,
            rows,
            columns,
            ports: ports(diagram, routes, &needs.trunks),
            hubs: hubs(diagram),
            gaps_x,
            gaps_y,
            is_closed: false,
        };
        dimensioner.initial_order();
        dimensioner
    }

    /// Removes what is empty at the top of the rows, if anything is. A finishing touch: compositions are compared without it.
    pub fn close_rows(&mut self) -> bool {
        self.is_closed = self.needs.headrooms.iter().any(|&headroom| headroom > 0.0);
        self.is_closed
    }

    /// Sorts the links of each track so that they cross as little as possible.
    pub fn untangle(&mut self, slack: &Slack) {
        let mut best = self.tangle(&self.aligned(slack));
        for _ in 0..6 {
            let mut improved = false;
            for horizontal in [true, false] {
                let tracks = if horizontal { self.rows.len() } else { self.columns.len() };
                for track in 0..tracks {
                    let count = self.track(horizontal, track).len();
                    for (i, j) in (0..count).flat_map(|i| (i + 1..count).map(move |j| (i, j))) {
                        if !self.compete(horizontal, track, i, j) {
                            continue;
                        }
                        self.track(horizontal, track).swap(i, j);
                        let tangle = self.tangle(&self.aligned(slack));
                        if tangle < best - 1e-6 {
                            best = tangle;
                            improved = true;
                        } else {
                            self.track(horizontal, track).swap(i, j);
                        }
                    }
                }
            }
            if self.grid.flow.is_some() && best >= CROSSED {
                improved |= self.exchange_links(slack, &mut best);
            }
            if !improved {
                break;
            }
        }
    }

    /// Two links that cross and run side by side through several tracks only get better once they trade places in all of them,
    /// as the ones that gather parallel steps.
    fn exchange_links(&mut self, slack: &Slack, best: &mut f64) -> bool {
        let mut improved = false;
        let links = self.aligned(slack).links;
        let crossed = |a: usize, b: usize| count_crossings(&[links[a].clone(), links[b].clone()]) > 0;
        let pairs = (0..links.len()).flat_map(|a| (a + 1..links.len()).map(move |b| (a, b)));
        for (a, b) in pairs.filter(|&(a, b)| crossed(a, b)) {
            let kept = (self.rows.clone(), self.columns.clone());
            let mut shared = 0;
            for track in self.rows.iter_mut().chain(&mut self.columns) {
                let place = |link: usize| track.iter().position(|&segment| self.segments[segment].link == link);
                if let (Some(i), Some(j)) = (place(a), place(b)) {
                    track.swap(i, j);
                    shared += 1;
                }
            }
            let tangle = if shared > 1 { self.tangle(&self.aligned(slack)) } else { f64::INFINITY };
            if tangle < *best - 1e-6 {
                *best = tangle;
                improved = true;
            } else {
                (self.rows, self.columns) = kept;
            }
        }
        improved
    }

    /// Whether two segments of a track share a part of it. The order of the others changes nothing.
    fn compete(&mut self, horizontal: bool, track: usize, i: usize, j: usize) -> bool {
        let track = self.track(horizontal, track);
        let (a, b) = (track[i], track[j]);
        let (a, b) = (self.segments[a].extent(), self.segments[b].extent());
        a.0 <= b.1 && b.0 <= a.1
    }

    fn track(&mut self, horizontal: bool, track: usize) -> &mut Vec<usize> {
        if horizontal { &mut self.rows[track] } else { &mut self.columns[track] }
    }

    fn tangle(&self, layout: &Layout) -> f64 {
        let length: f64 = layout.links.iter().map(|link| crate::geometry::length(link)).sum();
        CROSSED * layout.crossings as f64
            + 5_000.0 * collinear(&layout.links, &self.needs.trunks) as f64
            + length / 100.0
    }

    /// Links that come from above start above, and so on.
    fn initial_order(&mut self) {
        let pull = |index: usize| -> f64 {
            let segment = &self.segments[index];
            let chain = &self.chains[segment.link];
            let position = index - chain[0];
            let neighbours = [position.checked_sub(1), Some(position + 1)];
            neighbours
                .into_iter()
                .flatten()
                .filter_map(|p| chain.get(p))
                .map(|&n| {
                    let neighbour = &self.segments[n];
                    let far = if n < index { neighbour.from } else { neighbour.to };
                    far as f64 - segment.track as f64
                })
                .sum()
        };
        let pulls: Vec<f64> = (0..self.segments.len()).map(pull).collect();
        for track in self.rows.iter_mut().chain(&mut self.columns) {
            track.sort_by(|&a, &b| pulls[a].total_cmp(&pulls[b]).then(a.cmp(&b)));
        }
    }

    pub fn layout(&self, slack: &Slack) -> Layout {
        let layout = self.aligned(slack);
        if !self.has_bands() {
            return layout;
        }
        let Self { diagram, grid, needs, routes, .. } = *self;
        Bands::new(diagram, grid, needs, routes, slack).lay_out(layout)
    }

    /// Whether each row of the drawing has its own columns.
    fn has_bands(&self) -> bool {
        self.diagram.kind.traits.trunk.is_some()
    }

    /// Everything on the tracks of the grid.
    fn aligned(&self, slack: &Slack) -> Layout {
        // First pass: two segments conflict as soon as they share a track. Later passes: only when
        // they really overlap, which lets links that merely follow each other line up.
        let mut extents: Vec<(f64, f64)> = self.segments.iter().map(Segment::extent).collect();
        self.gather(&mut extents);
        let mut layout = self.layout_with(slack, &extents, 0.0);
        for _ in 0..2 {
            for (link, chain) in self.chains.iter().enumerate() {
                for (i, &index) in chain.iter().enumerate() {
                    let (a, b) = (layout.links[link][i], layout.links[link][i + 1]);
                    let (from, to) = if self.segments[index].horizontal { (a.x, b.x) } else { (a.y, b.y) };
                    extents[index] = (from.min(to), from.max(to));
                }
            }
            self.gather(&mut extents);
            let refined = self.layout_with(slack, &extents, LINK_GAP / 2.0);
            let collinear = |layout: &Layout| collinear(&layout.links, &self.needs.trunks);
            if refined.crossings > layout.crossings || collinear(&refined) > collinear(&layout) {
                break;
            }
            layout = refined;
        }
        layout
    }

    /// The segments of a trunk that share a track take as much of it as all of them.
    fn gather(&self, extents: &mut [(f64, f64)]) {
        for (index, &leader) in self.leaders.iter().enumerate().filter(|&(index, &leader)| index != leader) {
            let (own, other) = (extents[index], extents[leader]);
            extents[leader] = (own.0.min(other.0), own.1.max(other.1));
        }
    }

    fn layout_with(&self, slack: &Slack, extents: &[(f64, f64)], margin: f64) -> Layout {
        let offsets = self.offsets(slack, extents, margin);
        let x = self.place(&self.grid.x, &self.columns, &offsets, &slack.x, true);
        let y = self.place(&self.grid.y, &self.rows, &offsets, &slack.y, false);
        let area = |area: Area| {
            let (left, right) = (x[area.x.first], x[area.x.last]);
            let (top, bottom) = (y[area.y.first], y[area.y.last]);
            Rect::new(
                left.start,
                top.start,
                right.start + right.size - left.start,
                bottom.start + bottom.size - top.start,
            )
        };
        let nodes: Vec<Rect> = self
            .grid
            .nodes
            .iter()
            .enumerate()
            .map(|(node, &cells)| {
                let cell = area(cells);
                let own = self.needs.nodes[node];
                let extent = |range: Range, placed: &[Placed], own: f64, cell: f64| {
                    if self.needs.own_size[node] {
                        own
                    } else if range.first == range.last {
                        placed[range.first].boxes
                    } else {
                        cell
                    }
                };
                let width = extent(cells.x, &x, own.width, cell.width);
                let height = extent(cells.y, &y, own.height, cell.height);
                // In the middle of several cells, an element that keeps its own size stands on the track of its links.
                let middle =
                    |range: Range, axis: &Axis, placed: &[Placed], tracks: &[Vec<usize>], slack: &[[f64; 2]]| {
                        lane_position(axis, range.middle(), placed, tracks, &offsets, slack)
                    };
                let is_centered = |range: Range| self.needs.own_size[node] && range.first < range.last;
                let mut center = cell.center();
                if is_centered(cells.x) {
                    center.x = middle(cells.x, &self.grid.x, &x, &self.columns, &slack.x);
                }
                if is_centered(cells.y) {
                    center.y = middle(cells.y, &self.grid.y, &y, &self.rows, &slack.y);
                }
                Rect::new(center.x - width / 2.0, center.y - height / 2.0, width, height)
            })
            .collect();
        // A lane starts with its title.
        let titled = |lane: Rect| match self.grid.flow {
            None => lane,
            Some(Flow::Rightward) => Rect::new(0.0, lane.y, lane.right(), lane.height),
            Some(Flow::Downward) => Rect::new(lane.x, 0.0, lane.width, lane.bottom()),
        };
        let groups: Vec<Rect> = (0..self.diagram.groups.len()).map(|g| titled(area(self.grid.group(g)))).collect();

        let position = |index: usize| {
            let segment = &self.segments[index];
            if segment.horizontal {
                lane_position(&self.grid.y, segment.track, &y, &self.rows, &offsets, &slack.y) + offsets[index]
            } else {
                lane_position(&self.grid.x, segment.track, &x, &self.columns, &offsets, &slack.x) + offsets[index]
            }
        };
        let edges: Vec<_> = self.diagram.edges().collect();
        let boundary = |endpoint: Endpoint, side: Side, across: f64, has_head: bool| match endpoint {
            Endpoint::Group(group) => shapes::on_side(groups[group], side, across),
            Endpoint::Node(node) => shapes::attach(&self.diagram.nodes[node], nodes[node], side, across, has_head),
        };
        let links: Vec<Vec<Point>> = self
            .chains
            .iter()
            .enumerate()
            .map(|(link, chain)| {
                let route = &self.routes[link];
                let mut points =
                    vec![boundary(edges[link].from, route.exit(), position(chain[0]), edges[link].both_ways)];
                for pair in chain.windows(2) {
                    let (a, b) = (position(pair[0]), position(pair[1]));
                    points.push(if self.segments[pair[0]].horizontal { Point::new(b, a) } else { Point::new(a, b) });
                }
                points.push(boundary(edges[link].to, route.entry(), position(chain[chain.len() - 1]), true));
                points
            })
            .collect();
        let along = if self.grid.flow == Some(Flow::Downward) { &y } else { &x };
        let phase = |range: &Range| (along[range.first].start, along[range.last].start + along[range.last].size);
        let end = |tracks: &[Placed]| tracks.last().map_or(0.0, |track| track.start + track.size);
        let crossings = crossings(&links, &self.needs.trunks);
        Layout {
            size: Size { width: end(&x), height: end(&y) },
            nodes,
            groups,
            links,
            segments: self.segments.clone(),
            offsets,
            crossings,
            phases: self.grid.phases.iter().map(phase).collect(),
            flow: self.grid.flow,
        }
    }

    /// Distance of each segment from the middle of its track.
    fn offsets(&self, slack: &Slack, extents: &[(f64, f64)], margin: f64) -> Vec<f64> {
        let mut offsets = vec![0.0; self.segments.len()];
        for track in self.rows.iter().chain(&self.columns) {
            let overlap =
                |a: usize, b: usize| extents[a].0 - margin <= extents[b].1 && extents[b].0 - margin <= extents[a].1;
            for cluster in clusters(track, overlap) {
                // Distance each segment must keep from the first one of the cluster.
                let mut ranks: Vec<f64> = Vec::with_capacity(cluster.len());
                for (i, &segment) in cluster.iter().enumerate() {
                    let rank = (0..i)
                        .filter(|&j| overlap(cluster[j], segment))
                        .map(|j| ranks[j] + self.gap(slack, cluster[j], segment))
                        .fold(0.0, f64::max);
                    ranks.push(rank);
                }
                let weights: Vec<f64> = cluster.iter().map(|&s| self.weight(s)).collect();
                for (&segment, offset) in cluster.iter().zip(spread(&ranks, &weights)) {
                    offsets[segment] = offset.round();
                }
            }
        }
        (0..offsets.len()).map(|index| offsets[self.leaders[index]]).collect()
    }

    fn gap(&self, slack: &Slack, a: usize, b: usize) -> f64 {
        let (first, second) = (&self.segments[a], &self.segments[b]);
        let apart = slack.apart[first.link].max(slack.apart[second.link]);
        let Some(end) = self.shared_end(a, b) else { return apart };
        let texts = self.needs.ends.between(first.link, second.link, first.horizontal);
        apart.max(self.port_gap(end, first.horizontal)).max(texts)
    }

    /// The links of a side are spread along it, as far as the element is wide enough.
    fn port_gap(&self, end: Endpoint, horizontal: bool) -> f64 {
        let Endpoint::Node(node) = end else { return PORT_GAP };
        let Size { width, height } = self.needs.nodes[node];
        let along = if horizontal { height } else { width };
        let share = along / (self.ports[&end][usize::from(horizontal)] + 1) as f64;
        if self.needs.own_size[node] || self.diagram.nodes[node].role == Role::Decision {
            // Two symbols side by side need more room than two arrowheads.
            return share.clamp(PORT_GAP, PORT_GAP.max(1.5 * self.needs.symbol));
        }
        if !horizontal && self.hubs.contains(&node) {
            // The label of the middle link stands between its two neighbours.
            return WIDEST_PORT_GAP.max(self.needs.widest_label() + BESIDE);
        }
        share.clamp(PORT_GAP, WIDEST_PORT_GAP)
    }

    /// The element that two parallel segments touch, if any.
    fn shared_end(&self, a: usize, b: usize) -> Option<Endpoint> {
        self.touched[a].iter().copied().find(|end| self.touched[b].contains(end))
    }

    /// A link without any turn holds the middle harder than the others, and one that touches a disc never leaves it.
    fn weight(&self, index: usize) -> f64 {
        let segment = &self.segments[index];
        let (from, to) = self.ends[segment.link];
        let is_disc = |end| matches!(end, Endpoint::Node(node) if self.diagram.nodes[node].role.is_disc());
        let is_branch = self.needs.trunks.of(segment.link).is_some() && !segment.horizontal;
        let is_straight = segment.first && segment.last;
        let is_held = is_straight && self.has_bands();
        if is_held || (segment.first && is_disc(from)) || (segment.last && is_disc(to)) {
            return ON_A_DISC;
        }
        // Beside a straight link, a branch leaves it the middle: it has a turn anyway.
        if is_branch {
            return 1_000.0;
        }
        let on_vertex = |is_end: bool, end| is_end && shapes::is_decision(self.diagram, end);
        // In a swimlane, a decision has a single link on each vertex, which goes right to its tip.
        if self.grid.flow.is_some() && (on_vertex(segment.first, from) || on_vertex(segment.last, to)) {
            return 1_000.0;
        }
        if is_straight { 3.0 } else { 1.0 }
    }

    fn place(
        &self,
        axis: &Axis,
        tracks: &[Vec<usize>],
        offsets: &[f64],
        slack: &[[f64; 2]],
        horizontal: bool,
    ) -> Vec<Placed> {
        let sizes: Vec<f64> = (0..axis.tracks.len())
            .map(|track| match axis.tracks[track] {
                Track::Cell => {
                    let reach = tracks[track].iter().map(|&s| offsets[s].abs()).reduce(f64::max);
                    reach.map_or(0.0, |reach| 2.0 * (reach + self.needs.corner))
                }
                Track::Lane { .. } => self.lane_size(axis, track, tracks, offsets, slack, horizontal),
            })
            .collect();
        let extent = |size: Size| if horizontal { size.width } else { size.height };
        let range = |area: Area| if horizontal { area.x } else { area.y };

        let own_cell = |node: usize| {
            let range = range(self.grid.nodes[node]);
            (range.first == range.last).then_some(range.first)
        };
        // Links attach to the elements, so the boxes make room for them too.
        let mut boxes = sizes.clone();
        let mut sizes = sizes;
        for (node, need) in self.needs.nodes.iter().enumerate() {
            if let Some(track) = own_cell(node) {
                let size = if self.needs.own_size[node] { &mut sizes[track] } else { &mut boxes[track] };
                *size = size.max(extent(*need));
            }
        }
        Self::harmonize(axis, &mut boxes, |track| {
            (0..self.needs.nodes.len()).any(|n| !self.needs.own_size[n] && own_cell(n) == Some(track))
        });
        for (track, size) in sizes.iter_mut().enumerate().filter(|(track, _)| axis.is_cell(*track)) {
            boxes[track] = snap(boxes[track], 2.0 * GRID);
            *size = size.max(boxes[track]);
        }
        let stretched = self.needs.nodes.iter().enumerate().filter(|(n, _)| own_cell(*n).is_none());
        let widened = |(node, need): (usize, &Size)| {
            let range = range(self.grid.nodes[node]);
            if !self.needs.own_size[node] {
                return (range, extent(*need));
            }
            // Links go down in the middle of the outer cells, then turn towards the element.
            let within = sizes[range.first + 1..range.last].iter().sum::<f64>();
            let between = within + (sizes[range.first] + sizes[range.last]) / 2.0;
            let missing = (extent(*need) + 2.0 * RUN - between).max(0.0);
            (range, sizes[range.first..=range.last].iter().sum::<f64>() + 2.0 * missing)
        };
        let mut wide: Vec<(Range, f64)> = stretched.map(widened).collect();
        if horizontal {
            let titles = self.needs.group_titles.iter().enumerate();
            wide.extend(titles.map(|(g, title)| {
                let height = self.needs.group_heights[g];
                let padding = self.needs.frames.padding(height);
                (self.grid.group(g).x, title.width + 2.0 * padding)
            }));
            // The links that come from above, in the first column, go down beside the title.
            let titles = self.needs.group_titles.iter().enumerate().filter(|_| self.grid.flow.is_none());
            wide.extend(titles.filter_map(|(g, title)| {
                let (column, leftmost) = self.entered_column(g, offsets)?;
                let frames = self.needs.frames;
                let height = self.needs.group_heights[g];
                let reach = frames.title(height).x + title.width + super::TITLE_CLEARANCE + GRID;
                Some((Range { first: column, last: column }, 2.0 * (reach - leftmost - frames.padding(height))))
            }));
        } else if self.grid.flow == Some(Flow::Rightward) {
            let titles = self.needs.group_titles.iter().enumerate();
            wide.extend(titles.map(|(g, title)| (self.grid.group(g).y, title.height + 4.0 * GRID)));
        }
        let runs_along = self.grid.flow == Some(if horizontal { Flow::Rightward } else { Flow::Downward });
        let phases = self.grid.phases.iter().zip(&self.needs.phase_titles).filter(|_| runs_along);
        wide.extend(phases.map(|(range, title)| (*range, extent(*title))));
        for (range, need) in wide {
            let cells: Vec<usize> = (range.first..=range.last).filter(|&t| axis.is_cell(t)).collect();
            let missing = need - sizes[range.first..=range.last].iter().sum::<f64>();
            if missing > 0.0 {
                for &cell in &cells {
                    sizes[cell] += missing / cells.len() as f64;
                }
            }
        }
        for &(a, b) in &self.needs.alike_groups {
            let cells = |group: usize| -> Vec<usize> {
                let range = range(self.grid.group(group));
                (range.first..=range.last).filter(|&track| axis.is_cell(track)).collect()
            };
            let (a, b) = (cells(a), cells(b));
            for (&a, &b) in a.iter().zip(&b).filter(|_| a.len() == b.len()) {
                let size = sizes[a].max(sizes[b]);
                (sizes[a], sizes[b]) = (size, size);
            }
        }
        let mut start = match self.grid.flow {
            Some(Flow::Rightward) if horizontal => self.needs.lane_header.width,
            Some(Flow::Downward) if !horizontal => self.needs.lane_header.height,
            _ => 0.0,
        };
        sizes
            .into_iter()
            .enumerate()
            .map(|(track, size)| {
                let is_exact = self.has_bands() && !horizontal;
                let size = if axis.is_cell(track) {
                    snap(size, if is_exact { 1.0 } else { 2.0 * GRID })
                } else {
                    snap(size, GRID)
                };
                if self.is_closed && !horizontal {
                    start -= self.empty_top(track, size, offsets);
                }
                let placed = Placed { start, size, boxes: boxes[track] };
                start += size;
                placed
            })
            .collect()
    }

    /// What a row can lose at its top, where nothing is drawn, without moving its middle, where its links go.
    fn empty_top(&self, row: usize, height: f64, offsets: &[f64]) -> f64 {
        let nodes = self.grid.nodes.iter().enumerate().filter(|(_, area)| (area.y.first..=area.y.last).contains(&row));
        let above_node = |(node, area): (usize, &Area)| match self.needs.headrooms[node] {
            headroom if headroom > 0.0 && area.y.first == area.y.last => {
                (height - self.needs.nodes[node].height) / 2.0 + headroom
            }
            _ => 0.0,
        };
        let Some(above_nodes) = nodes.map(above_node).reduce(f64::min) else { return 0.0 };
        let above_link = |&link: &usize| height / 2.0 + offsets[link] - LINK_GAP / 2.0;
        let least = self.rows[row].iter().map(above_link).fold(above_nodes, f64::min);
        (least / GRID).floor().max(0.0) * GRID
    }

    /// First column of a group when links enter it from above, and the offset of the leftmost one.
    fn entered_column(&self, group: usize, offsets: &[f64]) -> Option<(usize, f64)> {
        let Area { x, y } = self.grid.group(group);
        let column = (x.first..=x.last).find(|&track| self.grid.x.is_cell(track))?;
        let enters = |&&segment: &&usize| {
            let (top, bottom) = self.segments[segment].extent();
            top < y.first as f64 && bottom >= y.first as f64
        };
        let leftmost = self.columns[column].iter().filter(enters).map(|&segment| offsets[segment]).reduce(f64::min)?;
        Some((column, leftmost))
    }

    /// Gives framed cells of similar size the same size.
    fn harmonize(axis: &Axis, sizes: &mut [f64], framed: impl Fn(usize) -> bool) {
        let mut cells: Vec<usize> = (0..axis.cells).map(|c| axis.cell(c)).filter(|&t| framed(t)).collect();
        cells.sort_by(|&a, &b| sizes[b].total_cmp(&sizes[a]).then(a.cmp(&b)));
        let mut rest = cells.as_slice();
        while let Some(&largest) = rest.first() {
            let alike = rest.iter().take_while(|&&t| sizes[t] * 1.75 >= sizes[largest]).count();
            for &track in &rest[..alike] {
                sizes[track] = sizes[largest];
            }
            rest = &rest[alike..];
        }
    }
}

fn snap(value: f64, step: f64) -> f64 {
    (value / step - 1e-9).ceil().max(0.0) * step
}

/// Lowest and highest offset of the links of a lane.
fn bundle(segments: &[usize], offsets: &[f64]) -> Option<(f64, f64)> {
    segments.iter().map(|&s| offsets[s]).fold(None, |bounds, offset| {
        let (low, high) = bounds.unwrap_or((offset, offset));
        Some((offset.min(low), offset.max(high)))
    })
}

/// The gap each channel of an axis should have, from what the elements on both sides are to each other.
fn gaps(diagram: &Diagram, grid: &TrackGrid, needs: &Needs, horizontal: bool) -> Vec<f64> {
    let axis = if horizontal { &grid.x } else { &grid.y };
    let along = |area: &Area| if horizontal { (area.x, area.y) } else { (area.y, area.x) };
    let mut wishes = vec![Vec::new(); axis.cells + 1];
    let hubs = hubs(diagram);
    for (a, area) in grid.nodes.iter().enumerate() {
        for (b, other) in grid.nodes.iter().enumerate() {
            let ((before, across), (after, other_across)) = (along(area), along(other));
            let level = across.first <= other_across.last && other_across.first <= across.last;
            if !level || before.last >= after.first || (before.last + 1..after.first).any(|t| axis.is_cell(t)) {
                continue;
            }
            let Track::Lane { channel, .. } = axis.tracks[before.last + 1] else { continue };
            let kinship = needs.families.between(a, b);
            let parent = diagram.nodes[a].parent;
            let gap = if hubs.contains(&a) || hubs.contains(&b) {
                // The labels are read on the way to the hub, not between its neighbours.
                pick((needs.widest_label() + 3.0 * RUN, Kinship::Linked.gaps().1), horizontal)
            } else if !hubs.is_empty() {
                pick(Kinship::Sibling.gaps(), horizontal)
            } else if kinship == Kinship::Stranger && parent.is_some() && parent == diagram.nodes[b].parent {
                // Their frame already says that they go together.
                pick(Kinship::Step.gaps(), horizontal)
            } else {
                pick(kinship.gaps(), horizontal)
            };
            wishes[channel].push((gap, kinship.weight()));
        }
    }
    // Elements next to nested groups are further apart than the ones inside these groups.
    let step = |channel: usize| {
        let holds = |g: usize| {
            let range = if horizontal { grid.x.groups[g] } else { grid.y.groups[g] };
            let is_inside =
                |t: usize| matches!(axis.tracks[t], Track::Lane { channel: c, frame: None } if c == channel);
            (range.first..=range.last).any(is_inside)
        };
        let holding = (0..diagram.groups.len()).filter(|&g| holds(g)).map(|g| needs.group_heights[g]).min();
        let top = || needs.group_heights.iter().max().map_or(0, |height| height + 1);
        needs.frames.step(holding.unwrap_or_else(top))
    };
    let usual = pick(Kinship::Linked.gaps(), horizontal);
    let sized = |(channel, wishes): (usize, Vec<_>)| weighted_median(wishes).unwrap_or(usual) + step(channel);
    wishes.into_iter().enumerate().map(sized).collect()
}

fn pick(gaps: (f64, f64), horizontal: bool) -> f64 {
    if horizontal { gaps.0 } else { gaps.1 }
}

impl Dimensioner<'_> {
    /// Room before and after the links of a lane, or before and after its middle when it is empty.
    fn clearance(&self, axis: &Axis, track: usize, used: bool, slack: &[[f64; 2]], horizontal: bool) -> [f64; 2] {
        let Track::Lane { channel, frame } = axis.tracks[track] else { unreachable!("only lanes have a clearance") };
        let frames = self.needs.frames;
        let beside = |track: Option<usize>| match track.and_then(|t| axis.tracks.get(t)) {
            Some(Track::Lane { frame, .. }) => *frame,
            _ => None,
        };
        let neighbour = beside(track.checked_sub(1)).max(beside(Some(track + 1)));
        let at_edge = [track == 0, track + 1 == axis.tracks.len()].map(|is_last| is_last && frame.is_none());
        let opens_frame = !horizontal && axis.groups.iter().any(|group| group.first == track);
        let gap = match (frame, neighbour) {
            // The inside of a frame keeps its padding, which its title is aligned with.
            (Some(height), _) if opens_frame => frames.strip(height),
            (Some(height), _) => frames.padding(height),
            _ if at_edge.contains(&true) => 0.0,
            // Two frames are further apart than each one is from what it holds.
            (None, Some(height)) => {
                (FRAME_MARGIN * self.needs.spacing).max(frames.padding(0)) + frames.step(height + 1)
            }
            (None, None) if self.has_bands() && !horizontal => {
                let crosses = |segment: &&Segment| {
                    !segment.horizontal
                        && segment.from.min(segment.to) <= track
                        && track <= segment.from.max(segment.to)
                };
                let mut crossing = self.segments.iter().filter(crosses).peekable();
                if self.rows[track].iter().any(|&segment| self.needs.trunks.of(self.segments[segment].link).is_some()) {
                    TRUNK_GAP
                } else if crossing.peek().is_none() {
                    ROW_GAP
                } else if crossing.any(|segment| self.needs.ends.has_texts(segment.link)) {
                    TRUNK_GAP
                } else {
                    UPRIGHT_GAP
                }
            }
            (None, None) => {
                let gaps = if horizontal { &self.gaps_x } else { &self.gaps_y };
                let is_crossed = |segment: &Segment| {
                    segment.horizontal == horizontal
                        && segment.from.min(segment.to) <= track
                        && track <= segment.from.max(segment.to)
                };
                let shortest = self.needs.shortest_link;
                let is_linked = shortest > 0.0 && self.segments.iter().any(is_crossed);
                let tight = (gaps[channel] * self.needs.spacing).max(if is_linked { shortest } else { 0.0 });
                // A straight link shows a piece of line between its two symbols.
                tight.max(3.0 * self.needs.symbol)
            }
        };
        // Links that turn in a lane need room for it.
        let run = (RUN * (1.0 + self.needs.spacing) / 2.0).max(1.5 * self.needs.symbol);
        let side = |i: usize| (gap / 2.0).max(if used && !at_edge[i] { run } else { 0.0 }) + slack[track][i];
        [side(0), side(1)]
    }

    fn lane_size(
        &self,
        axis: &Axis,
        track: usize,
        tracks: &[Vec<usize>],
        offsets: &[f64],
        slack: &[[f64; 2]],
        horizontal: bool,
    ) -> f64 {
        let bundle = bundle(&tracks[track], offsets);
        let [before, after] = self.clearance(axis, track, bundle.is_some(), slack, horizontal);
        before + after + bundle.map_or(0.0, |(low, high)| high - low)
    }
}

/// Position of the zero offset of a track.
fn lane_position(
    axis: &Axis,
    track: usize,
    placed: &[Placed],
    tracks: &[Vec<usize>],
    offsets: &[f64],
    slack: &[[f64; 2]],
) -> f64 {
    let Placed { start, size, .. } = placed[track];
    if axis.is_cell(track) {
        return start + size / 2.0;
    }
    let (low, high) = bundle(&tracks[track], offsets).unwrap_or_default();
    // Clearances may be rounded up: keep the links in the same proportion between both sides.
    let free = size - (high - low);
    let [extra_before, extra_after] = slack[track];
    let common = (free - extra_before - extra_after) / 2.0;
    let is_outside = matches!(axis.tracks[track], Track::Lane { frame: None, .. });
    let edge = if is_outside && track == 0 {
        0.0
    } else if is_outside && track + 1 == axis.tracks.len() {
        free
    } else {
        common + extra_before
    };
    (start + edge - low).round()
}

fn ports(diagram: &Diagram, routes: &[Route], trunks: &Trunks) -> HashMap<Endpoint, [usize; 2]> {
    let mut sides: HashMap<(Endpoint, Side), usize> = HashMap::new();
    let mut busiest: HashMap<Endpoint, [usize; 2]> = HashMap::new();
    for (link, (edge, route)) in diagram.edges().zip(routes).enumerate() {
        // A trunk is a single link on its element.
        let is_counted = trunks.of(link).is_none_or(|first| first == link);
        for (end, side) in
            [(edge.from, route.exit()), (edge.to, route.entry())].into_iter().take(1 + usize::from(is_counted))
        {
            let count = sides.entry((end, side)).or_default();
            *count += 1;
            let most = &mut busiest.entry(end).or_default()[usize::from(side.is_horizontal())];
            *most = (*most).max(*count);
        }
    }
    busiest
}

fn split(link: usize, route: &Route, segments: &mut Vec<Segment>) {
    let start = segments.len();
    let push = |segments: &mut Vec<Segment>, side: Side, (x, y): (usize, usize)| {
        let horizontal = side.is_horizontal();
        let (track, along) = if horizontal { (y, x) } else { (x, y) };
        segments.push(Segment { link, horizontal, track, from: along, to: along, first: false, last: false });
    };
    push(segments, route.directions[0], route.tiles[0]);
    for (i, &(x, y)) in route.tiles.iter().enumerate() {
        let current = segments.last_mut().expect("a segment was just pushed");
        current.to = if current.horizontal { x } else { y };
        if route.directions[i] != route.directions[i + 1] {
            push(segments, route.directions[i + 1], (x, y));
        }
    }
    segments[start].first = true;
    segments.last_mut().expect("a route has at least one segment").last = true;
}

/// Groups the segments of a track that are held together by overlaps, in track order.
fn clusters(track: &[usize], overlap: impl Fn(usize, usize) -> bool) -> Vec<Vec<usize>> {
    let mut cluster_of: Vec<usize> = (0..track.len()).collect();
    for i in 0..track.len() {
        for j in 0..i {
            if overlap(track[i], track[j]) && cluster_of[i] != cluster_of[j] {
                let (kept, merged) = (cluster_of[j], cluster_of[i]);
                cluster_of.iter_mut().filter(|c| **c == merged).for_each(|c| *c = kept);
            }
        }
    }
    (0..track.len())
        .map(|c| (0..track.len()).filter(|&i| cluster_of[i] == c).map(|i| track[i]).collect::<Vec<_>>())
        .filter(|cluster| !cluster.is_empty())
        .collect()
}

/// Positions as close to zero as possible, at least `ranks[j] - ranks[i]` apart: a weighted isotonic
/// regression, solved exactly by pooling adjacent violators.
fn spread(ranks: &[f64], weights: &[f64]) -> Vec<f64> {
    let mut pools: Vec<(f64, f64, usize)> = Vec::new();
    for (&rank, &weight) in ranks.iter().zip(weights) {
        pools.push((-rank, weight, 1));
        while pools.len() > 1 && pools[pools.len() - 2].0 > pools[pools.len() - 1].0 {
            let (value, weight, count) = pools.pop().expect("two pools at least");
            let last = pools.last_mut().expect("one pool left");
            last.0 = (last.0 * last.1 + value * weight) / (last.1 + weight);
            last.1 += weight;
            last.2 += count;
        }
    }
    let values = pools.into_iter().flat_map(|(value, _, count)| std::iter::repeat_n(value, count));
    values.zip(ranks).map(|(value, rank)| value + rank).collect()
}

type Run = (Point, Point);

/// The pieces of every two links, without the branches of a same trunk.
fn pairs<'a>(links: &'a [Vec<Point>], trunks: Option<&'a Trunks>) -> impl Iterator<Item = (Run, Run)> + 'a {
    links.iter().enumerate().flat_map(move |(i, a)| {
        let others = links.iter().enumerate().skip(i + 1);
        others
            .filter(move |&(j, _)| !trunks.is_some_and(|trunks| trunks.join(i, j)))
            .map(|(_, link)| link)
            .flat_map(move |b| a.windows(2).flat_map(move |s| b.windows(2).map(move |t| ((s[0], s[1]), (t[0], t[1])))))
    })
}

pub fn count_crossings(links: &[Vec<Point>]) -> usize {
    pairs(links, None).filter(|(a, b)| crossing(*a, *b).is_some()).count()
}

pub fn crossings(links: &[Vec<Point>], trunks: &Trunks) -> usize {
    pairs(links, Some(trunks)).filter(|(a, b)| crossing(*a, *b).is_some()).count()
}

/// Pairs of parallel segments that run on top of each other.
fn collinear(links: &[Vec<Point>], trunks: &Trunks) -> usize {
    let overlap = |a: (f64, f64), b: (f64, f64)| a.0.max(a.1).min(b.0.max(b.1)) - a.0.min(a.1).max(b.0.min(b.1)) > 0.5;
    pairs(links, Some(trunks))
        .filter(|((a, b), (c, d))| {
            let flat = (a.y - b.y).abs() < 0.5 && (c.y - d.y).abs() < 0.5 && (a.y - c.y).abs() < 10.0;
            let upright = (a.x - b.x).abs() < 0.5 && (c.x - d.x).abs() < 0.5 && (a.x - c.x).abs() < 10.0;
            (flat && overlap((a.x, b.x), (c.x, d.x))) || (upright && overlap((a.y, b.y), (c.y, d.y)))
        })
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_frame_has_more_air_than_the_ones_it_holds() {
        for frames in [Frames::ROOMY, Frames::TIGHT] {
            assert!(frames.padding(1) >= frames.padding(0) + GRID);
            assert!(frames.strip(1) >= frames.strip(0) + GRID);
        }
    }

    #[test]
    fn spread_centers_equal_weights() {
        assert_eq!(spread(&[0.0, 24.0], &[1.0, 1.0]), vec![-12.0, 12.0]);
        assert_eq!(spread(&[0.0, 24.0, 48.0], &[1.0; 3]), vec![-24.0, 0.0, 24.0]);
    }

    #[test]
    fn spread_leaves_the_heavy_one_near_the_middle() {
        let positions = spread(&[0.0, 24.0], &[3.0, 1.0]);
        assert!(positions[0].abs() < positions[1].abs());
        assert_eq!(positions[1] - positions[0], 24.0);
    }
}
