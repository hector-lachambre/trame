//! Implicit families: the elements a reader should see together, deduced from the links.
//!
//! Proximity reads as belonging. Each pair of elements gets a kinship, which draws relatives together
//! in the composition and sets the size of the gap between two rows or two columns.

use super::place::backward_links;
use crate::architecture_delta;
use crate::model::{Diagram, Edge, Endpoint, Node, NodeId, Role};

/// A neighbour shared by more elements than this says little about them.
const CROWD: usize = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kinship {
    /// Parallel branches: same source, same target. The two versions of an element too.
    Parallel,
    /// An element that only exists for the other, such as a dedicated database.
    Dependent,
    /// Same source or same target.
    Sibling,
    /// Two steps of a chain.
    Step,
    /// A link between two families.
    Linked,
    Stranger,
}

impl Kinship {
    /// Preferred space between two columns, then between two rows.
    pub fn gaps(self) -> (f64, f64) {
        match self {
            Self::Parallel | Self::Sibling => (40.0, 32.0),
            Self::Dependent | Self::Step => (64.0, 56.0),
            Self::Linked => (80.0, 72.0),
            Self::Stranger => (112.0, 96.0),
        }
    }

    /// How much this pair counts when several ones share a gap.
    pub fn weight(self) -> f64 {
        match self {
            Self::Parallel => 3.0,
            Self::Dependent | Self::Sibling => 2.0,
            Self::Step => 1.5,
            Self::Linked => 1.0,
            Self::Stranger => 0.75,
        }
    }

    /// Cost of each empty cell between them.
    pub fn attraction(self) -> f64 {
        match self {
            Self::Parallel => 5.0,
            Self::Dependent => 3.0,
            Self::Sibling => 2.5,
            Self::Step => 1.0,
            Self::Linked | Self::Stranger => 0.0,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Families {
    count: usize,
    kinships: Vec<Kinship>,
}

impl Families {
    pub fn new(diagram: &Diagram) -> Self {
        let count = diagram.nodes.len();
        let links = node_links(diagram);
        // A link that closes a cycle says nothing about families.
        let backward = backward_links(count, &links);
        let dashed: Vec<bool> = diagram.edges().map(|edge| edge.dashed).collect();
        let forward: Vec<usize> = (0..links.len()).filter(|&link| !backward[link]).collect();
        let degree = |node: NodeId| links.iter().filter(|&&(from, to)| from == node || to == node).count();
        let replacements = architecture_delta::replacements(diagram);
        let mut kinships = vec![Kinship::Stranger; count * count];
        for a in 0..count {
            for b in a + 1..count {
                // Two links that leave the same node, or reach it, in the same way.
                let share = |outgoing: bool| {
                    let ends = |link: usize| if outgoing { links[link] } else { (links[link].1, links[link].0) };
                    forward.iter().any(|&i| {
                        forward.iter().any(|&j| {
                            let ((hub, first), (other, second)) = (ends(i), ends(j));
                            let peers = hub == other && first == a && second == b && dashed[i] == dashed[j];
                            // The outcomes of a decision are opposites.
                            peers && degree(hub) <= CROWD && !(outgoing && diagram.nodes[hub].role == Role::Decision)
                        })
                    })
                };
                let joined = links.iter().any(|&link| link == (a, b) || link == (b, a));
                let kinship = if replacements.contains(&(a, b)) || replacements.contains(&(b, a)) {
                    Kinship::Parallel
                } else if joined {
                    let outgoing = |node: NodeId| forward.iter().filter(|&&link| links[link].0 == node).count();
                    let incoming = |node: NodeId| forward.iter().filter(|&&link| links[link].1 == node).count();
                    let chained = |from: NodeId, to: NodeId| outgoing(from) == 1 && incoming(to) == 1;
                    if (degree(a) == 1) != (degree(b) == 1) {
                        Kinship::Dependent
                    } else if chained(a, b) || chained(b, a) {
                        Kinship::Step
                    } else {
                        Kinship::Linked
                    }
                } else {
                    let same_place = diagram.nodes[a].parent == diagram.nodes[b].parent;
                    match (share(true), share(false)) {
                        _ if !same_place => Kinship::Stranger,
                        (true, true) => Kinship::Parallel,
                        (false, false) => Kinship::Stranger,
                        _ if are_peers(diagram.nodes[a].role, diagram.nodes[b].role) => Kinship::Sibling,
                        _ => Kinship::Stranger,
                    }
                };
                kinships[a * count + b] = kinship;
                kinships[b * count + a] = kinship;
            }
        }
        Self { count, kinships }
    }

    pub fn between(&self, a: NodeId, b: NodeId) -> Kinship {
        self.kinships[a * self.count + b]
    }

    /// The pairs that attract each other.
    pub fn relatives(&self) -> Vec<(NodeId, NodeId, f64)> {
        let pairs = (0..self.count).flat_map(|a| (a + 1..self.count).map(move |b| (a, b)));
        pairs.map(|(a, b)| (a, b, self.between(a, b).attraction())).filter(|pair| pair.2 > 0.0).collect()
    }
}

fn are_peers(a: Role, b: Role) -> bool {
    let stores = |role| matches!(role, Role::Store | Role::Queue);
    let outside = |role| matches!(role, Role::Person | Role::External);
    stores(a) == stores(b)
        && outside(a) == outside(b)
        && (a == Role::Event) == (b == Role::Event)
        && a.is_disc() == b.is_disc()
}

/// Links between nodes. A link to a group stands for one link to its first element, or to the disc it starts from,
/// and a link from a group for one link from its final disc.
pub fn node_links(diagram: &Diagram) -> Vec<(NodeId, NodeId)> {
    let representative = |endpoint, disc: Role| match endpoint {
        Endpoint::Node(node) => node,
        Endpoint::Group(group) => {
            let is_disc = |node: &Node| node.role == disc && node.parent == Some(group);
            let is_state = |&node: &NodeId| diagram.group_contains(group, node) && !diagram.nodes[node].role.is_disc();
            let first = || (0..diagram.nodes.len()).find(is_state);
            diagram.nodes.iter().position(is_disc).or_else(first).expect("the parser refuses empty groups")
        }
    };
    let ends = |edge: &Edge| (representative(edge.from, Role::End), representative(edge.to, Role::Start));
    diagram.edges().map(ends).collect()
}

/// The preferred gap that satisfies most of the pairs on both sides of it.
pub fn weighted_median(mut wishes: Vec<(f64, f64)>) -> Option<f64> {
    wishes.sort_by(|a, b| a.0.total_cmp(&b.0));
    let half = wishes.iter().map(|wish| wish.1).sum::<f64>() / 2.0;
    let mut sum = 0.0;
    wishes.into_iter().find_map(|(gap, weight)| {
        sum += weight;
        (sum >= half).then_some(gap)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn families_follow_the_links() {
        let source =
            "architecture \"T\"\nservice a\nservice b\nservice c\nservice d\nstore e\na -> b, c\nb, c -> d\nd -> e";
        let diagram = crate::parser::parse(source).unwrap();
        let families = Families::new(&diagram);
        assert_eq!(families.between(1, 2), Kinship::Parallel);
        assert_eq!(families.between(3, 4), Kinship::Dependent);
        assert_eq!(families.between(0, 4), Kinship::Stranger);
    }

    #[test]
    fn the_heaviest_wishes_win() {
        assert_eq!(weighted_median(vec![(144.0, 0.75), (48.0, 3.0)]), Some(48.0));
        assert_eq!(weighted_median(Vec::new()), None);
    }
}
