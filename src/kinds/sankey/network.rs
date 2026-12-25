//! The nodes in their stages, and the way of each flow through them.

use super::order;
use crate::geometry::Side;
use crate::model::{Diagram, Edge, Endpoint, NodeId};
use crate::quantity::Quantity;

/// What a stage holds: a node, or the room left for a flow that goes through the stage without stopping.
pub type ItemId = usize;

pub type FlowId = usize;

pub struct Flow {
    /// From its source to its target, with an item in each stage between them.
    pub way: Vec<ItemId>,
    pub quantity: Quantity,
}

pub struct Network {
    /// The items of each stage, from top to bottom.
    pub stages: Vec<Vec<ItemId>>,
    /// How much goes through each item. The first ones are the nodes, under their own number.
    pub quantities: Vec<Quantity>,
    pub node_count: usize,
    /// In the order of the source.
    pub flows: Vec<Flow>,
}

impl Network {
    /// The items stand in the order of the source, those of the flows after the nodes.
    pub fn new(diagram: &Diagram) -> Self {
        let columns = columns(diagram);
        let mut quantities: Vec<Quantity> =
            totals(diagram).into_iter().map(|(received, sent)| received.max(sent)).collect();
        let node_count = quantities.len();
        let mut stages = vec![Vec::new(); columns.iter().max().map_or(0, |last| last + 1)];
        columns.iter().enumerate().for_each(|(node, &column)| stages[column].push(node));
        let mut flows = Vec::new();
        for edge in diagram.edges() {
            let ((from, to), quantity) = (ends(edge), quantity(edge));
            let mut way = vec![from];
            for stage in &mut stages[columns[from] + 1..columns[to]] {
                stage.push(quantities.len());
                way.push(quantities.len());
                quantities.push(quantity);
            }
            way.push(to);
            flows.push(Flow { way, quantity });
        }
        Self { stages, quantities, node_count, flows }
    }

    /// The same one, with as few crossings as possible.
    pub fn ordered(mut self) -> Self {
        self.stages = order::best(&self);
        self
    }

    /// The flows on a side of a node, from top to bottom: they leave in the order of where they go, and come in the order of
    /// where they come from.
    pub fn face(&self, node: NodeId, side: Side) -> Vec<FlowId> {
        let neighbour = |flow: &Flow| match side {
            Side::Right => (flow.way[0] == node).then(|| flow.way[1]),
            _ => (flow.way[flow.way.len() - 1] == node).then(|| flow.way[flow.way.len() - 2]),
        };
        let rank = |item: ItemId| self.stages.iter().find_map(|stage| stage.iter().position(|&other| other == item));
        let found = self.flows.iter().enumerate().filter_map(|(id, flow)| Some((rank(neighbour(flow)?), id)));
        let mut face: Vec<_> = found.collect();
        face.sort_unstable();
        face.into_iter().map(|(_, id)| id).collect()
    }

    /// The flows whose quantity is not the total of their source, written beside their start.
    pub fn parts(&self) -> impl Iterator<Item = FlowId> {
        (0..self.flows.len()).filter(|&flow| self.quantities[self.flows[flow].way[0]] != self.flows[flow].quantity)
    }

    pub fn is_node(&self, item: ItemId) -> bool {
        item < self.node_count
    }

    /// The largest quantity that a stage holds.
    pub fn largest_stage(&self) -> Quantity {
        let total = |stage: &Vec<ItemId>| stage.iter().map(|&item| self.quantities[item]).sum();
        self.stages.iter().map(total).max().unwrap_or_default()
    }
}

/// The stage of each node: the one it is written in, or the one after everything that leads to it.
fn columns(diagram: &Diagram) -> Vec<usize> {
    if !diagram.groups.is_empty() {
        return diagram.nodes.iter().map(|node| node.parent.unwrap_or_default()).collect();
    }
    let mut columns = vec![0; diagram.nodes.len()];
    // No path is longer than the number of nodes, since there is no cycle.
    for _ in 0..columns.len() {
        for (from, to) in diagram.edges().map(ends) {
            columns[to] = columns[to].max(columns[from] + 1);
        }
    }
    columns
}

/// What each node receives, and what it sends.
pub fn totals(diagram: &Diagram) -> Vec<(Quantity, Quantity)> {
    let total = |is_own: &dyn Fn(&Edge) -> bool| diagram.edges().filter(|edge| is_own(edge)).map(quantity).sum();
    let own = |node: NodeId| (total(&|edge| ends(edge).1 == node), total(&|edge| ends(edge).0 == node));
    (0..diagram.nodes.len()).map(own).collect()
}

/// The two nodes that a flow joins.
pub fn ends(edge: &Edge) -> (NodeId, NodeId) {
    let node = |end: Endpoint| match end {
        Endpoint::Node(node) => node,
        Endpoint::Group(_) => unreachable!("the language refuses a flow to a stage"),
    };
    (node(edge.from), node(edge.to))
}

pub fn quantity(edge: &Edge) -> Quantity {
    edge.quantity.expect("the language gives one to every flow")
}
