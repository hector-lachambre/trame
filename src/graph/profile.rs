//! What the engine has to know about a kind of diagram: what it can do for it, and what a good composition is.

use super::labels::LABEL_CLEARANCE;
use super::layout::Frames;
use super::place::hubs;
use crate::geometry::Size;
use crate::model::{Diagram, Node, Tip};
use crate::shapes::is_stretchable;

/// The way a diagram is read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Flow {
    Rightward,
    Downward,
}

/// What `numbered` gives a number to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Numbered {
    Steps,
    Links,
    /// The groups, from the last one up. A preset one stands beside the others and has none.
    Groups,
}

/// What a kind asks from the engine.
#[derive(Debug, Clone, Copy)]
pub struct Traits {
    pub weights: Profile,
    /// Whether its groups are lanes: side by side, in the order of the source, with their titles in a header.
    pub lanes: bool,
    pub frames: Frames,
    /// Whether its links say what comes first.
    pub is_directed: bool,
    /// Whether it follows one path at a time, so that nothing is a hub and nothing runs in parallel.
    pub is_single_path: bool,
    pub numbered: Numbered,
    /// Links that can touch the left or the right side of an element without crowding it.
    pub links_beside: usize,
    /// Widest line of an element, when it does not depend on how many there are.
    pub text_limit: Option<f64>,
    /// Width from which a label takes several lines.
    pub label_limit: Option<f64>,
    /// Space to leave between two labels when there is room, side by side and one above the other.
    pub between_labels: Size,
    /// Whether two links between the same elements have their labels on both sides of the pair, even in a narrow group.
    pub outer_labels: bool,
    /// Length of the symbol at both ends of a link, 0 for a plain arrow.
    pub symbol: f64,
    /// The symbol under which the links that reach the same element merge into a single line. What it points at stands
    /// above what it comes from.
    pub trunk: Option<Tip>,
}

impl Traits {
    pub const STANDARD: Self = Self {
        weights: Profile::STANDARD,
        lanes: false,
        frames: Frames::ROOMY,
        is_directed: true,
        is_single_path: false,
        numbered: Numbered::Links,
        links_beside: 3,
        text_limit: None,
        label_limit: None,
        between_labels: LABEL_CLEARANCE,
        outer_labels: false,
        symbol: 0.0,
        trunk: None,
    };
}

/// The costs that a composition is judged on.
#[derive(Debug, Clone, Copy)]
pub struct Profile {
    /// Width over height: any value in between is fine.
    pub ratio: (f64, f64),
    /// Cost of a link that goes forward in the source and backward on the page.
    pub reversal: f64,
    /// Same for a link that runs straight to the next cell: a long chain can fold like a serpentine.
    pub fold: f64,
    /// Cost of each bend of a drawn link, and of a link whose ends are not in line, before it is drawn.
    pub bend: f64,
    pub askew: f64,
    /// Cost of two links that cross, and of a link with an element on its way, before they are drawn.
    pub crossing: f64,
    pub obstacle: f64,
    /// What an element between two linked ones still costs once the link is drawn around it.
    pub interposed: f64,
    /// Cost of a turn on the main path.
    pub spine: f64,
    /// How much the first element belongs in the top left corner.
    pub corner: f64,
    /// What each bend of the main path costs on top of the others, once it is drawn.
    pub turn: f64,
    /// What each bend past the first one costs there: with two of them, the path goes around something.
    pub detour: f64,
    /// Cost of a step of the main path that goes up the page.
    pub climb: f64,
    /// Cost of two interchangeable links that do not mirror each other.
    pub twins: f64,
    /// Cost of each column that an ordinary element covers past its first one.
    pub width: f64,
    /// Cost of a page left empty: the largest hole counts for its share.
    pub vacancy: f64,
    /// Same for the largest hole of each group.
    pub group_vacancy: f64,
    /// Cells a branching element can cover, so that its links run straight.
    pub span: i32,
    /// Cost of a link that enters a narrow group from above, where its title is written.
    pub top_entry: f64,
    /// Whether two groups of the same kind should look alike.
    pub alike_groups: bool,
}

/// Cost of each column that an element covers past its first one, even with room to spare: the size of a box tells how much
/// it matters. A shape that a long side distorts pays more.
const STRETCH: f64 = 4.0;
const DISTORTION: f64 = 18.0;
/// Cost of a turn on the main path of a numbered diagram, before and after it is drawn.
const NUMBERED: f64 = 12.0;
/// Elements from which a diagram needs a whole page.
const LARGE: usize = 20;

impl Profile {
    /// Those of an architecture.
    pub const STANDARD: Self = Self {
        ratio: (1.1, 1.9),
        reversal: 22.0,
        fold: 22.0,
        bend: 9.0,
        askew: 12.0,
        crossing: 45.0,
        obstacle: 35.0,
        interposed: 0.0,
        spine: 0.0,
        corner: 1.0,
        turn: 0.0,
        detour: 0.0,
        climb: 0.0,
        twins: 18.0,
        width: 75.0,
        vacancy: 800.0,
        group_vacancy: 800.0,
        span: 4,
        top_entry: 3.0,
        alike_groups: false,
    };

    /// Cost of each column that an element covers past its first one. The highlighted one deserves its size, and an
    /// end stands between two columns without filling them.
    pub fn widening(&self, node: &Node) -> f64 {
        if node.role.is_terminal() {
            return 0.0;
        }
        let width = if node.highlighted { self.width / 4.0 } else { self.width };
        width + if is_stretchable(node) { STRETCH } else { DISTORTION }
    }

    pub fn of(diagram: &Diagram) -> Self {
        let profile = diagram.kind.traits.weights;
        // What revolves around a hub has no direction, so it can be as high as it is wide. A large diagram fills
        // a page, where a narrow one keeps larger texts.
        let is_free = diagram.nodes.len() > LARGE || !hubs(diagram).is_empty();
        let lowest = if is_free { profile.ratio.0.min(0.8) } else { profile.ratio.0 };
        // A small drawing has room for wide boxes and airy groups.
        let crowding = diagram.crowding();
        // The reader follows the numbers along the main path.
        let least = if diagram.is_numbered() { NUMBERED } else { 0.0 };
        Self {
            ratio: (lowest, profile.ratio.1),
            spine: profile.spine.max(least),
            turn: profile.turn.max(least),
            width: profile.width * crowding,
            group_vacancy: profile.group_vacancy * crowding,
            ..profile
        }
    }
}
