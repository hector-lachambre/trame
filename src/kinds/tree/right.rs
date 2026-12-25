//! From left to right: one column for each level, and one row for each leaf.

use super::content::{Content, LEAF_ICON_ROOM};
use super::fork::{Arm, fork, line_up};
use super::{Align, Fit, Layout, Place};
use crate::geometry::{Rect, Size};
use crate::graph::Flow;
use crate::kinds::nesting::Nesting;
use crate::model::NodeId;
use crate::shapes::ceil8;

/// Between two columns, when the second one holds a box and when it only holds leaves.
const TO_BOXES: f64 = 112.0;
const TO_LEAVES: f64 = 96.0;
/// Between two leaves, two small families, and two larger ones.
const LEAF_GAP: f64 = 16.0;
const FAMILY_GAP: f64 = 40.0;
const BRANCH_GAP: f64 = 64.0;
const RADIUS: f64 = 32.0;
const LEAF_RADIUS: f64 = 20.0;
/// Between a link and a text, or the outline of a box.
const TEXT_TOUCH: f64 = 16.0;
const BOX_TOUCH: f64 = 1.0;
/// Between the names of a column and its quantities, and the widest that both can be.
const COLUMN_GAP: f64 = 24.0;
const WIDEST_QUANTITY: f64 = 144.0;
const WIDEST_ROW: f64 = 448.0;

/// The leaves of a level.
struct Column {
    width: f64,
    icon_room: f64,
    is_tabular: bool,
}

impl Column {
    fn new(leaves: &[&Content]) -> Self {
        let widest = |width: fn(&Content) -> f64| leaves.iter().map(|leaf| width(leaf)).fold(0.0, f64::max);
        let icon_room = if leaves.iter().any(|leaf| leaf.node.icon.is_some()) { LEAF_ICON_ROOM } else { 0.0 };
        let quantity = ceil8(widest(|leaf| if leaf.is_quantity { leaf.description_width } else { 0.0 }));
        let names = ceil8(widest(|leaf| if leaf.is_quantity { leaf.name_width } else { 0.0 }) + icon_room);
        let row = names + COLUMN_GAP + quantity;
        let is_tabular = quantity > 0.0 && quantity <= WIDEST_QUANTITY && row <= WIDEST_ROW;
        let text = ceil8(widest(|leaf| leaf.width) + icon_room);
        Self { width: if is_tabular { row.max(text) } else { text }, icon_room, is_tabular }
    }
}

pub fn arrange<'c>(tree: &Nesting, contents: &'c [Content<'c>], fit: Fit) -> Layout<'c> {
    let count = contents.len();
    let columns: Vec<Column> = (0..tree.levels())
        .map(|depth| {
            let leaves = (0..count).filter(|&id| tree.depths[id] == depth && tree.is_leaf(id));
            Column::new(&leaves.map(|id| &contents[id]).collect::<Vec<_>>())
        })
        .collect();
    let boxes = tree.largest(|id| !tree.is_leaf(id), |id| contents[id].width);
    let is_tabular = |id: NodeId| tree.is_leaf(id) && contents[id].is_quantity && columns[tree.depths[id]].is_tabular;
    let height = |id: NodeId| if is_tabular(id) { contents[id].name_height() } else { contents[id].height };

    // From the leaves to the root: what each element reaches above and below its middle, and where it holds the others.
    let mut reaches: Vec<(f64, f64)> = (0..count).map(|id| (height(id) / 2.0, height(id) / 2.0)).collect();
    let mut levels = vec![0; count];
    let mut axes: Vec<Vec<f64>> = vec![Vec::new(); count];
    for id in (0..count).rev().filter(|&id| !tree.children[id].is_empty()) {
        let children = &tree.children[id];
        let held: Vec<(f64, f64)> = children.iter().map(|&child| reaches[child]).collect();
        let gap = |at: usize| match levels[children[at - 1]].max(levels[children[at]]) {
            0 => LEAF_GAP,
            1 => FAMILY_GAP,
            _ => BRANCH_GAP,
        };
        let placed = line_up(&held, gap);
        let last = held.len() - 1;
        reaches[id] = (reaches[id].0.max(held[0].0 - placed[0]), reaches[id].1.max(held[last].1 + placed[last]));
        levels[id] = 1 + children.iter().map(|&child| levels[child]).max().unwrap_or(0);
        axes[id] = placed;
    }

    let mut left = vec![0.0];
    let mut trunks = Vec::new();
    for depth in 1..tree.levels() {
        let right = left[depth - 1] + boxes[depth - 1].max(columns[depth - 1].width);
        let gap = if boxes[depth] > 0.0 { TO_BOXES } else { TO_LEAVES };
        trunks.push(right + gap / 2.0);
        left.push(right + gap);
    }

    let mut middles = vec![reaches[0].0; count];
    let mut places = Vec::with_capacity(count);
    let mut pieces = Vec::new();
    for id in 0..count {
        let depth = tree.depths[id];
        let is_leaf = tree.is_leaf(id);
        let width = if is_leaf { columns[depth].width } else { boxes[depth] };
        let area = Rect::new(left[depth], middles[id] - height(id) / 2.0, width, height(id));
        places.push(Place {
            area,
            align: if is_leaf { Align::Start } else { Align::Middle },
            icon_room: if is_leaf { columns[depth].icon_room } else { 0.0 },
            is_tabular: is_tabular(id),
        });
        let children = &tree.children[id];
        if children.is_empty() {
            continue;
        }
        let arms: Vec<Arm> = (children.iter().zip(&axes[id]))
            .map(|(&child, axis)| {
                middles[child] = middles[id] + axis;
                let touch = if tree.is_leaf(child) { TEXT_TOUCH } else { BOX_TOUCH };
                Arm { axis: middles[child], end: left[depth + 1] - touch, to: vec![child] }
            })
            .collect();
        let radius = if children.iter().all(|&child| tree.is_leaf(child)) { LEAF_RADIUS } else { RADIUS };
        let ends = (area.right() + BOX_TOUCH, trunks[depth]);
        pieces.extend(fork(id, Flow::Rightward, middles[id], ends, &arms, radius));
    }
    let last = tree.levels() - 1;
    let size = Size { width: left[last] + boxes[last].max(columns[last].width), height: reaches[0].0 + reaches[0].1 };
    Layout { contents, places, pieces, size, flow: Flow::Rightward, fit, is_ambiguous: false }
}
