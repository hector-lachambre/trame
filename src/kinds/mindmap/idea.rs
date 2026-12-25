//! An idea: how its text breaks, and the run of the branch that carries it.

use crate::geometry::Point;
use crate::kinds::nesting::Nesting;
use crate::model::{Node, NodeId};
use crate::shapes::ceil8;
use crate::svg::{Anchor, Canvas};
use crate::text::{DESCRIPTION, Fonts, NAME, Style, Weight};

/// Longest line of an explanation.
const EXPLANATION_LIMIT: f64 = 232.0;
/// Between the ends of a run and its text.
const INSET: f64 = 8.0;
/// Between the ink of a text and the branch under it.
const CLEARANCE: f64 = 4.0;
/// How much thicker the branch of the highlighted idea is.
pub const EMPHASIS: f64 = 2.0;
/// Forks of the same parent that are this close to each other are aligned.
const NEARLY_ALIGNED: f64 = 32.0;

/// What the depth of an idea decides, from the main ones on.
struct Level {
    style: Style,
    /// From the middle of the branch up to the last baseline.
    lift: f64,
    /// Width of the branch.
    stroke: f64,
    /// Longest line of a leaf, then of an idea that holds others.
    limits: (f64, f64),
}

const LEVELS: [Level; 4] = [
    Level { style: NAME, lift: 14.0, stroke: 6.0, limits: (192.0, 192.0) },
    Level {
        style: Style { size: 20.0, weight: Weight::Medium, line_height: 26.0 },
        lift: 12.0,
        stroke: 3.0,
        limits: (288.0, 176.0),
    },
    Level { style: DEEP, lift: 11.0, stroke: 2.0, limits: (208.0, 152.0) },
    Level { style: DEEP, lift: 11.0, stroke: 1.5, limits: (208.0, 152.0) },
];
const DEEP: Style = Style { size: 18.0, weight: Weight::Medium, line_height: 24.0 };

/// The level part of a branch, from the side of the subject to the other one.
#[derive(Debug, Clone, Copy, Default)]
pub struct Run {
    pub from: f64,
    pub to: f64,
    pub y: f64,
}

pub struct Idea<'a> {
    pub node: &'a Node,
    name: Vec<String>,
    description: Vec<String>,
    style: Style,
    lift: f64,
    pub stroke: f64,
    /// Whether its text is in the middle of its run, rather than at the start of it.
    is_centered: bool,
    /// Length of the run.
    pub width: f64,
    /// Height of what it adds to a name on one line.
    pub extra: f64,
}

/// `length` is the share of the usual line lengths to use.
pub fn measure<'a>(nesting: &Nesting<'a>, length: f64, fonts: &Fonts) -> Vec<Idea<'a>> {
    let mut ideas: Vec<Idea> = (0..nesting.nodes.len()).map(|id| Idea::new(nesting, id, length, fonts)).collect();
    for children in &nesting.children {
        let forks = || children.iter().copied().filter(|&child| !nesting.is_leaf(child));
        let widest = forks().map(|id| ideas[id].width).fold(0.0, f64::max);
        let narrowest = forks().map(|id| ideas[id].width).fold(widest, f64::min);
        if widest - narrowest <= NEARLY_ALIGNED {
            forks().for_each(|id| ideas[id].width = widest);
        }
    }
    ideas
}

impl<'a> Idea<'a> {
    fn new(nesting: &Nesting<'a>, id: NodeId, length: f64, fonts: &Fonts) -> Self {
        let (node, is_leaf) = (&nesting.nodes[id], nesting.is_leaf(id));
        let Level { mut style, lift, stroke, limits } = LEVELS[nesting.depths[id].min(LEVELS.len() - 1)];
        if !is_leaf || node.highlighted {
            style.weight = Weight::SemiBold;
        }
        let limit = |usual: f64| (usual * length / 8.0).floor() * 8.0;
        let name = fonts.wrap(&node.title, style, limit(if is_leaf { limits.0 } else { limits.1 }));
        let description =
            fonts.wrap(node.description.as_deref().unwrap_or_default(), DESCRIPTION, limit(EXPLANATION_LIMIT));
        let descent = match description.last() {
            Some(line) => fonts.descent(line, DESCRIPTION),
            None => fonts.descent(&name[name.len() - 1], style),
        };
        let branch = (stroke + if node.highlighted { EMPHASIS } else { 0.0 }) / 2.0;
        let raised = (descent + CLEARANCE + branch - lift).max(0.0).ceil();
        let more_lines =
            style.line_height * (name.len() - 1) as f64 + DESCRIPTION.line_height * description.len() as f64;
        let text = fonts.widest(&name, style).max(fonts.widest(&description, DESCRIPTION));
        Self {
            node,
            name,
            description,
            style,
            lift: lift + raised,
            stroke,
            is_centered: !is_leaf,
            width: ceil8(text + 2.0 * INSET),
            extra: raised + more_lines,
        }
    }

    pub fn draw(&self, canvas: &mut Canvas, run: Run) {
        let theme = canvas.theme;
        let (x, anchor) = match (self.is_centered, run.from < run.to) {
            (true, _) => (f64::midpoint(run.from, run.to), Anchor::Middle),
            (false, true) => (run.from + INSET, Anchor::Start),
            (false, false) => (run.from - INSET, Anchor::End),
        };
        let more_names = self.style.line_height * (self.name.len() - 1) as f64;
        let last = run.y - self.lift - DESCRIPTION.line_height * self.description.len() as f64;
        let ink = if self.node.highlighted { &theme.accent } else { &theme.ink };
        canvas.lines(&self.name, Point::new(x, last - more_names), self.style, ink, anchor);
        let below = Point::new(x, last + DESCRIPTION.line_height);
        canvas.lines(&self.description, below, DESCRIPTION, &theme.secondary, anchor);
    }
}
