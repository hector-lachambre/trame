//! The tracks a composition is made of.
//!
//! Cells hold nodes, lanes hold the links that run between them. A channel, the space between two
//! cells, is a single lane until a group frame passes through it: each frame splits the channel in
//! two, so a link always has a lane on either side of a frame and never runs along it.

use super::lanes;
use super::profile::Flow;
use crate::model::{Cells, Diagram, GroupId, NodeId};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Track {
    Cell,
    /// `channel` counts from 0, before the first cell. A lane that touches a frame from the inside knows
    /// how many levels of groups this frame holds.
    Lane {
        channel: usize,
        frame: Option<usize>,
    },
}

/// First and last track of an element, both included.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Range {
    pub first: usize,
    pub last: usize,
}

impl Range {
    pub fn middle(self) -> usize {
        usize::midpoint(self.first, self.last)
    }
}

#[derive(Debug, Clone)]
pub struct Axis {
    pub tracks: Vec<Track>,
    pub cells: usize,
    cell_tracks: Vec<usize>,
    pub groups: Vec<Range>,
}

impl Axis {
    /// `groups` gives the first and last cell of each group, `inside(a, b)` whether `a` is nested in `b`, `joined`
    /// whether the groups touch each other and the edges of the drawing, as the lanes of a swimlane do.
    fn new(
        cells: usize,
        groups: &[(usize, usize)],
        heights: &[usize],
        inside: impl Fn(GroupId, GroupId) -> bool,
        joined: bool,
    ) -> Self {
        let rank = |same_side: &dyn Fn(GroupId) -> bool| -> Vec<usize> {
            let mut ranks = vec![0; groups.len()];
            // Nested groups are declared after the group that holds them, so walk backwards.
            for g in (0..groups.len()).rev().filter(|&g| same_side(g)) {
                let nested = (0..groups.len()).filter(|&inner| same_side(inner) && inside(inner, g));
                ranks[g] = 1 + nested.map(|inner| ranks[inner]).max().unwrap_or(0);
            }
            ranks
        };
        let mut tracks = Vec::new();
        let mut cell_tracks = Vec::new();
        let mut ranges = vec![Range { first: 0, last: 0 }; groups.len()];
        for channel in 0..=cells {
            let closing = rank(&|g| groups[g].1 + 1 == channel);
            let opening = rank(&|g| groups[g].0 == channel);
            let after = closing.iter().copied().max().unwrap_or(0);
            let before = opening.iter().copied().max().unwrap_or(0);
            let start = tracks.len();
            let is_shared = |lane: &usize| joined && *lane == after && after + before > 0;
            for lane in (0..=after + before).filter(|lane| !is_shared(lane)) {
                // The frames on this rank close when the lane comes before the open one, and open after it.
                let (ranks, rank) =
                    if lane < after { (&closing, lane + 1) } else { (&opening, after + before + 1 - lane) };
                let touching = (0..groups.len()).filter(|&g| lane != after && ranks[g] == rank);
                tracks.push(Track::Lane { channel, frame: touching.map(|g| heights[g]).max() });
            }
            for g in 0..groups.len() {
                if closing[g] > 0 {
                    ranges[g].last = start + closing[g] - 1;
                }
                if opening[g] > 0 {
                    ranges[g].first = tracks.len() - opening[g];
                }
            }
            if channel < cells {
                cell_tracks.push(tracks.len());
                tracks.push(Track::Cell);
            }
        }
        Self { tracks, cells, cell_tracks, groups: ranges }
    }

    pub fn cell(&self, cell: usize) -> usize {
        self.cell_tracks[cell]
    }

    pub fn span(&self, first: usize, last: usize) -> Range {
        Range { first: self.cell(first), last: self.cell(last) }
    }

    pub fn is_cell(&self, track: usize) -> bool {
        self.tracks[track] == Track::Cell
    }
}

/// Horizontal and vertical ranges of tracks covered by an element.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Area {
    pub x: Range,
    pub y: Range,
}

#[derive(Debug, Clone)]
pub struct TrackGrid {
    pub x: Axis,
    pub y: Axis,
    pub nodes: Vec<Area>,
    /// The tracks of each phase, along the process.
    pub phases: Vec<Range>,
    /// The way a swimlane reads.
    pub flow: Option<Flow>,
}

impl TrackGrid {
    pub fn new(diagram: &Diagram, cells: &[Cells]) -> Self {
        let bounds = cells.iter().copied().reduce(Cells::union).expect("a diagram has at least one node");
        let flow = lanes::flow_of(diagram, cells);
        let frame = |group: GroupId| {
            let held = group_cells(diagram, cells, group);
            match flow {
                None => held,
                // A lane goes from one end of the process to the other.
                Some(Flow::Rightward) => Cells { left: 0, right: bounds.right, ..held },
                Some(Flow::Downward) => Cells { top: 0, bottom: bounds.bottom, ..held },
            }
        };
        let frames: Vec<Cells> = (0..diagram.groups.len()).map(frame).collect();
        let inside = |inner: GroupId, outer: GroupId| {
            inner != outer && diagram.ancestors(Some(inner)).any(|ancestor| ancestor == outer)
        };
        let columns: Vec<_> = frames.iter().map(|f| (f.left, f.right)).collect();
        let rows: Vec<_> = frames.iter().map(|f| (f.top, f.bottom)).collect();
        let heights: Vec<usize> = (0..diagram.groups.len()).map(|g| diagram.group_height(g)).collect();
        let x = Axis::new(bounds.right + 1, &columns, &heights, inside, flow.is_some());
        let y = Axis::new(bounds.bottom + 1, &rows, &heights, inside, flow.is_some());
        let phases = flow.map_or(Vec::new(), |flow| {
            let axis = if flow == Flow::Rightward { &x } else { &y };
            lanes::phase_steps(diagram, cells, flow).into_iter().map(|(first, last)| axis.span(first, last)).collect()
        });
        let nodes = cells.iter().map(|c| Area { x: x.span(c.left, c.right), y: y.span(c.top, c.bottom) }).collect();
        Self { x, y, nodes, phases, flow }
    }

    pub fn group(&self, group: GroupId) -> Area {
        Area { x: self.x.groups[group], y: self.y.groups[group] }
    }

    /// The tracks that an element keeps the links out of. One that keeps its own size in the middle of several cells
    /// leaves the outer ones free.
    pub fn body(&self, node: NodeId, keeps_own_size: bool) -> Area {
        let Area { x, y } = self.nodes[node];
        let inner = |range: Range| match keeps_own_size && range.first < range.last {
            true => Range { first: range.first + 1, last: range.last - 1 },
            false => range,
        };
        Area { x: inner(x), y: inner(y) }
    }
}

/// The block of cells a group frames.
pub fn group_cells(diagram: &Diagram, cells: &[Cells], group: GroupId) -> Cells {
    cells
        .iter()
        .enumerate()
        .filter(|(node, _)| diagram.group_contains(group, *node))
        .map(|(_, cells)| *cells)
        .reduce(Cells::union)
        .expect("the parser refuses empty groups")
}
