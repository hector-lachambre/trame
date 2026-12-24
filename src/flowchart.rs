//! Flowcharts: steps and decisions, from one event to another.

use crate::grammar::*;

pub const GRAMMAR: Grammar =
    Grammar { keywords: &[&[STEP, DECISION, EVENT, STORE, PERSON, EXTERNAL, GROUP, GRID]], ..Grammar::GRAPH };
