//! What the kinds whose elements hold others between their braces have in common.

use crate::diagnostic::{Diagnostic, Result};
use crate::model::{Node, NodeId};
use crate::parser::Builder;

/// Who holds whom. An element comes after the one that holds it.
pub struct Nesting<'a> {
    pub nodes: &'a [Node],
    pub children: Vec<Vec<NodeId>>,
    /// 0 for the elements that nothing holds.
    pub depths: Vec<usize>,
}

impl<'a> Nesting<'a> {
    pub fn new(nodes: &'a [Node]) -> Self {
        let mut children = vec![Vec::new(); nodes.len()];
        let mut depths = vec![0; nodes.len()];
        for (id, node) in nodes.iter().enumerate() {
            if let Some(holder) = node.holder {
                children[holder].push(id);
                depths[id] = depths[holder] + 1;
            }
        }
        Self { nodes, children, depths }
    }

    /// Whether it ends a branch: something holds it, and it holds nothing.
    pub fn is_leaf(&self, id: NodeId) -> bool {
        self.nodes[id].holder.is_some() && self.children[id].is_empty()
    }

    pub fn levels(&self) -> usize {
        self.depths.iter().max().map_or(0, |deepest| deepest + 1)
    }

    /// The largest value of the elements of each level that pass `is_counted`.
    pub fn largest(&self, is_counted: impl Fn(NodeId) -> bool, value: impl Fn(NodeId) -> f64) -> Vec<f64> {
        let mut largest = vec![0.0_f64; self.levels()];
        for id in (0..self.nodes.len()).filter(|&id| is_counted(id)) {
            largest[self.depths[id]] = largest[self.depths[id]].max(value(id));
        }
        largest
    }
}

/// Every element has a text: a link to nothing would mean nothing.
pub fn check_titles(builder: &Builder) -> Result<()> {
    match builder.diagram.nodes.iter().find(|node| node.title.trim().is_empty()) {
        None => Ok(()),
        Some(node) => Err(Diagnostic::at(node.span, format!("the title of `{}` is empty", node.name))
            .help("write what it is, or remove the text to make a title from the name")),
    }
}
