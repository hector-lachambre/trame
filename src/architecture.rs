//! Architecture: services, stores and queues, what they send to each other, and the groups they belong to.

use crate::grammar::*;

pub const GRAMMAR: Grammar = Grammar {
    options: &[DELTA, SUBTITLE, THEME, LINKS, LEGEND_DASHED, LEGEND_HIGHLIGHT],
    keywords: &[&[SERVICE, STORE, QUEUE, PERSON, EXTERNAL, GROUP, GRID]],
    ..Grammar::GRAPH
};
