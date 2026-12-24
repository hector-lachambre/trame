//! What a good composition is, for each kind of diagram.

use super::place::hubs;
use crate::model::{Diagram, DiagramKind, Node};

/// The way a diagram is read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Flow {
    Rightward,
    Downward,
}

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
    /// What a bend of the main path costs on top of the others, once it is drawn.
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

/// Elements from which a diagram needs a whole page.
const LARGE: usize = 20;

impl Profile {
    /// Cost of each column that an element covers past its first one. The highlighted one deserves its size.
    pub fn widening(&self, node: &Node) -> f64 {
        if node.highlighted { self.width / 4.0 } else { self.width }
    }

    pub fn of(diagram: &Diagram) -> Self {
        let profile = Self::of_kind(diagram.kind);
        // What revolves around a hub has no direction, so it can be as high as it is wide. A large diagram fills
        // a page, where a narrow one keeps larger texts.
        let is_free = diagram.nodes.len() > LARGE || !hubs(diagram).is_empty();
        let lowest = if is_free { profile.ratio.0.min(0.8) } else { profile.ratio.0 };
        // A small drawing has room for wide boxes and airy groups.
        let crowding = diagram.crowding();
        Self {
            ratio: (lowest, profile.ratio.1),
            width: profile.width * crowding,
            group_vacancy: profile.group_vacancy * crowding,
            ..profile
        }
    }

    fn of_kind(kind: DiagramKind) -> Self {
        let architecture = Self {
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
        match kind {
            DiagramKind::Flowchart => Self {
                ratio: (0.8, 1.8),
                fold: 5.0,
                bend: 6.0,
                askew: 0.0,
                crossing: 14.0,
                obstacle: 13.0,
                spine: 12.0,
                climb: 60.0,
                vacancy: 0.0,
                group_vacancy: 0.0,
                span: 1,
                ..architecture
            },
            // The life of an object is a path, and going back is a normal part of it.
            DiagramKind::States => Self {
                ratio: (0.8, 1.8),
                fold: 5.0,
                bend: 8.0,
                askew: 4.0,
                crossing: 30.0,
                obstacle: 20.0,
                spine: 12.0,
                corner: 3.0,
                detour: 8.0,
                climb: 60.0,
                vacancy: 0.0,
                group_vacancy: 0.0,
                span: 1,
                ..architecture
            },
            // Relations have no direction: an entity stands near the ones it is related to.
            DiagramKind::Entities => Self {
                ratio: (0.9, 1.8),
                reversal: 8.0,
                fold: 8.0,
                interposed: 70.0,
                twins: 0.0,
                span: 1,
                ..architecture
            },
            // The lanes give a swimlane its proportions.
            DiagramKind::Swimlane => Self { ratio: (0.6, 3.4), span: 1, ..architecture },
            DiagramKind::Aws => Self { alike_groups: true, twins: 150.0, ..architecture },
            DiagramKind::Architecture
            | DiagramKind::ArchitectureDelta
            | DiagramKind::Sequence
            | DiagramKind::Timeline
            | DiagramKind::GitGraph => architecture,
        }
    }
}
