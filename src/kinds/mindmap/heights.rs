//! The heights: ideas one under the other in the order of the source, and each one in the middle of those it holds.

use super::idea::Idea;
use crate::kinds::nesting::Nesting;
use crate::model::NodeId;

/// Between two runs, when the texts have one line.
struct Pitches {
    leaves: f64,
    /// When one of them holds others.
    branches: f64,
    mains: f64,
}

const USUAL: Pitches = Pitches { leaves: 52.0, branches: 76.0, mains: 112.0 };
const DENSE: Pitches = Pitches { leaves: 48.0, branches: 68.0, mains: 100.0 };
/// From so many ideas on, they are closer to each other.
const MANY: usize = 48;
/// The most that a shorter side adds between two main branches, or between the ideas of its only one.
const MAIN_STRETCH: f64 = 32.0;
const STRETCH: f64 = 16.0;

/// How far a branch goes above its run and below it, with everything it holds. The line of a name is not counted.
#[derive(Debug, Clone, Copy, Default)]
pub struct Extent {
    pub above: f64,
    pub below: f64,
}

pub struct Heights<'a> {
    nesting: &'a Nesting<'a>,
    ideas: &'a [Idea<'a>],
    pitches: Pitches,
    pub extents: Vec<Extent>,
    /// From the run that an idea comes from, or from the middle of the subject, down to its own.
    pub shifts: Vec<f64>,
}

impl<'a> Heights<'a> {
    pub fn new(nesting: &'a Nesting<'a>, ideas: &'a [Idea<'a>]) -> Self {
        let count = ideas.len();
        let pitches = if count < MANY { USUAL } else { DENSE };
        let (extents, shifts) = (vec![Extent::default(); count], vec![0.0; count]);
        let mut heights = Self { nesting, ideas, pitches, extents, shifts };
        (0..count).rev().for_each(|id| heights.settle(id, 0.0));
        heights
    }

    /// Places what an idea holds, with `stretch` more between them.
    fn settle(&mut self, id: NodeId, stretch: f64) {
        let children = &self.nesting.children[id];
        let extra = self.ideas[id].extra;
        let (runs, height) = self.stack(children, stretch);
        let middle = match runs[..] {
            [] => 0.0,
            [first, ..] => f64::midpoint(first, runs[runs.len() - 1]),
        };
        self.extents[id] = Extent { above: extra.max(middle), below: height - middle };
        for (&child, run) in children.iter().zip(runs) {
            self.shifts[child] = run - middle;
        }
    }

    /// The runs of neighbours, from the top of the first one, and the height of them all.
    fn stack(&self, ids: &[NodeId], stretch: f64) -> (Vec<f64>, f64) {
        let mut runs = Vec::with_capacity(ids.len());
        let mut bottom = 0.0;
        for (at, &id) in ids.iter().enumerate() {
            let gap = if at == 0 { 0.0 } else { self.pitch(ids[at - 1], id) + stretch };
            let run = bottom + gap + self.extents[id].above;
            runs.push(run);
            bottom = run + self.extents[id].below;
        }
        (runs, bottom)
    }

    fn pitch(&self, above: NodeId, below: NodeId) -> f64 {
        if self.nesting.depths[below] == 0 {
            self.pitches.mains
        } else if self.nesting.is_leaf(above) && self.nesting.is_leaf(below) {
            self.pitches.leaves
        } else {
            self.pitches.branches
        }
    }

    /// The height of each run of main branches that starts with the first one, then of each one that ends with the last.
    pub fn sides(&self, mains: &[NodeId]) -> (Vec<f64>, Vec<f64>) {
        let height = |id: NodeId| self.extents[id].above + self.extents[id].below;
        let add = |total: &mut f64, id: &NodeId| {
            *total += height(*id) + self.pitches.mains;
            Some(*total - self.pitches.mains)
        };
        let from_start = mains.iter().scan(0.0, add).collect();
        let mut to_end: Vec<f64> = mains.iter().rev().scan(0.0, add).collect();
        to_end.reverse();
        (from_start, to_end)
    }

    /// Centres both sides on the subject, the shorter one with more air.
    pub fn balance(&mut self, sides: [&[NodeId]; 2]) {
        let heights = sides.map(|side| self.stack(side, 0.0).1);
        let tallest = heights[0].max(heights[1]);
        for (side, height) in sides.into_iter().zip(heights) {
            let missing = tallest - height;
            let share = |count: usize| missing / (count - 1) as f64;
            let mut stretch = 0.0;
            match *side {
                [only] if self.nesting.children[only].len() > 1 => {
                    self.settle(only, share(self.nesting.children[only].len()).min(STRETCH));
                }
                [_, _, ..] => stretch = share(side.len()).min(MAIN_STRETCH),
                _ => {}
            }
            let (runs, height) = self.stack(side, stretch);
            for (&main, run) in side.iter().zip(runs) {
                self.shifts[main] = run - height / 2.0;
            }
        }
    }
}
