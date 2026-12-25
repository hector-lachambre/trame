//! Where the items of a stage stand, one under the other.

use super::network::{ItemId, Network};
use crate::geometry::Side;
use crate::quantity::Quantity;

/// Between two bars.
const GAP: f64 = 72.0;
/// Between two flows that go through a stage without stopping.
const PASSING_GAP: f64 = 40.0;
/// Between the texts of two nodes.
const TEXT_GAP: f64 = 20.0;
/// What a gap can take of the room left in its stage.
const LOOSEST: f64 = 64.0;
/// How many times these stages follow each other.
const ROUNDS: usize = 8;

/// What an item takes in its stage.
#[derive(Debug, Clone, Copy, Default)]
pub struct Extent {
    pub height: f64,
    /// What its text needs above its bar and under it.
    pub above: f64,
    pub below: f64,
    /// What the lines of a text after the first one add to the gap above it.
    pub extra: f64,
}

struct Stage<'a> {
    items: &'a [ItemId],
    /// From the top of the first item to the one of each item, as close as they can be.
    offsets: Vec<f64>,
    /// Where the first item can stand. Both are the same in a stage that keeps even gaps.
    first: f64,
    last: f64,
}

impl<'a> Stage<'a> {
    fn new(items: &'a [ItemId], network: &Network, extents: &[Extent]) -> Self {
        let mut offsets = vec![0.0; items.len()];
        for (at, pair) in items.windows(2).enumerate() {
            let (above, under) = (extents[pair[0]], extents[pair[1]]);
            let least = if pair.iter().any(|&item| network.is_node(item)) { GAP + under.extra } else { PASSING_GAP };
            let gap = least.max(above.below + under.above + TEXT_GAP);
            offsets[at + 1] = offsets[at] + above.height + gap;
        }
        Self { items, offsets, first: extents[items[0]].above, last: 0.0 }
    }

    /// The height it needs.
    fn height(&self, extents: &[Extent]) -> f64 {
        let last = extents[self.items[self.items.len() - 1]];
        self.first + self.offsets[self.items.len() - 1] + last.height + last.below
    }
}

/// The top of each item, from the top of the drawing, and the height of the highest stage.
pub fn stack(network: &Network, extents: &[Extent], scale: f64) -> (Vec<f64>, f64) {
    let mut stages: Vec<Stage> = network.stages.iter().map(|items| Stage::new(items, network, extents)).collect();
    let height = stages.iter().map(|stage| stage.height(extents)).fold(0.0, f64::max);
    let mut tops = vec![0.0; extents.len()];
    for stage in &mut stages {
        let spare = height - stage.height(extents);
        let gaps = stage.items.len() - 1;
        let wider = if gaps == 0 { 0.0 } else { (spare / gaps as f64).min(LOOSEST) };
        let rest = spare - wider * gaps as f64;
        for (at, (&item, offset)) in stage.items.iter().zip(&stage.offsets).enumerate() {
            tops[item] = stage.first + rest / 2.0 + offset + wider * at as f64;
        }
        // Once its gaps are wide enough, a stage puts its items where their flows are the straightest.
        stage.last = stage.first + if rest > 0.0 { spare } else { 0.0 };
    }
    let neighbours = neighbours(network, scale);
    for _ in 0..ROUNDS {
        for stage in stages.iter().chain(stages.iter().rev()).filter(|stage| stage.last > stage.first) {
            straighten(stage, &neighbours, &mut tops);
        }
    }
    (tops, height)
}

/// For each item, the ones its flows come from and go to: how far from its own top it would be with a level flow, and the
/// width of this flow.
fn neighbours(network: &Network, scale: f64) -> Vec<Vec<(ItemId, f64, f64)>> {
    let mut neighbours = vec![Vec::new(); network.quantities.len()];
    for ((source, target), flow) in ports(network, scale).into_iter().zip(&network.flows) {
        let last = flow.way.len() - 1;
        let port = |at: usize| match at {
            0 => source,
            _ if at == last => target,
            _ => 0.0,
        };
        for at in 0..last {
            let (from, to) = (flow.way[at], flow.way[at + 1]);
            let shift = port(at) - port(at + 1);
            neighbours[to].push((from, shift, flow.quantity.value()));
            neighbours[from].push((to, -shift, flow.quantity.value()));
        }
    }
    neighbours
}

/// Where each flow starts on its source and ends on its target, from the top of their bars.
pub fn ports(network: &Network, scale: f64) -> Vec<(f64, f64)> {
    let mut ports = vec![(0.0, 0.0); network.flows.len()];
    for node in 0..network.node_count {
        for side in [Side::Left, Side::Right] {
            let face = network.face(node, side);
            for (at, &flow) in face.iter().enumerate() {
                let above =
                    scale * face[..at].iter().map(|&flow| network.flows[flow].quantity).sum::<Quantity>().value();
                let port = if side == Side::Right { &mut ports[flow].0 } else { &mut ports[flow].1 };
                *port = above;
            }
        }
    }
    ports
}

/// Brings each item as close as possible to where its flows are level, without changing the order of the stage or closing
/// its gaps: items that would overlap move together, to the middle of what they want.
fn straighten(stage: &Stage, neighbours: &[Vec<(ItemId, f64, f64)>], tops: &mut [f64]) {
    /// Items that touch each other: what they want, weighted by their flows, and how many they are.
    struct Block {
        wanted: f64,
        weight: f64,
        count: usize,
    }
    let mut blocks: Vec<Block> = Vec::new();
    for (&item, offset) in stage.items.iter().zip(&stage.offsets) {
        let weight = neighbours[item].iter().map(|(.., width)| width).sum();
        let wanted = neighbours[item].iter().map(|(other, shift, width)| (tops[*other] + shift - offset) * width).sum();
        let mut block = Block { wanted, weight, count: 1 };
        while let Some(above) = blocks.pop_if(|above| above.wanted / above.weight > block.wanted / block.weight) {
            block = Block {
                wanted: above.wanted + block.wanted,
                weight: above.weight + block.weight,
                count: above.count + block.count,
            };
        }
        blocks.push(block);
    }
    let firsts = blocks.iter().flat_map(|block| std::iter::repeat_n(block.wanted / block.weight, block.count));
    for ((&item, offset), first) in stage.items.iter().zip(&stage.offsets).zip(firsts) {
        tops[item] = first.clamp(stage.first, stage.last) + offset;
    }
}
