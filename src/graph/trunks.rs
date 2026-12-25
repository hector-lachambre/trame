//! Links that merge: those that reach the same element under the same symbol share one line, as a tree does with its
//! trunk. The elements they come from stand in rows under it.

use crate::model::{Diagram, Edge, NodeId};
use crate::shapes;

use super::families::node_links;

/// Elements in a single row under the one they come from. Past that, they take several rows.
const ROW: usize = 5;
/// Width over height of the rows, in cells.
const SPREAD: f64 = 1.6;

/// Whether a link is a branch of a trunk.
pub fn is_branch(diagram: &Diagram, edge: &Edge) -> bool {
    diagram.kind.traits.trunk.is_some_and(|tip| edge.points_with(tip))
}

/// Whether a link can end on the line of another one: a decision has a single point on each side, and what arrives
/// there from several elements reads as one way in. A link with a text keeps a line of its own.
fn can_merge(diagram: &Diagram, edge: &Edge) -> bool {
    shapes::is_decision(diagram, edge.to) && edge.label.is_none() && !edge.both_ways
}

/// The links that share a line, each group named after its first link.
#[derive(Debug, Clone)]
pub struct Trunks {
    /// The branches of a trunk, which always join.
    branches: Vec<Option<usize>>,
    /// The links that join when they arrive by the same side.
    merges: Vec<Option<usize>>,
}

impl Trunks {
    pub fn new(diagram: &Diagram) -> Self {
        let edges: Vec<&Edge> = diagram.edges().collect();
        let groups = |takes: fn(&Diagram, &Edge) -> bool| {
            let first = |edge: &&Edge| {
                let is_same = |other: &&Edge| {
                    (other.to, other.dashed, other.change) == (edge.to, edge.dashed, edge.change)
                        && takes(diagram, other)
                };
                edges.iter().position(is_same).filter(|_| takes(diagram, edge))
            };
            edges.iter().map(first).collect()
        };
        Self { branches: groups(is_branch), merges: groups(can_merge) }
    }

    /// The trunk that a link is a branch of.
    pub fn of(&self, link: usize) -> Option<usize> {
        self.branches[link]
    }

    /// Whether two links are branches of the same trunk.
    pub fn are_branches(&self, a: usize, b: usize) -> bool {
        self.branches[a].is_some() && self.branches[a] == self.branches[b]
    }

    /// Whether two links share the parts of their ways that run together.
    pub fn join(&self, a: usize, b: usize) -> bool {
        self.are_branches(a, b) || (self.merges[a].is_some() && self.merges[a] == self.merges[b])
    }
}

/// The element that each one stands under, and those that stand under it. Of several ones, the element follows the
/// lowest, so that the others are above it too, then the one with the most children.
#[derive(Debug, Clone)]
pub struct Hierarchy {
    pub parents: Vec<Option<NodeId>>,
    pub children: Vec<Vec<NodeId>>,
}

/// Where the members of a family stand from each other: the first and the last column of each one, and its row.
#[derive(Debug, Clone)]
pub struct Arrangement {
    pub places: Vec<(NodeId, (i32, i32), i32)>,
    pub width: i32,
    pub height: i32,
    /// Twice the column of the parent, which can stand between two of them.
    axis: i32,
}

/// How many elements stand above each one. The parser refuses the cycles.
fn levels(count: usize, branches: &[(NodeId, NodeId)]) -> Vec<usize> {
    let mut levels = vec![0; count];
    for _ in 0..count {
        for &(child, parent) in branches {
            levels[child] = levels[child].max(levels[parent] + 1);
        }
    }
    levels
}

impl Hierarchy {
    pub fn new(diagram: &Diagram) -> Self {
        let count = diagram.nodes.len();
        let links = node_links(diagram);
        let branches: Vec<(NodeId, NodeId)> = (links.iter().zip(diagram.edges()))
            .filter(|(_, edge)| is_branch(diagram, edge))
            .map(|(&link, _)| link)
            .collect();
        let levels = levels(count, &branches);
        let size = |parent: NodeId| branches.iter().filter(|link| link.1 == parent).count();
        let parent = |child: NodeId| {
            let own = branches.iter().filter(|link| link.0 == child).map(|link| link.1);
            own.enumerate()
                .max_by_key(|&(index, parent)| (levels[parent], size(parent), std::cmp::Reverse(index)))
                .map(|(_, parent)| parent)
        };
        let parents: Vec<Option<NodeId>> = (0..count).map(parent).collect();
        let children = |parent| (0..count).filter(|&child| parents[child] == Some(parent)).collect();
        Self { children: (0..count).map(children).collect(), parents }
    }

    pub fn is_flat(&self) -> bool {
        self.parents.iter().all(Option::is_none)
    }

    pub fn root(&self, node: NodeId) -> NodeId {
        std::iter::successors(Some(node), |&node| self.parents[node]).last().expect("the element itself")
    }

    /// Places an element above its children, in the order of `children`.
    pub fn arrange(&self, node: NodeId, children: &[Vec<NodeId>]) -> Arrangement {
        let families: Vec<Arrangement> = children[node].iter().map(|&child| self.arrange(child, children)).collect();
        let total: i32 = families.iter().map(|family| family.width).sum();
        if families.is_empty() {
            return Arrangement { places: vec![(node, (0, 0), 0)], width: 1, height: 1, axis: 0 };
        }
        let has_leaves_only = families.iter().all(|family| family.height == 1);
        let mut placed: Vec<(NodeId, (i32, i32), i32)> = Vec::new();
        let mut put = |family: &Arrangement, left: i32, top: i32| {
            let places = family.places.iter();
            placed.extend(places.map(|&(node, columns, row)| (node, (columns.0 + left, columns.1 + left), row + top)));
        };
        if families.len() <= ROW || (!has_leaves_only && total <= 2 * ROW as i32) {
            let (mut left, mut top) = (0, 1);
            let mut axes = Vec::new();
            for family in &families {
                put(family, left, top);
                axes.push(family.axis + 2 * left);
                left += family.width;
            }
            top += families.iter().map(|family| family.height).max().unwrap_or(0);
            let axis = i32::midpoint(axes[0], axes[axes.len() - 1]);
            placed.push((node, (axis / 2, (axis + 1) / 2), 0));
            return Arrangement { places: placed, width: left, height: top, axis };
        }
        // Several rows, whose halves leave a way between them for the trunk.
        let half = ((SPREAD * f64::from(total)).sqrt() / 2.0).ceil() as i32;
        let half = families.iter().map(|family| family.width).fold(half, i32::max);
        let mut top = 1;
        let mut rest = families.as_slice();
        while !rest.is_empty() {
            let mut height = 0;
            let mut take = || {
                let mut width = 0;
                let fits = |family: &&Arrangement| {
                    width += family.width;
                    width <= half
                };
                let (taken, others) = rest.split_at(rest.iter().take_while(fits).count());
                rest = others;
                height = taken.iter().map(|family| family.height).fold(height, i32::max);
                (taken, taken.iter().map(|family| family.width).sum::<i32>())
            };
            let ((before, width), (after, _)) = (take(), take());
            // A last row that is not full stays in the middle.
            let mut left = if after.is_empty() { half - (width + 1) / 2 } else { half - width };
            for family in before.iter().chain(after) {
                put(family, left, top);
                left += family.width;
            }
            top += height;
        }
        placed.push((node, (half - 1, half), 0));
        Arrangement { places: placed, width: 2 * half, height: top, axis: 2 * half - 1 }
    }
}
