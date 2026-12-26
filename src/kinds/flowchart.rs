//! Flowcharts: steps and decisions, from one event to another.

use super::Kind;
use crate::grammar::*;
use crate::graph::{Numbered, Profile, Traits};

pub static KIND: Kind = Kind {
    name: "flowchart",
    help: "Steps and decisions, from one event to another",
    page: include_str!("../../docs/kinds/flowchart.md"),
    grammar: GRAMMAR,
    traits: Traits {
        weights: Profile {
            ratio: (0.8, 1.8),
            fold: 5.0,
            bend: 6.0,
            askew: 0.0,
            crossing: 14.0,
            obstacle: 13.0,
            spine: 12.0,
            detour: 8.0,
            climb: 60.0,
            vacancy: 0.0,
            group_vacancy: 0.0,
            span: 1,
            ..Profile::STANDARD
        },
        numbered: Numbered::Steps,
        ..Traits::STANDARD
    },
    ..Kind::GRAPH
};

const GRAMMAR: Grammar = Grammar {
    aliases: &["flow", "graph", "process", "activity"],
    options: &[DELTA, NUMBERED, SUBTITLE, LANGUAGE, THEME, LINKS, LEGEND_DASHED, LEGEND_HIGHLIGHT],
    keywords: &[&[STEP, DECISION, EVENT, STORE, PERSON, EXTERNAL, GROUP, GRID]],
    ..Grammar::GRAPH
};
