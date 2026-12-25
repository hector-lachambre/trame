//! From top to bottom: the boxes of a level share a line, and the leaves of a box hang from it in a list.

use super::content::{Content, LEAF_ICON_ROOM};
use super::fork::{Arm, Piece, fork, line_up};
use super::{Align, Fit, Layout, Place};
use crate::geometry::{Point, Rect, Size};
use crate::graph::Flow;
use crate::kinds::nesting::Nesting;
use crate::model::NodeId;
use crate::shapes::ceil8;

/// Between two levels of boxes, and from a box to the line across.
const LEVEL_GAP: f64 = 80.0;
const TRUNK: f64 = 40.0;
const RADIUS: f64 = 24.0;
/// Between two neighbours.
const GAP: f64 = 40.0;
/// Between a box and a trunk that is not in its middle.
const CORNER: f64 = 40.0;
/// Clear space beside a box with a list, and beside the texts of a list.
const BOX_MARGIN: f64 = 48.0;
const TEXT_MARGIN: f64 = 8.0;

/// From the start of a trunk to its first row, between two rows, and before a last leaf in the middle.
const FIRST_ROW: f64 = 44.0;
const ROW_GAP: f64 = 32.0;
const TAIL_GAP: f64 = 44.0;
/// Between a box and its only leaf.
const ONLY_LEAF_GAP: f64 = 64.0;
/// From a trunk to a text beside it, the link up to it, and how it turns.
const BESIDE: f64 = 48.0;
const REACH: f64 = 32.0;
const TURN: f64 = 20.0;
/// Between a link and a text, or the outline of a box.
const TEXT_TOUCH: f64 = 16.0;
const BOX_TOUCH: f64 = 1.0;
/// Up to this number, leaves stay on one side of their trunk.
const ONE_SIDE: usize = 3;
/// Longer lists would leave the page anyway.
const MOST_ROWS: usize = 48;
/// With fewer leaves for each, two trunks would be mostly links.
const LEAST_SHARE: usize = 4;

/// What stands side by side under an element.
enum Unit<'t> {
    Branch(NodeId),
    Leaf(NodeId),
    /// Leaves on both sides of a trunk.
    List(&'t [NodeId]),
}

/// What an element holds, and where.
enum Family<'t> {
    None,
    /// Its only leaf, in the middle.
    Leaf(NodeId),
    /// A list whose trunk starts from the box, at this distance on the left of its middle.
    List(List, f64),
    /// Units on a line across, each with its axis.
    Row(Vec<(Unit<'t>, f64)>),
}

/// The leaves of a trunk, from top to bottom.
struct List {
    rows: Vec<Vec<(NodeId, Align)>>,
    /// Room for the icons on each side.
    icon_rooms: (f64, f64),
    /// Width of the texts on each side.
    widths: (f64, f64),
}

impl List {
    fn new(leaves: &[NodeId], contents: &[Content], is_one_sided: bool) -> Self {
        let mut rows: Vec<Vec<(NodeId, Align)>> = if is_one_sided {
            leaves.iter().map(|&leaf| vec![(leaf, Align::Start)]).collect()
        } else {
            leaves.chunks(2).map(|pair| pair.iter().copied().zip([Align::End, Align::Start]).collect()).collect()
        };
        if let Some([(_, align @ Align::End)]) = rows.last_mut().map(Vec::as_mut_slice) {
            *align = Align::Middle;
        }
        let side = |wanted: Align| {
            let held = rows.iter().flatten().filter(|(_, align)| *align == wanted);
            let held: Vec<&Content> = held.map(|&(leaf, _)| &contents[leaf]).collect();
            let icon = if held.iter().any(|leaf| leaf.node.icon.is_some()) { LEAF_ICON_ROOM } else { 0.0 };
            (icon, held.iter().map(|leaf| ceil8(leaf.width + icon)).fold(0.0, f64::max))
        };
        let (left, right) = (side(Align::End), side(Align::Start));
        Self { icon_rooms: (left.0, right.0), widths: (left.1, right.1), rows }
    }

    /// How far the texts go on both sides of the trunk.
    fn reach(&self, contents: &[Content]) -> f64 {
        let tail = self.rows.last().filter(|row| row[0].1 == Align::Middle);
        let tail = tail.map_or(0.0, |row| middle_width(&contents[row[0].0]) / 2.0);
        (BESIDE + self.widths.0.max(self.widths.1)).max(tail) + TEXT_MARGIN
    }
}

/// Room of a leaf in the middle, with its icon.
fn middle_width(leaf: &Content) -> f64 {
    ceil8(leaf.width + middle_icon(leaf))
}

fn middle_icon(leaf: &Content) -> f64 {
    if leaf.node.icon.is_some() { LEAF_ICON_ROOM } else { 0.0 }
}

/// How many trunks a list needs to have at most this number of rows.
fn trunks(leaves: usize, rows: usize) -> usize {
    let most = (leaves / LEAST_SHARE).max(1);
    (1..most).find(|trunks| leaves.div_ceil(*trunks).div_ceil(2) <= rows).unwrap_or(most)
}

/// The largest share comes first.
fn shares(leaves: &[NodeId], count: usize) -> impl Iterator<Item = &[NodeId]> {
    let (least, more) = (leaves.len() / count, leaves.len() % count);
    let start = move |at: usize| at * least + at.min(more);
    (0..count).map(move |at| &leaves[start(at)..start(at + 1)])
}

/// A layout for each number of rows that the longest list can have. They are made one at a time: together, those of a very
/// wide tree would not fit in memory.
pub fn arrange<'c>(tree: &Nesting, contents: &'c [Content<'c>], fit: Fit) -> impl Iterator<Item = Layout<'c>> {
    let is_mixed = |children: &Vec<NodeId>| {
        children.iter().any(|&child| tree.is_leaf(child)) && children.iter().any(|&child| !tree.is_leaf(child))
    };
    let longest = |children: &Vec<NodeId>| {
        children.chunk_by(|&a, &b| tree.is_leaf(a) && tree.is_leaf(b)).map(<[_]>::len).max().unwrap_or(1)
    };
    let most = tree.children.iter().map(longest).max().unwrap_or(1);
    let most = if fit == Fit::Usual { most.div_ceil(2) } else { most }.min(MOST_ROWS);
    let sharing: &[bool] = if tree.children.iter().any(is_mixed) { &[false, true] } else { &[false] };
    let choices = (1..=most).flat_map(|rows| sharing.iter().map(move |&is_shared| (rows, is_shared)));
    choices.map(move |(rows, is_shared)| Arranger::new(tree, contents, fit, rows, is_shared).arrange())
}

struct Arranger<'t, 'c> {
    tree: &'t Nesting<'t>,
    contents: &'c [Content<'c>],
    fit: Fit,
    /// The most that a list can have.
    rows: usize,
    /// Whether leaves share a trunk even beside a branch.
    is_shared: bool,
    /// Width and height of the boxes of each level, and the line that their middles share.
    widths: Vec<f64>,
    heights: Vec<f64>,
    lines: Vec<f64>,
    places: Vec<Option<Place>>,
    pieces: Vec<Piece>,
}

impl<'t, 'c> Arranger<'t, 'c> {
    fn new(tree: &'t Nesting<'t>, contents: &'c [Content<'c>], fit: Fit, rows: usize, is_shared: bool) -> Self {
        let is_box = |id: NodeId| !tree.is_leaf(id);
        let mut widths = tree.largest(is_box, |id| contents[id].width);
        // The root and its branches share a measure.
        if let [root, first, ..] = widths.as_mut_slice() {
            let widest = root.max(*first);
            (*root, *first) = (widest, widest);
        }
        // A leaf beside boxes is level with them, however long its text is.
        let is_beside_boxes = |id: NodeId| {
            tree.nodes[id].holder.is_some_and(|holder| tree.children[holder].iter().any(|&child| is_box(child)))
        };
        let heights = tree.largest(is_box, |id| contents[id].height);
        let ranks = tree.largest(|id| is_box(id) || is_beside_boxes(id), |id| contents[id].height);
        let mut top = 0.0;
        let mut lines = Vec::new();
        for (box_height, rank) in heights.iter().zip(&ranks) {
            lines.push(top + rank / 2.0);
            top += (rank + box_height) / 2.0 + LEVEL_GAP;
        }
        let places = vec![None; contents.len()];
        Self { tree, contents, fit, rows, is_shared, widths, heights, lines, places, pieces: Vec::new() }
    }

    fn arrange(mut self) -> Layout<'c> {
        let count = self.contents.len();
        // From the leaves to the root: what each element reaches on both sides of its middle.
        let mut reaches = vec![(0.0, 0.0); count];
        let mut families: Vec<Family> = (0..count).map(|_| Family::None).collect();
        for id in (0..count).rev().filter(|&id| !self.tree.is_leaf(id)) {
            (families[id], reaches[id]) = self.family(id, &reaches);
        }
        let mut middles = vec![reaches[0].0; count];
        for (id, family) in families.iter().enumerate().filter(|&(id, _)| !self.tree.is_leaf(id)) {
            let depth = self.tree.depths[id];
            let center = Point::new(middles[id], self.lines[depth]);
            let area = Rect::centered(center, self.widths[depth], self.heights[depth]);
            self.places[id] = Some(Place { area, align: Align::Middle, icon_room: 0.0, is_tabular: false });
            let start = Point::new(middles[id], area.bottom() + BOX_TOUCH);
            match family {
                Family::None => {}
                Family::Leaf(leaf) => {
                    let top = area.bottom() + ONLY_LEAF_GAP;
                    self.place_in_the_middle(*leaf, middles[id], top);
                    let end = Point::new(middles[id], top - TEXT_TOUCH);
                    self.pieces.push(Piece::line(id, vec![*leaf], start, end));
                }
                Family::List(list, shift) => {
                    self.place_list(id, list, Point::new(start.x - shift, start.y), area.bottom() + FIRST_ROW);
                }
                Family::Row(units) => {
                    for (unit, axis) in units {
                        if let Unit::Branch(child) = unit {
                            middles[*child] = middles[id] + axis;
                        }
                    }
                    self.place_row(id, units, start);
                }
            }
        }
        let places: Vec<Place> = self.places.into_iter().map(|place| place.expect("every element is placed")).collect();
        let height = places.iter().map(|place| place.area.bottom()).fold(0.0, f64::max);
        let size = Size { width: reaches[0].0 + reaches[0].1, height };
        Layout {
            contents: self.contents,
            places,
            pieces: self.pieces,
            size,
            flow: Flow::Downward,
            fit: self.fit,
            is_ambiguous: self.is_shared,
        }
    }

    /// Chooses how an element holds its children, whose own reaches are known.
    fn family(&self, id: NodeId, reaches: &[(f64, f64)]) -> (Family<'t>, (f64, f64)) {
        let children = &self.tree.children[id];
        let half = self.widths[self.tree.depths[id]] / 2.0;
        let is_list = children.iter().all(|&child| self.tree.is_leaf(child));
        match children.as_slice() {
            [] => return (Family::None, (half, half)),
            [leaf] if is_list => {
                let reach = half.max(middle_width(&self.contents[*leaf]) / 2.0 + TEXT_MARGIN);
                return (Family::Leaf(*leaf), (reach, reach));
            }
            _ if is_list && trunks(children.len(), self.rows) == 1 => {
                let is_one_sided = children.len() <= ONE_SIDE || self.fit != Fit::Usual && children.len() <= self.rows;
                let list = List::new(children, self.contents, is_one_sided);
                let shift = if is_one_sided { (half - CORNER).min(ceil8((BESIDE + list.widths.1) / 2.0)) } else { 0.0 };
                let reach = list.reach(self.contents) - shift;
                let reaches = match self.fit {
                    // The boxes of a level are regular, whatever the side of their texts.
                    Fit::Usual => (reach.max(half + BOX_MARGIN), reach.max(half + BOX_MARGIN)),
                    _ if is_one_sided => (half, half.max(reach)),
                    _ => (half.max(reach), half.max(reach)),
                };
                return (Family::List(list, shift), reaches);
            }
            _ => {}
        }
        let units = self.units(children);
        let held: Vec<(f64, f64)> = units
            .iter()
            .map(|unit| match unit {
                Unit::Branch(child) => reaches[*child],
                Unit::Leaf(leaf) => {
                    let reach = middle_width(&self.contents[*leaf]) / 2.0 + TEXT_MARGIN;
                    (reach, reach)
                }
                Unit::List(leaves) => {
                    let reach = List::new(leaves, self.contents, false).reach(self.contents);
                    (reach, reach)
                }
            })
            .collect();
        let axes = line_up(&held, |_| GAP);
        let last = held.len() - 1;
        let reach = (half.max(held[0].0 - axes[0]), half.max(held[last].1 + axes[last]));
        (Family::Row(units.into_iter().zip(axes).collect()), reach)
    }

    /// Neighbouring leaves share a trunk, or a few of them. Beside a branch, it would look like one more element.
    fn units(&self, children: &'t [NodeId]) -> Vec<Unit<'t>> {
        let is_leaf = |id: NodeId| self.tree.is_leaf(id);
        let has_branches = children.iter().any(|&child| !is_leaf(child));
        let mut units = Vec::new();
        for run in children.chunk_by(|&a, &b| is_leaf(a) && is_leaf(b)) {
            match run {
                [only] if is_leaf(*only) => units.push(Unit::Leaf(*only)),
                [only] => units.push(Unit::Branch(*only)),
                _ if has_branches && !self.is_shared => units.extend(run.iter().copied().map(Unit::Leaf)),
                _ => units.extend(shares(run, trunks(run.len(), self.rows)).map(Unit::List)),
            }
        }
        units
    }

    fn place_row(&mut self, id: NodeId, units: &[(Unit, f64)], start: Point) {
        let trunk = start.y - BOX_TOUCH + TRUNK;
        let below = self.tree.depths[id] + 1;
        let has_boxes = units.iter().any(|(unit, _)| matches!(unit, Unit::Branch(_)));
        // Beside boxes, texts are level with the middle of the boxes.
        let line = self.lines[below];
        let mut arms = Vec::new();
        let mut lists = Vec::new();
        for (unit, axis) in units {
            let axis = start.x + axis;
            let (end, to) = match unit {
                Unit::Branch(child) => (line - self.heights[below] / 2.0 - BOX_TOUCH, vec![*child]),
                Unit::Leaf(leaf) => {
                    let top = line - self.contents[*leaf].height / 2.0;
                    self.place_in_the_middle(*leaf, axis, top);
                    (top - TEXT_TOUCH, vec![*leaf])
                }
                Unit::List(leaves) => {
                    let list = List::new(leaves, self.contents, false);
                    let first = self.row_height(&list.rows[0]);
                    let top = if has_boxes { line - first / 2.0 } else { trunk + FIRST_ROW };
                    let end = top + first / 2.0 - TURN;
                    lists.push((list, Point::new(axis, end), top));
                    (end, leaves.to_vec())
                }
            };
            arms.push(Arm { axis, end, to });
        }
        self.pieces.extend(fork(id, Flow::Downward, start.x, (start.y, trunk), &arms, RADIUS));
        for (list, start, top) in lists {
            self.place_list(id, &list, start, top);
        }
    }

    fn row_height(&self, row: &[(NodeId, Align)]) -> f64 {
        row.iter().map(|&(leaf, _)| self.contents[leaf].height).fold(0.0, f64::max)
    }

    /// Places the leaves of `id` on both sides of a trunk that goes down from `start`, with the first row at `top`.
    fn place_list(&mut self, id: NodeId, list: &List, start: Point, mut top: f64) {
        let axis = start.x;
        let mut from = start.y;
        for (at, row) in list.rows.iter().enumerate() {
            let rest = || list.rows[at..].iter().flatten().map(|&(leaf, _)| leaf).collect::<Vec<_>>();
            let height = self.row_height(row);
            if let [(leaf, Align::Middle)] = row[..] {
                let top = if at == 0 { top } else { top - ROW_GAP + TAIL_GAP };
                self.place_in_the_middle(leaf, axis, top);
                let end = Point::new(axis, top - TEXT_TOUCH);
                self.pieces.push(Piece::line(id, vec![leaf], Point::new(axis, from), end));
                return;
            }
            let middle = top + height / 2.0;
            let turn = middle - TURN;
            if turn > from {
                self.pieces.push(Piece::line(id, rest(), Point::new(axis, from), Point::new(axis, turn)));
            }
            for &(leaf, align) in row {
                let (side, width, icon_room) = match align {
                    Align::End => (-1.0, list.widths.0, list.icon_rooms.0),
                    _ => (1.0, list.widths.1, list.icon_rooms.1),
                };
                let content = &self.contents[leaf];
                let area =
                    Rect::centered(Point::new(axis + side * (BESIDE + width / 2.0), middle), width, content.height);
                self.places[leaf] = Some(Place { area, align, icon_room, is_tabular: false });
                let corner = Point::new(axis, middle);
                self.pieces.push(Piece {
                    points: vec![Point::new(axis, turn), corner, Point::new(axis + side * REACH, middle)],
                    radius: TURN,
                    ..Piece::line(id, vec![leaf], corner, corner)
                });
            }
            from = turn;
            top += height + ROW_GAP;
        }
    }

    fn place_in_the_middle(&mut self, leaf: NodeId, axis: f64, top: f64) {
        let content = &self.contents[leaf];
        let width = middle_width(content);
        let area = Rect::new(axis - width / 2.0, top, width, content.height);
        self.places[leaf] =
            Some(Place { area, align: Align::Middle, icon_room: middle_icon(content), is_tabular: false });
    }
}
