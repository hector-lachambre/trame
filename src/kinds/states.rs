//! States: the life of an object, in the notation of UML state machines. Its start and its end are discs, and a
//! transition can lead from a state to itself.

use super::Kind;
use crate::diagnostic::{Diagnostic, Result};
use crate::geometry::Size;
use crate::grammar::*;
use crate::graph::{Profile, Traits};
use crate::model::{Change, Diagram, Edge, Endpoint, Node, Role};
use crate::parser::Builder;

pub static KIND: Kind = Kind {
    name: "states",
    help: "The life of an object, from state to state",
    page: include_str!("../../docs/kinds/states.md"),
    grammar: GRAMMAR,
    traits: Traits {
        weights: Profile {
            ratio: (0.8, 1.8),
            fold: 5.0,
            bend: 8.0,
            askew: 4.0,
            crossing: 30.0,
            obstacle: 20.0,
            spine: 12.0,
            corner: 3.0,
            turn: 8.0,
            // The life of an object is a path, and going back is a normal part of it.
            climb: 60.0,
            vacancy: 0.0,
            group_vacancy: 0.0,
            span: 1,
            ..Profile::STANDARD
        },
        // An object is in one state at a time: two ways to the same state are a choice, and the first one is the main
        // path. A state goes through many others, but its life still has a direction.
        is_single_path: true,
        // States are low boxes: a third link beside one would make its whole row taller.
        links_beside: 2,
        // Nearly every transition has a label, and two close ones would read as a single text.
        between_labels: Size { width: 48.0, height: 20.0 },
        outer_labels: true,
        label_limit: Some(192.0),
        ..Traits::STANDARD
    },
    ..Kind::GRAPH
};

const GRAMMAR: Grammar = Grammar {
    aliases: &["state", "statediagram", "statediagramv2", "statemachine"],
    options: &[DELTA, SUBTITLE, LANGUAGE, THEME, LINKS, LEGEND_HIGHLIGHT],
    keywords: &[&[STATE, GROUP, GRID]],
    discs: &[("start", Role::Start), ("end", Role::End)],
    own_link: OwnLink::Loop,
    check_link: check_transition,
    finish: settle_discs,
    ..Grammar::GRAPH
};

const STATE: Keyword = Keyword {
    options: &[DESCRIPTION, HIGHLIGHT],
    ..element("state", Role::State, Icon::None, "A state that the object can be in")
};

/// A disc has four sides. With more ways to end than this, each one gets its own disc.
const SHARED_END: usize = 3;

/// Checks what a transition joins.
fn check_transition(diagram: &Diagram, edge: &Edge) -> Result<()> {
    if edge.both_ways {
        return Err(Diagnostic::at(edge.span, "a transition goes one way").help("write one `->` line for each way"));
    }
    if edge.dashed {
        return Err(Diagnostic::at(edge.span, "a dashed link means nothing between states").help("write `->`"));
    }
    let disc = |end: Endpoint| match end {
        Endpoint::Node(node) => Some(&diagram.nodes[node]).filter(|node| node.role.is_disc()),
        Endpoint::Group(_) => None,
    };
    let wrong = |message: &str, help: &str| Err(Diagnostic::at(edge.span, message).help(help));
    let (from, to) = (disc(edge.from), disc(edge.to));
    if to.is_some_and(|node| node.role == Role::Start) {
        return wrong("nothing leads back to `start`", "name the state this transition leads to");
    }
    if from.is_some_and(|node| node.role == Role::End) {
        return wrong("nothing comes after `end`", "name the state this transition leaves");
    }
    if from.is_some() && to.is_some() {
        return wrong("there is no state between `start` and `end`", "write `start -> draft`, then `draft -> end`");
    }
    // Each version has its own start.
    let is_met = |other: &Edge| {
        let changes = [edge.change, other.change];
        !(changes.contains(&Some(Change::Added)) && changes.contains(&Some(Change::Removed)))
    };
    let first = diagram.edges().find(|other| other.from == edge.from && is_met(other));
    if from.is_some() && !std::ptr::eq(edge, first.unwrap_or(edge)) {
        return wrong("`start` already leads to a state", "a life starts once: keep one of these transitions");
    }
    if edge.from == edge.to {
        return wrong("this transition joins a group to itself", "write it on one of the states of the group");
    }
    // The discs of a group belong to the states it holds.
    for (disc, other) in [(from, edge.to), (to, edge.from)] {
        let Some(group) = disc.and_then(|node| node.parent) else { continue };
        let is_inside = match other {
            Endpoint::Node(node) => diagram.group_contains(group, node),
            Endpoint::Group(other) => diagram.ancestors(diagram.groups[other].parent).any(|outer| outer == group),
        };
        if !is_inside {
            let group = &diagram.groups[group].name;
            return Err(Diagnostic::at(edge.span, format!("this transition leaves `{group}`, where it is written"))
                .help(format!("move this line after the `}}` of `{group}`")));
        }
    }
    Ok(())
}

/// Gives each transition its final disc, and puts the initial ones first. A few transitions to `end` share a disc,
/// more would crowd it.
fn settle_discs(builder: &mut Builder) -> Result<()> {
    let ends: Vec<Node> = builder.diagram.nodes.iter().filter(|node| node.role == Role::End).cloned().collect();
    for end in ends {
        let mut others = Vec::new();
        let ways = builder.ends_of_links_to(&end.name);
        if ways.len() <= SHARED_END {
            continue;
        }
        for (position, way) in ways.into_iter().enumerate().skip(1) {
            way.0 = format!("{}/{}", end.name, position + 1);
            others.push(Node { name: way.0.clone(), span: way.1, ..end.clone() });
        }
        builder.diagram.nodes.append(&mut others);
    }
    builder.diagram.nodes.sort_by_key(reading_order);
    builder.index_nodes();
    Ok(())
}

/// The initial state comes first, since everything is read from there.
fn reading_order(node: &Node) -> u8 {
    match (node.role, node.parent) {
        (Role::Start, None) => 0,
        (Role::Start, Some(_)) => 1,
        _ => 2,
    }
}
