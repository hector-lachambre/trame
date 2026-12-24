//! Swimlanes: a process that goes through several people, teams or systems, one lane for each.

use super::Kind;
use crate::diagnostic::{Diagnostic, Result, Span};
use crate::grammar::*;
use crate::graph::{Frames, Profile, Traits, lane_flow};
use crate::model::{Diagram, Edge, Endpoint, Group};

pub static KIND: Kind = Kind {
    name: "swimlane",
    grammar: GRAMMAR,
    traits: Traits {
        // The lanes give the drawing its proportions.
        weights: Profile { ratio: (0.6, 3.4), span: 1, ..Profile::STANDARD },
        lanes: true,
        frames: Frames::LANES,
        // The steps of a process share the width of the page.
        text_limit: Some(184.0),
        ..Traits::STANDARD
    },
    ..Kind::GRAPH
};

const GRAMMAR: Grammar = Grammar {
    // Its links always have right angles.
    options: &[DELTA, SUBTITLE, THEME, LEGEND_DASHED, LEGEND_HIGHLIGHT],
    keywords: &[&[STEP, DECISION, EVENT, STORE, LANE, GRID]],
    hints: &[("group", "a swimlane has none: a `lane` gathers the steps of one person, team or system")],
    check_place,
    check_link,
    check_grid,
    ..Grammar::GRAPH
};

const LANE: Keyword = Keyword { word: "lane", options: &[ICON], ..GROUP };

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

/// Refuses a `grid` that mixes the lanes or changes their order.
fn check_grid(diagram: &Diagram, span: Span) -> Result<()> {
    let cells = diagram.grid.as_deref().unwrap_or_default();
    match lane_flow(diagram, cells) {
        Some(_) => Ok(()),
        None => Err(Diagnostic::at(span, "the lanes are mixed in the grid")
            .help("give each lane rows of its own, or columns of its own, in the order of the source")),
    }
}
