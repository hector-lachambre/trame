//! The composition kept in a `.trame.lock` file, next to its source.
//!
//! Finding a composition is the slow part of a compilation. Once found, it is reused as long as the
//! structure of the diagram stays the same: a new wording never reorganises a drawing.

use std::fmt::Write;

use crate::model::{Diagram, Endpoint};

const HEADER: &str = "# Composition chosen by trame, to commit with the source.\n\
                      # `trame build --recompose` looks for a new one.\n";
const STRUCTURE: &str = "structure ";

/// Writes the lock of a diagram, from the `grid` block of its composition.
pub fn write(diagram: &Diagram, grid: &str) -> String {
    format!("{HEADER}{STRUCTURE}{:016x}\n{grid}", fingerprint(diagram))
}

/// The `grid` block of a lock, unless the structure of the diagram has changed since. A lock holds nothing else: what a
/// merge would leave in it is not part of the diagram.
pub fn read<'a>(lock: &'a str, diagram: &Diagram) -> Option<&'a str> {
    let (_, content) = lock.split_once(STRUCTURE)?;
    let (structure, grid) = content.split_once('\n')?;
    let is_alone =
        grid.starts_with("grid {") && grid.trim_end().ends_with('}') && grid.matches(['{', '}']).count() == 2;
    (is_alone && structure.trim_end() == format!("{:016x}", fingerprint(diagram))).then_some(grid)
}

/// Identifies what a composition depends on: the elements, their groups, their links and their phases. Texts,
/// numbers, icons and colours are left out.
fn fingerprint(diagram: &Diagram) -> u64 {
    let mut structure = format!("{}{}", diagram.kind.name, if diagram.delta { "-delta" } else { "" });
    for node in &diagram.nodes {
        let _ = write!(structure, "\n{} {:?} {:?}", node.name, node.role, node.parent);
    }
    for group in &diagram.groups {
        let _ = write!(structure, "\n{} {:?} {:?}", group.name, group.frame.map(|frame| frame.keyword), group.parent);
    }
    for edge in diagram.edges() {
        let end = |end: Endpoint| match end {
            Endpoint::Node(node) => &diagram.nodes[node].name,
            Endpoint::Group(group) => &diagram.groups[group].name,
        };
        let _ = write!(structure, "\n{} {} {}", end(edge.from), end(edge.to), edge.both_ways);
    }
    // The order of the elements of a phase says nothing.
    for phase in &diagram.phases {
        let mut nodes = phase.nodes.clone();
        nodes.sort_unstable();
        let _ = write!(structure, "\nphase {nodes:?}");
    }
    fnv1a(structure.as_bytes())
}

/// The hashers of the standard library may change between two versions of Rust, this one cannot.
fn fnv1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, &byte| (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3))
}
