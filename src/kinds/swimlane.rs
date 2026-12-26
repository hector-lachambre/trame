//! Swimlanes: a process that goes through several people, teams or systems, one lane for each.

use super::{Kind, unexplained_dashes};
use crate::diagnostic::{Diagnostic, Result, Span};
use crate::grammar::*;
use crate::graph::{Flow, Frames, Numbered, Profile, Traits, lane_flow, phases_are_mixed};
use crate::model::{Diagram, Edge, Endpoint, Group, NodeId};

pub static KIND: Kind = Kind {
    name: "swimlane",
    help: "A process, with one lane for each participant",
    page: include_str!("../../docs/kinds/swimlane.md"),
    grammar: GRAMMAR,
    traits: Traits {
        // The lanes give the drawing its proportions.
        weights: Profile { ratio: (0.6, 3.4), span: 1, ..Profile::STANDARD },
        lanes: true,
        frames: Frames::LANES,
        // The steps of a process share the width of the page.
        text_limit: Some(184.0),
        numbered: Numbered::Steps,
        ..Traits::STANDARD
    },
    warnings,
    ..Kind::GRAPH
};

const GRAMMAR: Grammar = Grammar {
    aliases: &["bpmn", "swimlanes"],
    // Its links always have right angles.
    options: &[DELTA, NUMBERED, SUBTITLE, LANGUAGE, THEME, LEGEND_DASHED, LEGEND_HIGHLIGHT],
    keywords: &[&[STEP, DECISION, EVENT, STORE, LANE, PHASE, GRID]],
    hints: &[("group", "a swimlane has none: a `lane` gathers the steps of one person, team or system")],
    check_place,
    check_link,
    check_grid,
    ..Grammar::GRAPH
};

const LANE: Keyword =
    Keyword { word: "lane", help: "The steps of one person, team or system", options: &[ICON], ..GROUP };

/// Refuses what cannot stand where it is written: a lane in a lane, an element outside of them.
fn check_place(what: &str, name: &str, open: Option<&Group>, span: Span) -> Result<()> {
    let error = match (what, open) {
        ("lane", Some(open)) => Diagnostic::at(span, format!("this lane is inside the lane `{}`", open.name))
            .help("lanes follow each other: close the first one with a `}` before this line"),
        ("lane", None) | (_, Some(_)) => return Ok(()),
        (role, None) => Diagnostic::at(span, format!("`{name}` is outside the lanes"))
            .help(format!("write it in the lane of the one who does it: `lane employee {{`, `{role} {name}`, `}}`")),
    };
    Err(error)
}

/// Refuses the links that a process cannot have.
fn check_link(diagram: &Diagram, edge: &Edge) -> Result<()> {
    for end in [edge.from, edge.to] {
        if let Endpoint::Group(lane) = end {
            let name = &diagram.groups[lane].name;
            return Err(Diagnostic::at(edge.span, format!("`{name}` is a lane, and a process goes through steps"))
                .help("link one of its elements instead"));
        }
    }
    if edge.both_ways {
        return Err(
            Diagnostic::at(edge.span, "a process goes one way").help("write `->`, and another link for the way back")
        );
    }
    Ok(())
}

/// An element between two others of a phase, that the author has probably forgotten there: drawn outside of the phase,
/// it sends the process away and back.
fn warnings(diagram: &Diagram) -> Vec<Diagnostic> {
    let phase_of = |node: NodeId| diagram.phases.iter().position(|phase| phase.nodes.contains(&node));
    let links: Vec<(Endpoint, Endpoint)> = diagram.edges().map(|edge| (edge.from, edge.to)).collect();
    let phase_at = |end: Endpoint| if let Endpoint::Node(node) = end { phase_of(node) } else { None };
    let forgotten = |node: NodeId| {
        let own = Endpoint::Node(node);
        let before: Vec<_> = links.iter().filter(|link| link.1 == own).map(|link| phase_at(link.0)).collect();
        let after: Vec<_> = links.iter().filter(|link| link.0 == own).map(|link| phase_at(link.1)).collect();
        let phase = (*before.first()?).filter(|_| phase_of(node).is_none() && !after.is_empty())?;
        before.iter().chain(&after).all(|&other| other == Some(phase)).then_some((node, phase))
    };
    let warning = |(node, phase): (NodeId, usize)| {
        let (node, title) = (&diagram.nodes[node], &diagram.phases[phase].title);
        Diagnostic::at(node.span, format!("`{}` stands between elements of the phase \"{title}\"", node.name))
            .warning()
            .help(format!("add it to this phase: `phase \"{title}\" {{ … {} }}`", node.name))
    };
    let forgotten = (0..diagram.nodes.len()).filter_map(forgotten).map(warning);
    unexplained_dashes(diagram).into_iter().chain(forgotten).collect()
}

/// Refuses a `grid` that mixes the lanes or the phases, or changes their order.
fn check_grid(diagram: &Diagram, span: Span) -> Result<()> {
    let cells = diagram.grid.as_deref().unwrap_or_default();
    match lane_flow(diagram, cells) {
        Some(flow) if phases_are_mixed(diagram, cells, flow) => {
            let own = if flow == Flow::Rightward { "columns" } else { "rows" };
            Err(Diagnostic::at(span, "the phases are mixed in the grid")
                .help(format!("give each phase {own} of its own, in the order of the source")))
        }
        Some(_) => Ok(()),
        None => Err(Diagnostic::at(span, "the lanes are mixed in the grid")
            .help("give each lane rows of its own, or columns of its own, in the order of the source")),
    }
}
