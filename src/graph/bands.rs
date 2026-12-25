//! Lays out the rows of a hierarchy one by one: each element takes the width it needs, wherever the columns of the
//! other rows are, and stands in the middle of the ones under it.
//!
//! The grid decides what is on the left of what. From there, every distance is the least one between two things that
//! share some height, so the whole row of rows is a system of differences, solved exactly.

use std::collections::BTreeMap;

use super::layout::{Layout, Needs, Segment, Slack, crossings};
use super::route::Route;
use super::tracks::{Track, TrackGrid};
use crate::geometry::{Point, Rect, Side};
use crate::model::{Diagram, Edge, Endpoint, NodeId};
use crate::shapes;

use super::BEND_RADIUS;
use super::ends::SHAFT;

/// Between two elements under the same one, two that are not, and two that a link joins.
const SIBLINGS: f64 = 32.0;
const STRANGERS: f64 = 64.0;
const LINKED: f64 = 96.0;
/// Between a link and an element or a frame, and between two links.
const BESIDE_LINK: f64 = 32.0;
const LINKS: f64 = 24.0;
const TEXTS: f64 = 16.0;
/// Between two frames, or a frame and what it does not hold.
const FRAMES: f64 = 48.0;
/// Two things closer than this in height are kept in order.
const NEAR: f64 = 12.0;
/// Space between a relation and its name, on its right.
const NAME_GAP: f64 = 16.0;
/// A child this close to the trunk stands right under it, and a link that turns by less goes straight.
const NEARLY_CENTERED: f64 = 48.0;

/// Width of the drawing that the rows fill together, from the width where it is worth it.
const FULL: f64 = 1200.0;
const NEARLY_FULL: f64 = 960.0;
const WIDEST: f64 = 1504.0;
/// How much an element can grow to fill its row.
const GROWTH: f64 = 96.0;
/// Least width of an element with a neighbour linked on both sides, and of these neighbours.
const CENTRAL: f64 = 320.0;
const FLANK: f64 = 304.0;
const STEP: f64 = 8.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Node(NodeId),
    /// The upright part of a link, which joins a trunk or not.
    Link(usize),
    Text,
    FrameStart(usize),
    FrameEnd(usize),
}

/// Something that keeps its distance from the others in the same row.
#[derive(Debug, Clone)]
struct Item {
    kind: Kind,
    /// The first and the last height it takes.
    y: (f64, f64),
    /// Its left and its right sides, from where it is attached.
    sides: (f64, f64),
    /// What it is attached to: itself, or the element or the link that moves it, and how far from it.
    body: usize,
    offset: f64,
    /// Its place in the grid, and whether it is before or after what stands at the same one.
    place: (f64, f64),
    /// The tracks it covers.
    tracks: (usize, usize),
}

pub struct Bands<'a> {
    diagram: &'a Diagram,
    grid: &'a TrackGrid,
    needs: &'a Needs,
    routes: &'a [Route],
    slack: &'a Slack,
    /// The elements of each row, from left to right.
    rows: Vec<Vec<NodeId>>,
    /// Space between two neighbours that straight links join.
    joints: BTreeMap<(NodeId, NodeId), f64>,
}

/// The upright part of one or several links, and the elements it touches with the distance from their middle.
struct Strand {
    links: Vec<usize>,
    y: (f64, f64),
    track: usize,
    x: f64,
    touches: Vec<(NodeId, f64)>,
}

/// How a link is drawn once the strands have moved: its strands and its flat runs, in travel order.
#[derive(Clone, Copy)]
enum Run {
    Upright(usize),
    Flat(f64),
}

impl<'a> Bands<'a> {
    pub fn new(
        diagram: &'a Diagram,
        grid: &'a TrackGrid,
        needs: &'a Needs,
        routes: &'a [Route],
        slack: &'a Slack,
    ) -> Self {
        let row = |track: usize| {
            let mut row: Vec<NodeId> =
                (0..grid.nodes.len()).filter(|&node| grid.nodes[node].y.first == track).collect();
            row.sort_by_key(|&node| grid.nodes[node].x.first);
            row
        };
        let rows: Vec<Vec<NodeId>> = (0..grid.y.tracks.len()).map(row).filter(|row| !row.is_empty()).collect();
        let mut joints: BTreeMap<(NodeId, NodeId), f64> = BTreeMap::new();
        for (link, (edge, route)) in diagram.edges().zip(routes).enumerate() {
            let (Endpoint::Node(from), Endpoint::Node(to)) = (edge.from, edge.to) else { continue };
            if route.bends() > 0 || !route.exit().is_horizontal() {
                continue;
            }
            // The name stands between the texts of both ends, or between their symbols.
            let name = needs.labels[link].map_or(0.0, |label| label.width + 80.0);
            let texts = needs.ends.room(link);
            let room = if texts > 0.0 && name > 0.0 { texts + name - 48.0 } else { texts.max(name).max(LINKED) };
            let pair = if route.exit() == Side::Right { (from, to) } else { (to, from) };
            let joint = joints.entry(pair).or_default();
            *joint = joint.max(room);
        }
        // An element stands at the same distance from both of its neighbours.
        for three in rows.iter().flat_map(|row| row.windows(3)) {
            let pairs = [(three[0], three[1]), (three[1], three[2])];
            if let [Some(before), Some(after)] = pairs.map(|pair| joints.get(&pair).copied()) {
                pairs.into_iter().for_each(|pair| {
                    joints.insert(pair, before.max(after));
                });
            }
        }
        Self { diagram, grid, needs, routes, slack, rows, joints }
    }

    /// Moves everything to its final place. A composition that no move can improve stays as it is.
    pub fn lay_out(&self, layout: Layout) -> Layout {
        let mut settled = layout.clone();
        let shifts = self.settle_rows(&mut settled);
        self.widen(&mut settled.nodes);
        [true, false].into_iter().find_map(|is_centered| self.pack(&settled, &shifts, is_centered)).unwrap_or(layout)
    }

    fn row(&self, node: NodeId) -> usize {
        self.grid.nodes[node].y.first
    }

    fn is_child(&self, node: NodeId) -> bool {
        self.needs.hierarchy.parents[node].is_some()
    }

    /// Gives the elements enough room for their links, and lines up the tops of the ones under another. Returns how
    /// far the links of each row move with them.
    fn settle_rows(&self, layout: &mut Layout) -> Vec<f64> {
        let edges: Vec<&Edge> = self.diagram.edges().collect();
        let mut least = vec![(0.0_f64, 0.0_f64); layout.nodes.len()];
        let mut beside = vec![false; layout.nodes.len()];
        for (segment, offset) in layout.segments.iter().zip(&layout.offsets) {
            let edge = edges[segment.link];
            for end in [segment.first.then_some(edge.from), segment.last.then_some(edge.to)].into_iter().flatten() {
                let Endpoint::Node(node) = end else { continue };
                let need = 2.0 * (offset.abs() + self.needs.corner);
                let least = &mut least[node];
                *least = if segment.horizontal { (least.0, least.1.max(need)) } else { (least.0.max(need), least.1) };
                beside[node] |= segment.horizontal;
            }
        }
        for (rect, least) in layout.nodes.iter_mut().zip(least) {
            *rect = Rect::centered(rect.center(), rect.width.max(least.0), rect.height.max(least.1));
        }
        let mut shifts = vec![0.0; self.grid.y.tracks.len()];
        for (track, shift) in shifts.iter_mut().enumerate() {
            let row = self.rows.iter().find(|row| self.row(row[0]) == track);
            let Some(row) = row.filter(|row| row.iter().any(|&node| self.is_child(node))) else { continue };
            let height = |node: &NodeId| layout.nodes[*node].height;
            let tallest = row.iter().map(height).fold(0.0, f64::max);
            let shortest = row.iter().filter(|&&node| beside[node]).map(height).fold(tallest, f64::min);
            *shift = (shortest - tallest) / 2.0;
            for &node in row {
                let rect = &mut layout.nodes[node];
                rect.y = rect.center().y - tallest / 2.0;
            }
        }
        shifts
    }

    /// Space between two neighbours of a row.
    fn between(&self, a: NodeId, b: NodeId) -> f64 {
        let hierarchy = &self.needs.hierarchy;
        let usual = match (hierarchy.parents[a], hierarchy.parents[b]) {
            (Some(one), Some(other)) if one == other => SIBLINGS,
            _ => STRANGERS,
        };
        self.joints.get(&(a, b)).copied().unwrap_or(usual)
    }

    /// Lets the elements of each row grow, so that similar ones have the same width and the rows end at the same place.
    fn widen(&self, nodes: &mut [Rect]) {
        if !self.diagram.groups.is_empty() || self.needs.hierarchy.is_flat() {
            return;
        }
        let gaps = |row: &[NodeId]| row.windows(2).map(|pair| self.between(pair[0], pair[1])).sum::<f64>();
        let span = |row: &[NodeId], nodes: &[Rect]| row.iter().map(|&node| nodes[node].width).sum::<f64>() + gaps(row);
        // The element that a row of three is about.
        let central = |row: &[NodeId]| {
            let &[left, center, right] = row else { return None };
            let is_joined = [(left, center), (center, right)].iter().all(|pair| self.joints.contains_key(pair));
            is_joined.then_some((center, [left, right]))
        };
        for row in &self.rows {
            for (first, last) in (0..row.len() / 2).map(|at| (row[at], row[row.len() - 1 - at])) {
                let width = nodes[first].width.max(nodes[last].width);
                if width - nodes[first].width.min(nodes[last].width) <= GROWTH {
                    (nodes[first].width, nodes[last].width) = (width, width);
                }
            }
            if let Some((center, flanks)) = central(row) {
                nodes[center].width = nodes[center].width.max(CENTRAL);
                flanks.into_iter().for_each(|node| nodes[node].width = nodes[node].width.max(FLANK));
            }
        }
        let widest = self.rows.iter().map(|row| span(row, nodes)).fold(0.0, f64::max);
        let full = if widest >= NEARLY_FULL { widest.max(FULL) } else { widest };
        if full > WIDEST {
            return;
        }
        for row in self.rows.iter().filter(|row| row.len() >= 3) {
            let natural: Vec<f64> = row.iter().map(|&node| nodes[node].width).collect();
            let mut widths = natural.clone();
            let mut missing = full - span(row, nodes);
            if central(row).is_some() {
                let growth = (missing / 16.0).floor().clamp(0.0, 2.0) * 16.0;
                widths[1] += growth;
                missing -= growth;
            }
            loop {
                // The narrowest ones first, two by two so that the row stays balanced.
                let can_grow = |&at: &usize| widths[at] + STEP <= natural[at] + GROWTH;
                let Some(least) = (0..row.len()).filter(can_grow).map(|at| widths[at]).reduce(f64::min) else { break };
                let narrow: Vec<usize> =
                    (0..row.len()).filter(can_grow).filter(|&at| widths[at] < least + 1.0).collect();
                let cost = STEP * narrow.len() as f64;
                if cost > missing {
                    break;
                }
                narrow.iter().for_each(|&at| widths[at] += STEP);
                missing -= cost;
            }
            row.iter().zip(widths).for_each(|(&node, width)| nodes[node].width = width);
        }
    }

    /// The upright parts of the links, and what each link becomes with them.
    fn strands(&self, layout: &Layout, shifts: &[f64]) -> (Vec<Strand>, Vec<Vec<Run>>) {
        let edges: Vec<&Edge> = self.diagram.edges().collect();
        let trunks = &self.needs.trunks;
        let mut strands: Vec<Strand> = Vec::new();
        let mut runs: Vec<Vec<Run>> = vec![Vec::new(); edges.len()];
        let height = |segment: &Segment, at: usize| layout.links[segment.link][at].y + shifts[segment.track];
        let position = |index: usize| {
            layout.segments[..index].iter().filter(|other| other.link == layout.segments[index].link).count()
        };
        // Where a branch turns, or would turn if its element were not under the trunk.
        let rail = |link: usize| {
            let Endpoint::Node(child) = edges[link].from else { return None };
            let lane = self.row(child).checked_sub(1)?;
            let is_rail = |(_, segment): &(usize, &Segment)| {
                segment.horizontal && segment.track == lane && trunks.join(segment.link, link)
            };
            layout.segments.iter().enumerate().find(is_rail).map(|(index, segment)| height(segment, position(index)))
        };
        for (index, segment) in layout.segments.iter().enumerate() {
            let (link, at) = (segment.link, position(index));
            if segment.horizontal {
                runs[link].push(Run::Flat(height(segment, at)));
                continue;
            }
            let (from, to) = (layout.links[link][at], layout.links[link][at + 1]);
            let end = |end: Endpoint, y: f64| match end {
                Endpoint::Node(node) => {
                    let rect = layout.nodes[node];
                    (if (rect.y - y).abs() < (rect.bottom() - y).abs() { rect.y } else { rect.bottom() }, Some(node))
                }
                Endpoint::Group(_) => (y, None),
            };
            let turn = |other: usize| {
                let segment = &layout.segments[other];
                height(segment, position(other))
            };
            let (start, first) = if segment.first { end(edges[link].from, from.y) } else { (turn(index - 1), None) };
            let (stop, last) = if segment.last { end(edges[link].to, to.y) } else { (turn(index + 1), None) };
            let offset = layout.offsets[index];
            let mut add = |y: (f64, f64), touches: Vec<(NodeId, f64)>| {
                let y = (y.0.min(y.1), y.0.max(y.1));
                let shares = |strand: &Strand| {
                    strand.track == segment.track
                        && strand.links.iter().any(|&other| trunks.join(other, link))
                        && y.0 < strand.y.1 - 1.0
                        && strand.y.0 < y.1 - 1.0
                };
                let place = strands.iter().position(shares).unwrap_or_else(|| {
                    strands.push(Strand { links: Vec::new(), y, track: segment.track, x: from.x, touches: Vec::new() });
                    strands.len() - 1
                });
                let strand = &mut strands[place];
                strand.links.push(link);
                strand.y = (strand.y.0.min(y.0), strand.y.1.max(y.1));
                for touch in touches {
                    if !strand.touches.contains(&touch) {
                        strand.touches.push(touch);
                    }
                }
                Run::Upright(place)
            };
            let touch = |node: Option<NodeId>| node.map(|node| (node, offset)).into_iter().collect::<Vec<_>>();
            match rail(link).filter(|_| segment.first && segment.last) {
                Some(rail) => {
                    let (own, trunk) = (add((start, rail), touch(first)), add((rail, stop), touch(last)));
                    runs[link].extend([own, Run::Flat(rail), trunk]);
                }
                None => {
                    let run = add((start, stop), [touch(first), touch(last)].concat());
                    runs[link].push(run);
                }
            }
        }
        (strands, runs)
    }

    /// Everything that keeps its distance. The elements come first, then the frames and the upright links.
    fn items(&self, layout: &Layout, strands: &[Strand], runs: &[Vec<Run>]) -> Vec<Item> {
        let mut items: Vec<Item> = Vec::new();
        for (node, rect) in layout.nodes.iter().enumerate() {
            let range = self.grid.nodes[node].x;
            items.push(Item {
                kind: Kind::Node(node),
                y: (rect.y, rect.bottom()),
                sides: (rect.width / 2.0, rect.width / 2.0),
                body: node,
                offset: 0.0,
                place: (rect.center().x, 0.0),
                tracks: (range.first, range.last),
            });
        }
        for (group, frame) in layout.groups.iter().enumerate() {
            let range = self.grid.group(group).x;
            for (kind, x, track) in
                [(Kind::FrameStart(group), frame.x, range.first), (Kind::FrameEnd(group), frame.right(), range.last)]
            {
                let body = items.len();
                let y = (frame.y, frame.bottom());
                items.push(Item {
                    kind,
                    y,
                    sides: (0.0, 0.0),
                    body,
                    offset: 0.0,
                    place: (x, 0.0),
                    tracks: (track, track),
                });
            }
        }
        let first_strand = items.len();
        for strand in strands {
            items.push(Item {
                kind: Kind::Link(strand.links[0]),
                y: strand.y,
                sides: (0.0, 0.0),
                body: items.len(),
                offset: 0.0,
                place: (strand.x, 0.0),
                tracks: (strand.track, strand.track),
            });
        }
        // The texts move with the element or the link they stand beside.
        let mut write = |owner: usize, y: (f64, f64), left: f64, width: f64| {
            let Item { place, tracks, .. } = items[owner];
            let place = (place.0, (left + width / 2.0).signum());
            items.push(Item {
                kind: Kind::Text,
                y,
                sides: (-left, left + width),
                body: owner,
                offset: 0.0,
                place,
                tracks,
            });
        };
        for (group, title) in self.needs.group_titles.iter().enumerate() {
            let start = self.needs.frames.title(self.needs.group_heights[group]);
            let top = layout.groups[group].y + start.y;
            write(layout.nodes.len() + 2 * group, (top, top + title.height), start.x, title.width);
        }
        for (link, (edge, runs)) in self.diagram.edges().zip(runs).enumerate() {
            for (end, node, run) in [(0, edge.from, runs[0]), (1, edge.to, runs[runs.len() - 1])] {
                let Endpoint::Node(node) = node else { continue };
                let (rect, side) = (layout.nodes[node], self.side(link, end));
                let (dx, dy) = side.step();
                let (owner, tip) = match run {
                    Run::Flat(y) => (node, Point::new(f64::from(dx as i32) * rect.width / 2.0, y)),
                    Run::Upright(strand) => {
                        (first_strand + strand, Point::new(0.0, if dy < 0 { rect.y } else { rect.bottom() }))
                    }
                };
                let before = Point::new(tip.x + dx as f64 * 100.0, tip.y + dy as f64 * 100.0);
                for area in self.needs.ends.texts(link, end, tip, before).into_iter().flatten() {
                    write(owner, (area.y, area.bottom()), area.x, area.width);
                }
            }
            if let (&[Run::Upright(strand)], Some(label)) = (&runs[..], self.needs.labels[link]) {
                let middle = f64::midpoint(strands[strand].y.0, strands[strand].y.1);
                let y = (middle - label.height / 2.0, middle + label.height / 2.0);
                write(first_strand + strand, y, NAME_GAP, label.width);
            }
        }
        items
    }

    fn side(&self, link: usize, end: usize) -> Side {
        let route = &self.routes[link];
        if end == 0 { route.exit() } else { route.entry() }
    }

    /// The least distance from `a` to `b`, on its right.
    fn distance(&self, a: &Item, b: &Item) -> f64 {
        let holds = |group: usize, node: NodeId| self.diagram.group_contains(group, node);
        let padding = |group: usize| self.needs.frames.padding(self.needs.group_heights[group]);
        let nested =
            |inner: usize, outer: usize| self.diagram.ancestors(Some(inner)).skip(1).any(|group| group == outer);
        let gap = match (a.kind, b.kind) {
            (Kind::Node(a), Kind::Node(b)) => self.between(a, b),
            (Kind::Link(a), Kind::Link(b)) => LINKS.max(self.slack.apart[a]).max(self.slack.apart[b]),
            (Kind::Link(_), _) | (_, Kind::Link(_)) if a.kind != Kind::Text && b.kind != Kind::Text => BESIDE_LINK,
            (Kind::FrameStart(group), Kind::Node(node)) | (Kind::Node(node), Kind::FrameEnd(group))
                if holds(group, node) =>
            {
                padding(group)
            }
            (Kind::FrameStart(outer), Kind::FrameStart(inner)) | (Kind::FrameEnd(inner), Kind::FrameEnd(outer))
                if nested(inner, outer) =>
            {
                padding(outer)
            }
            (Kind::FrameStart(a), Kind::FrameEnd(b)) if a == b => self.needs.group_titles[a].width + 2.0 * padding(a),
            (Kind::Text, _) | (_, Kind::Text) => TEXTS,
            _ => FRAMES,
        };
        let extra = |track: usize| {
            let is_lane = matches!(self.grid.x.tracks[track], Track::Lane { .. });
            if is_lane { self.slack.x[track].iter().sum() } else { 0.0 }
        };
        let extra: f64 = (a.tracks.1 + 1..b.tracks.0).map(extra).sum();
        a.sides.1 + gap + extra + b.sides.0
    }

    fn pack(&self, layout: &Layout, shifts: &[f64], is_centered: bool) -> Option<Layout> {
        let (strands, runs) = self.strands(layout, shifts);
        let mut items = self.items(layout, &strands, &runs);
        let first_strand = layout.nodes.len() + 2 * layout.groups.len();
        // A link moves with the elements it touches, and they move together.
        for (index, strand) in strands.iter().enumerate() {
            for &(node, offset) in &strand.touches {
                attach(&mut items, node, first_strand + index, offset)?;
            }
        }
        // The bodies are numbered in turn, to compare as few of them as possible.
        let mut bodies: Vec<usize> = items.iter().map(|item| item.body).collect();
        bodies.sort_unstable();
        bodies.dedup();
        for item in &mut items {
            item.body = bodies.binary_search(&item.body).expect("each body is in the list");
        }
        let mut spacing = Spacing::new(bodies.len());
        for (i, a) in items.iter().enumerate() {
            for (j, b) in items.iter().enumerate() {
                let is_before = (a.place.0, a.place.1, i) < (b.place.0, b.place.1, j);
                if !is_before || a.body == b.body || !self.meet(a, b) {
                    continue;
                }
                spacing.keep(a.body, b.body, self.distance(a, b) + a.offset - b.offset);
            }
        }
        // A link turns once it is clear of what is drawn at its end.
        for (link, (edge, runs)) in self.diagram.edges().zip(&runs).enumerate() {
            for (end, node, run) in
                [(0, edge.from, runs.get(..2)), (1, edge.to, runs.len().checked_sub(2).map(|at| &runs[at..]))]
            {
                let Some(pair) = run else { continue };
                let (&Run::Upright(strand), Endpoint::Node(node)) = (&pair[1 - end], node) else { continue };
                let (own, turn) = (&items[node], &items[first_strand + strand]);
                let reach = own.sides.0 + self.needs.ends.straight(link, end) + SHAFT + BEND_RADIUS;
                if self.side(link, end) == Side::Right {
                    spacing.keep(own.body, turn.body, reach + own.offset - turn.offset);
                } else {
                    spacing.keep(turn.body, own.body, reach + turn.offset - own.offset);
                }
            }
        }
        spacing.close();
        let mut held: Vec<(usize, f64)> = items.iter().map(|item| (item.body, item.offset)).collect();
        if is_centered {
            for family in self.families() {
                self.center(&family, &mut spacing, &mut held, |node| items[node].sides.0)?;
            }
        }
        if (0..bodies.len()).any(|body| spacing.least(body, body) > 1e-6) {
            return None;
        }
        let mut xs = self.positions(layout, &items, &held, &runs, first_strand, &spacing);
        if straighten(&runs, &xs[first_strand..], &mut held, first_strand, &mut spacing) {
            xs = self.positions(layout, &items, &held, &runs, first_strand, &spacing);
        }
        Some(self.moved(layout, &runs, &xs, first_strand))
    }

    /// Whether two things share some height.
    fn meet(&self, a: &Item, b: &Item) -> bool {
        let shared = a.y.1.min(b.y.1) - a.y.0.max(b.y.0);
        match (a.kind, b.kind) {
            // A child can stand right under the trunk.
            (Kind::Link(one), Kind::Link(other)) if one == other || self.needs.trunks.join(one, other) => shared > 1.0,
            _ => shared > -NEAR,
        }
    }

    /// Each element with the last row under it, from the deepest ones. The trunk goes through the rows before.
    fn families(&self) -> Vec<(NodeId, Vec<NodeId>)> {
        let hierarchy = &self.needs.hierarchy;
        let family = |parent: NodeId| {
            let mut children = hierarchy.children[parent].clone();
            children.sort_by_key(|&child| self.grid.nodes[child].x.first);
            let last = children.iter().map(|&child| self.row(child)).max()?;
            children.retain(|&child| self.row(child) == last);
            (children.len() > 1).then_some((parent, children))
        };
        let mut families: Vec<_> = (0..hierarchy.children.len()).filter_map(family).collect();
        families.sort_by_key(|(parent, _)| std::cmp::Reverse(self.row(*parent)));
        families
    }

    /// Brings the children as close as they can be, with their parent in the middle.
    fn center(
        &self,
        (parent, children): &(NodeId, Vec<NodeId>),
        spacing: &mut Spacing,
        held: &mut [(usize, f64)],
        sides: impl Fn(NodeId) -> f64,
    ) -> Option<()> {
        let least = |a: NodeId, b: NodeId, spacing: &Spacing, held: &[(usize, f64)]| {
            spacing.least(held[a].0, held[b].0) + held[b].1 - held[a].1
        };
        let is_free = |(at, &child): (usize, &NodeId)| {
            children[..at].iter().chain([parent]).all(|&other| held[other].0 != held[child].0)
        };
        if !children.iter().enumerate().all(is_free) {
            // Something else already holds some of them together.
            return None;
        }
        let mut xs: Vec<f64> = vec![0.0];
        for (at, &child) in children.iter().enumerate().skip(1) {
            let reach = |(x, &before): (&f64, &NodeId)| x + least(before, child, spacing, held);
            xs.push(xs.iter().zip(&children[..at]).map(reach).fold(0.0, f64::max).ceil());
        }
        let last = xs.len() - 1;
        // Under other rows, the way of the trunk goes on between the two halves.
        let is_split =
            children.len() < self.needs.hierarchy.children[*parent].len() && children.len().is_multiple_of(2);
        if is_split {
            let half = children.len() / 2;
            let missing = (sides(children[half - 1]) + 2.0 * BESIDE_LINK + sides(children[half]) - xs[half]
                + xs[half - 1])
                .max(0.0);
            xs[half..].iter_mut().for_each(|x| *x += missing);
        }
        let nearest = (1..last).filter(|_| !is_split).min_by(|&a, &b| {
            let far = |at: usize| (2.0 * xs[at] - xs[last]).abs();
            far(a).total_cmp(&far(b))
        });
        if let Some(middle) = nearest.filter(|&at| (2.0 * xs[at] - xs[last]).abs() < 2.0 * NEARLY_CENTERED) {
            let excess = 2.0 * xs[middle] - xs[last];
            // Push away what stands after the shorter half.
            let from = if excess > 0.0 { middle + 1 } else { middle };
            let by = excess.abs();
            xs[from..].iter_mut().for_each(|x| *x += by);
        }
        let axis = xs[last] / 2.0;
        for (&child, x) in children.iter().zip(xs) {
            let (moved, kept) = (held[child], held[*parent]);
            // Where the origin of the first body is, seen from the second one.
            let shift = kept.1 + x - axis - moved.1;
            spacing.merge(kept.0, moved.0, shift);
            held.iter_mut().filter(|own| own.0 == moved.0).for_each(|own| *own = (kept.0, own.1 + shift));
        }
        (spacing.least(held[*parent].0, held[*parent].0) <= 1e-6).then_some(())
    }

    /// Chooses a place for each body, within the narrowest drawing: near the ones it is linked to.
    fn positions(
        &self,
        layout: &Layout,
        items: &[Item],
        held: &[(usize, f64)],
        runs: &[Vec<Run>],
        first_strand: usize,
        spacing: &Spacing,
    ) -> Vec<f64> {
        let mut bodies: Vec<usize> = held.iter().map(|own| own.0).collect();
        bodies.sort_unstable();
        bodies.dedup();
        // How far the first and the last thing of each body reach.
        let reach = |body: usize| {
            let own = items.iter().zip(held).filter(|(_, own)| own.0 == body);
            own.fold((0.0_f64, 0.0_f64), |(left, right), (item, own)| {
                (left.max(item.sides.0 - own.1), right.max(item.sides.1 + own.1))
            })
        };
        let reaches: Vec<(f64, f64)> = bodies.iter().map(|&body| reach(body)).collect();
        // From the left edge of the drawing to each body, and from there to its right edge.
        let from_left = |b: usize| {
            let far = |(i, &a): (usize, &usize)| reaches[i].0 + spacing.least(a, bodies[b]);
            bodies.iter().enumerate().map(far).fold(reaches[b].0, f64::max)
        };
        let to_right = |a: usize| {
            let far = |(i, &b): (usize, &usize)| spacing.least(bodies[a], b) + reaches[i].1;
            bodies.iter().enumerate().map(far).fold(reaches[a].1, f64::max)
        };
        let lows: Vec<f64> = (0..bodies.len()).map(from_left).collect();
        let highs: Vec<f64> = (0..bodies.len()).map(to_right).collect();
        let width = lows.iter().zip(&highs).map(|(low, high)| low + high).fold(0.0, f64::max);

        // The flat runs pull their two ends together.
        let mut pulls: Vec<(usize, usize)> = Vec::new();
        for (edge, runs) in self.diagram.edges().zip(runs) {
            let node = |end: Endpoint| match end {
                Endpoint::Node(node) => Some(node),
                Endpoint::Group(_) => None,
            };
            let stop = |at: Option<&Run>, end: Endpoint| match at {
                Some(Run::Upright(strand)) => Some(first_strand + strand),
                _ => node(end),
            };
            for at in (0..runs.len()).filter(|&at| matches!(runs[at], Run::Flat(_))) {
                let before = stop(at.checked_sub(1).map(|at| &runs[at]), edge.from);
                pulls.extend(before.zip(stop(runs.get(at + 1), edge.to)));
            }
        }
        let size = |body: usize| (0..layout.nodes.len()).filter(|&node| held[node].0 == body).count();
        let frame = |body: usize| {
            let own = items.iter().zip(held).filter(|(_, own)| own.0 == body);
            own.into_iter().find_map(|(item, _)| match item.kind {
                Kind::FrameStart(group) => Some((group, true)),
                Kind::FrameEnd(group) => Some((group, false)),
                _ => None,
            })
        };
        let mut placed: Vec<Option<f64>> = vec![None; spacing.count];
        for _ in 0..bodies.len() {
            let wishes = |body: usize| -> Vec<f64> {
                let wish = |&(a, b): &(usize, usize)| {
                    let (own, other) = if held[a].0 == body { (a, b) } else { (b, a) };
                    let at = placed[held[other].0].filter(|_| held[own].0 == body)?;
                    Some(at + held[other].1 - held[own].1)
                };
                pulls.iter().filter_map(wish).collect()
            };
            // The frames come last, the ones inside the others first.
            let next = (0..bodies.len()).filter(|&at| placed[bodies[at]].is_none()).max_by_key(|&at| {
                let depth = frame(bodies[at]).map_or(usize::MAX, |(group, _)| self.diagram.group_depth(group));
                (depth, wishes(bodies[at]).len(), size(bodies[at]), std::cmp::Reverse(at))
            });
            let at = next.expect("one body is left");
            let body = bodies[at];
            let known = || bodies.iter().filter_map(|&other| Some((other, placed[other]?)));
            let low = known().map(|(other, x)| x + spacing.least(other, body)).fold(lows[at], f64::max);
            let high = known().map(|(other, x)| x - spacing.least(body, other)).fold(width - highs[at], f64::min);
            let mut wishes = wishes(body);
            wishes.sort_by(f64::total_cmp);
            let wish = if let Some((_, is_start)) = frame(body) {
                // As close as possible to what it holds.
                if is_start { high } else { low }
            } else if wishes.is_empty() {
                f64::midpoint(low, high)
            } else {
                f64::midpoint(wishes[(wishes.len() - 1) / 2], wishes[wishes.len() / 2])
            };
            placed[body] = Some(wish.round().min(high).max(low));
        }
        held.iter().map(|&(body, offset)| placed[body].unwrap_or(0.0) + offset).collect()
    }

    /// Draws everything again from where each item stands.
    fn moved(&self, layout: &Layout, runs: &[Vec<Run>], xs: &[f64], first_strand: usize) -> Layout {
        let mut moved = layout.clone();
        for (node, rect) in moved.nodes.iter_mut().enumerate() {
            rect.x = xs[node] - rect.width / 2.0;
        }
        for (group, frame) in moved.groups.iter_mut().enumerate() {
            let left = layout.nodes.len() + 2 * group;
            (frame.x, frame.width) = (xs[left], xs[left + 1] - xs[left]);
        }
        let right = moved.nodes.iter().chain(&moved.groups).map(|rect| rect.right()).fold(0.0, f64::max);
        moved.size.width = xs[first_strand..].iter().copied().fold(right, f64::max);
        let boundary = |end: Endpoint, side: Side, across: f64| match end {
            Endpoint::Node(node) => shapes::attach(&self.diagram.nodes[node], moved.nodes[node], side, across, true),
            Endpoint::Group(group) => shapes::on_side(moved.groups[group], side, across),
        };
        let across = |run: &Run| match run {
            Run::Upright(strand) => xs[first_strand + strand],
            Run::Flat(y) => *y,
        };
        let links = self.diagram.edges().zip(runs).enumerate().map(|(link, (edge, runs))| {
            let mut points = vec![boundary(edge.from, self.side(link, 0), across(&runs[0]))];
            for pair in runs.windows(2) {
                let is_flat = matches!(pair[0], Run::Flat(_));
                let (a, b) = (across(&pair[0]), across(&pair[1]));
                points.push(if is_flat { Point::new(b, a) } else { Point::new(a, b) });
            }
            points.push(boundary(edge.to, self.side(link, 1), across(&runs[runs.len() - 1])));
            straight(&mut points);
            points
        });
        moved.links = links.collect();
        moved.crossings = crossings(&moved.links, &self.needs.trunks);
        moved
    }
}

/// Removes the points where a line goes straight on.
fn straight(points: &mut Vec<Point>) {
    let mut at = 1;
    while at + 1 < points.len() {
        let [before, point, after] = [points[at - 1], points[at], points[at + 1]];
        let is_on = |of: fn(Point) -> f64| (of(before) - of(point)).abs() < 0.5 && (of(after) - of(point)).abs() < 0.5;
        if is_on(|point| point.x) || is_on(|point| point.y) {
            points.remove(at);
        } else {
            at += 1;
        }
    }
}

/// Holds together the upright parts of a link that barely turns between them, when nothing prevents it. Returns
/// whether something changed.
fn straighten(
    runs: &[Vec<Run>],
    xs: &[f64],
    held: &mut [(usize, f64)],
    first_strand: usize,
    spacing: &mut Spacing,
) -> bool {
    let mut has_changed = false;
    for three in runs.iter().flat_map(|runs| runs.windows(3)) {
        let &[Run::Upright(a), Run::Flat(_), Run::Upright(b)] = three else { continue };
        let (kept, moved) = (held[first_strand + a], held[first_strand + b]);
        if kept.0 == moved.0 || (xs[a] - xs[b]).abs() >= NEARLY_CENTERED {
            continue;
        }
        let shift = kept.1 - moved.1;
        if spacing.least(kept.0, moved.0) > shift + 1e-6 || spacing.least(moved.0, kept.0) > 1e-6 - shift {
            continue;
        }
        spacing.merge(kept.0, moved.0, shift);
        held.iter_mut().filter(|own| own.0 == moved.0).for_each(|own| *own = (kept.0, own.1 + shift));
        has_changed = true;
    }
    has_changed
}

/// Makes two items move together, `offset` apart. Fails when they already do with another distance.
fn attach(items: &mut [Item], base: usize, other: usize, offset: f64) -> Option<()> {
    let ((body, start), (moved, own)) =
        ((items[base].body, items[base].offset), (items[other].body, items[other].offset));
    let shift = start + offset - own;
    if body == moved {
        return (shift.abs() < 0.5).then_some(());
    }
    for item in items.iter_mut().filter(|item| item.body == moved) {
        item.body = body;
        item.offset += shift;
    }
    Some(())
}

/// The least distance between every two bodies, through all the others.
struct Spacing {
    count: usize,
    distances: Vec<f64>,
}

impl Spacing {
    fn new(count: usize) -> Self {
        Self { count, distances: vec![f64::NEG_INFINITY; count * count] }
    }

    fn least(&self, a: usize, b: usize) -> f64 {
        self.distances[a * self.count + b]
    }

    fn keep(&mut self, a: usize, b: usize, distance: f64) {
        let known = &mut self.distances[a * self.count + b];
        *known = known.max(distance);
    }

    fn close(&mut self) {
        for through in 0..self.count {
            self.pass(through);
        }
    }

    /// Takes the distances that go through a body into account.
    fn pass(&mut self, through: usize) {
        for a in 0..self.count {
            let first = self.least(a, through);
            if first == f64::NEG_INFINITY {
                continue;
            }
            for b in 0..self.count {
                self.keep(a, b, first + self.least(through, b));
            }
        }
    }

    /// Fixes `moved` at `shift` from `kept`, which now stands for both.
    fn merge(&mut self, kept: usize, moved: usize, shift: f64) {
        for other in 0..self.count {
            self.keep(other, kept, self.least(other, moved) - shift);
            self.keep(kept, other, shift + self.least(moved, other));
        }
        self.pass(kept);
        for other in 0..self.count {
            self.distances[other * self.count + moved] = f64::NEG_INFINITY;
            self.distances[moved * self.count + other] = f64::NEG_INFINITY;
        }
    }
}
