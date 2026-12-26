//! Git graphs: one line per branch, time from left to right, in the order of the source.

mod history;

use std::collections::BTreeSet;

use super::Kind;
use crate::diagnostic::Result;
use crate::geometry::{Point, Rect, Size};
use crate::model::Diagram;
use crate::shapes::ceil8;
use crate::svg::{Anchor, Canvas, MARGIN, num};
use crate::text::{Fonts, GROUP_TITLE, LABEL, Style};
use crate::theme::Theme;

use history::GRAMMAR;
pub use history::History;
use history::{Branch, BranchId, Commit, CommitId};

impl History {
    /// Whether a branch goes on after the last commit: nothing says that it is over.
    fn is_open(&self, branch: BranchId) -> bool {
        let is_last = |id: &CommitId| {
            let commit = &self.commits[*id];
            commit.branch == branch || commit.merged.is_some_and(|merged| self.commits[merged].branch == branch)
        };
        let last = (0..self.commits.len()).rev().find(is_last);
        last.is_some_and(|id| self.commits[id].branch == branch)
    }

    /// Whether a branch goes through the whole drawing: the first one, and an open one that starts before any work is done.
    fn is_permanent(&self, branch: BranchId) -> bool {
        let is_first = |origin: CommitId| self.commits[..=origin].iter().all(|commit| commit.branch == 0);
        self.is_open(branch) && self.branches[branch].origin.is_none_or(is_first)
    }

    /// Whether a commit is only a moment of its branch, which has no dot: it says nothing, and merges nothing.
    fn is_quiet(&self, id: CommitId) -> bool {
        let commit = &self.commits[id];
        commit.message.is_none() && commit.tag.is_none() && commit.merged.is_none()
    }

    /// Whether it stands for the work on a branch that ends, drawn as dashes. Where another branch starts, the line is full.
    fn is_dashed(&self, id: CommitId) -> bool {
        let is_origin = self.branches.iter().any(|branch| branch.origin == Some(id));
        self.is_quiet(id) && !is_origin && !self.is_permanent(self.commits[id].branch)
    }

    /// What a branch is for, as teams write it: `feature` for `feature/search`.
    fn role(&self, branch: BranchId) -> &str {
        self.branches[branch].title.split_once('/').map_or("", |(role, _)| role)
    }

    /// The curves between two branches.
    fn turns(&self) -> Vec<Turn> {
        let leaving = self.branches.iter().enumerate().filter_map(|(branch, Branch { origin, .. })| {
            let column = (*origin).filter(|_| !self.is_permanent(branch))?;
            Some(Turn { column, from: self.commits[column].branch, to: branch, is_merge: false })
        });
        let merges = self.commits.iter().enumerate().filter_map(|(column, commit)| {
            let from = self.commits[commit.merged?].branch;
            Some(Turn { column, from, to: commit.branch, is_merge: true })
        });
        leaving.chain(merges).collect()
    }
}

/// The curve of a branch that leaves a commit, just after it, or that is merged into one, just before it.
#[derive(Debug, Clone, Copy)]
struct Turn {
    column: CommitId,
    from: BranchId,
    to: BranchId,
    is_merge: bool,
}

impl Turn {
    /// Its moment, on a scale where the commits are 4 apart.
    fn moment(self) -> usize {
        if self.is_merge { 4 * self.column - 1 } else { 4 * self.column + 1 }
    }

    /// The branch it is a part of.
    fn owner(self) -> BranchId {
        if self.is_merge { self.from } else { self.to }
    }

    /// The lanes it joins, from top to bottom.
    fn lanes(self, lanes: &[usize]) -> (usize, usize) {
        let (a, b) = (lanes[self.from], lanes[self.to]);
        (a.min(b), a.max(b))
    }
}

/// Gives a lane to each branch. The first one stays at the top. Each other branch takes, in turn, the place that
/// costs the least: a lane of its own between two others, or one whose branch is over. Then each one is
/// moved again, now that the others are known, as long as the drawing gets simpler.
fn assign_lanes(history: &History, turns: &[Turn]) -> Vec<usize> {
    const ROUNDS: usize = 4;
    let lives: Vec<(usize, usize)> = (0..history.branches.len()).map(|branch| life(history, turns, branch)).collect();
    let mut lanes: Vec<Option<usize>> = vec![None; lives.len()];
    lanes[0] = Some(0);
    for _ in 0..ROUNDS {
        let before = lanes.clone();
        for branch in 1..lives.len() {
            lanes[branch] = None;
            close_ranks(&mut lanes);
            let count = lanes.iter().flatten().max().map_or(0, |last| last + 1);
            let shared = (1..count).map(|lane| (lane, false));
            let own = (1..=count).map(|lane| (lane, true));
            let places = own.chain(shared).filter_map(|(lane, is_new)| {
                let mut lanes = lanes.clone();
                if is_new {
                    lanes.iter_mut().flatten().filter(|other| **other >= lane).for_each(|other| *other += 1);
                }
                lanes[branch] = Some(lane);
                Some((lane_cost(history, &lanes, &lives, turns)?, lanes))
            });
            lanes = places.min_by_key(|(cost, _)| *cost).expect("a new lane is always free").1;
        }
        if lanes == before {
            break;
        }
    }
    lanes.into_iter().flatten().collect()
}

/// Removes the lanes that no branch uses.
fn close_ranks(lanes: &mut [Option<usize>]) {
    let used: BTreeSet<usize> = lanes.iter().flatten().copied().collect();
    for lane in lanes.iter_mut().flatten() {
        *lane = used.range(..*lane).count();
    }
}

/// First and last moments of the line of a branch, those where another one leaves it included.
fn life(history: &History, turns: &[Turn], branch: BranchId) -> (usize, usize) {
    let commits =
        history.commits.iter().enumerate().filter(|(_, commit)| commit.branch == branch).map(|(id, _)| 4 * id);
    let own = turns.iter().filter(|turn| turn.owner() == branch || turn.from == branch).map(|turn| turn.moment());
    let moments = || commits.clone().chain(own.clone());
    let start = if history.is_permanent(branch) { 0 } else { moments().min().unwrap_or(0) };
    let end = if history.is_open(branch) { 4 * history.commits.len() } else { moments().max().unwrap_or(0) };
    (start, end)
}

/// How hard the lines are to follow, or none when two branches would share a lane at the same time.
fn lane_cost(
    history: &History,
    lanes: &[Option<usize>],
    lives: &[(usize, usize)],
    turns: &[Turn],
) -> Option<(usize, usize)> {
    /// Between two permanent branches, for one that only has to do with a single one of them.
    const INTRUSION: usize = 60;
    /// Two branches of different roles that follow each other closely on a lane look like the same work.
    const CONFUSION: usize = 45;
    const CLOSELY: usize = 4;
    const CROSSING: usize = 100;
    const LANE: usize = 15;
    const DISTANCE: usize = 10;
    let placed = || lanes.iter().enumerate().filter_map(|(branch, lane)| Some((branch, (*lane)?)));
    let mut confused = 0;
    for (a, lane) in placed() {
        for (b, _) in placed().filter(|&(b, other)| b > a && other == lane) {
            if lives[a].0 <= lives[b].1 && lives[b].0 <= lives[a].1 {
                return None;
            }
            let gap = if lives[a].1 < lives[b].0 { lives[b].0 - lives[a].1 } else { lives[a].0 - lives[b].1 };
            confused += usize::from(gap <= CLOSELY && history.role(a) != history.role(b));
        }
    }
    let mut cost = CONFUSION * confused + LANE * placed().map(|(_, lane)| lane).max().unwrap_or(0);
    let borders: Vec<usize> =
        placed().filter(|&(branch, _)| history.is_permanent(branch)).map(|(_, lane)| lane).collect();
    for (branch, lane) in placed().filter(|&(branch, _)| !history.is_permanent(branch)) {
        let others = turns.iter().filter(|turn| turn.owner() == branch);
        let others = others.filter_map(|turn| lanes[if turn.from == branch { turn.to } else { turn.from }]);
        let sides: BTreeSet<bool> = others.map(|other| other < lane).collect();
        let is_between = borders.iter().any(|border| *border < lane) && borders.iter().any(|border| *border > lane);
        cost += if is_between && sides.len() == 1 { INTRUSION } else { 0 };
    }
    // For the same cost, the first branches stay the closest to the ones they come from.
    let mut lateness = 0;
    for turn in turns {
        let (Some(from), Some(to)) = (lanes[turn.from], lanes[turn.to]) else { continue };
        let (top, bottom) = (from.min(to), from.max(to));
        cost += DISTANCE * (bottom - top);
        lateness += (bottom - top) * (4 * history.commits.len() - turn.moment());
        for (branch, lane) in placed().filter(|(_, lane)| (top..=bottom).contains(lane)) {
            let (start, end) = lives[branch];
            if lane != from && lane != to && start < turn.moment() && turn.moment() < end {
                cost += CROSSING;
            }
        }
    }
    Some((cost, lateness))
}

pub static KIND: Kind = Kind {
    name: "git-graph",
    help: "Branches, commits and merges",
    page: include_str!("../../docs/kinds/git-graph.md"),
    grammar: GRAMMAR,
    render: Some(render),
    ..Kind::GRAPH
};

const LINE_WIDTH: f64 = 3.0;
const DOT: f64 = 6.5;
/// A commit with a version is larger.
const VERSION_DOT: f64 = 8.0;
/// Between two commits, at least and at most.
const STEPS: (f64, f64) = (36.0, 144.0);
/// Width of the commits and of their texts on a canvas of 1200.
const COMFORTABLE: f64 = 1200.0 - 2.0 * MARGIN;
/// From this width on, the messages also change sides.
const CROWDED: f64 = 1440.0 - 2.0 * MARGIN;
/// Beyond this width, the texts get small on a page of 1200 pixels: curves do not widen the drawing any more.
const READABLE: f64 = 1800.0 - 2.0 * MARGIN;
/// How much wider a long history may get for wide curves.
const SOFTNESS: f64 = 1.1;
/// Widest line of a message, for its smallest size. A long history takes the next one before it gets wider.
const MESSAGE_WIDTHS: [f64; 3] = [184.0, 152.0, 128.0];
const MOST_LINES: usize = 3;
/// Width of the curves: this much, plus a part of the height they climb. A long history has narrower ones.
const CURVE_WIDTH: f64 = 56.0;
const CURVE_SLOPE: f64 = 0.4;
const WIDEST_CURVE: f64 = 176.0;
/// Among the branches that leave a commit on the same side, each one is this much wider than the next higher one, so that
/// their curves part at once and never cross.
const FORK: f64 = 28.0;
/// Radius of a curve where it leaves a line, as long as it does not have to stand up straight for it.
const CURVE_RADIUS: f64 = 26.0;
/// From the line of a branch to the top and to the bottom of its name, which is at the same height.
const NAME_REACH: f64 = 13.0;
/// The same to the bottom and to the top of a name over its line.
const NAME_ABOVE: (f64, f64) = (12.0, 36.0);
/// The dashes that lead from a name to its line: their shortest length, and the space at both ends.
const LEADER: f64 = 32.0;
const LEADER_GAP: f64 = 10.0;
/// A name goes to the margin when its branch starts in this first part of the history. The dashes are long after that.
const EARLY: f64 = 0.25;
/// From the start of the permanent branches to the first commit.
const LEAD_IN: f64 = 32.0;
/// Between a commit and its line.
const HALO: f64 = 3.5;
/// Around the commits without a text, which are dashes.
const QUIET_REACH: f64 = 21.0;
/// The full line on both sides of these dashes.
const QUIET_GAP: f64 = 10.0;
/// Between two things at the same height, and between two texts.
const CLEARANCE: f64 = 12.0;
const TEXT_CLEARANCE: f64 = 24.0;
const CURVE_CLEARANCE: f64 = 18.0;
/// From a line to the texts above and below it.
const TEXT_OFFSET: f64 = 18.0;
const NARROWEST_LANE: f64 = 56.0;

/// Something that needs room around a commit.
struct Slot {
    left: f64,
    right: f64,
    top: f64,
    bottom: f64,
    shape: Shape,
}

#[derive(Clone, Copy)]
enum Shape {
    Text,
    Dot { lane: usize },
    Curve { curve: Curve, lanes: (usize, usize) },
}

impl Slot {
    fn curve(curve: Curve, lanes: (usize, usize)) -> Self {
        let Curve { from, to } = curve;
        let (top, bottom) = (from.y.min(to.y), from.y.max(to.y));
        Self { left: from.x, right: to.x, top, bottom, shape: Shape::Curve { curve, lanes } }
    }

    /// Its left and right edges between two heights.
    fn edges(&self, top: f64, bottom: f64) -> (f64, f64) {
        let Shape::Curve { curve, .. } = self.shape else { return (self.left, self.right) };
        let (a, b) = (curve.x_at(top), curve.x_at(bottom));
        (a.min(b), a.max(b))
    }

    /// How far to the right of the commit of `before` its own commit has to be, for the two not to touch.
    fn distance_from(&self, before: &Slot) -> Option<f64> {
        const HEIGHTS: usize = 6;
        let clearance = match (self.shape, before.shape) {
            (Shape::Text, Shape::Text) => TEXT_CLEARANCE,
            // Commits are kept apart by their step, and a curve meets those of the two lines it joins.
            (Shape::Dot { .. }, Shape::Dot { .. }) => return None,
            (Shape::Dot { lane }, Shape::Curve { lanes, .. }) | (Shape::Curve { lanes, .. }, Shape::Dot { lane })
                if lane == lanes.0 || lane == lanes.1 =>
            {
                return None;
            }
            (Shape::Text, Shape::Curve { .. }) | (Shape::Curve { .. }, Shape::Text) => CURVE_CLEARANCE,
            _ => CLEARANCE,
        };
        let (top, bottom) = (self.top.max(before.top), self.bottom.min(before.bottom));
        if top >= bottom {
            return None;
        }
        let height = (bottom - top) / HEIGHTS as f64;
        let distances = (0..HEIGHTS).map(|i| {
            let from = top + i as f64 * height;
            before.edges(from, from + height).1 + clearance - self.edges(from, from + height).0
        });
        distances.max_by(f64::total_cmp)
    }
}

/// Where the texts of a commit go: the side of its line, then their edge.
#[derive(Debug, Clone, Copy)]
struct Place {
    is_above: bool,
    align: Align,
    /// How much it disturbs the reading.
    cost: f64,
}

#[derive(Debug, Clone, Copy)]
enum Align {
    Center,
    /// To the right of the commit.
    Start,
    /// To the left of the commit.
    End,
    /// To the right of the curves that leave the commit.
    Beyond,
}

impl Place {
    /// Left and right of a block of this width, from its commit.
    fn reach(self, width: f64, curve: f64) -> (f64, f64) {
        const OVERHANG: f64 = 4.0;
        match self.align {
            Align::Center => (-width / 2.0, width / 2.0),
            Align::Start => (-OVERHANG, width - OVERHANG),
            Align::End => (OVERHANG - width, OVERHANG),
            Align::Beyond => (curve + CLEARANCE, curve + CLEARANCE + width),
        }
    }
}

/// The texts of a commit: its tag, then the lines of its message.
struct Block {
    tag: Option<Piece>,
    lines: Vec<Piece>,
}

/// A line of a message, or a tag.
struct Piece {
    text: String,
    is_tag: bool,
    width: f64,
    height: f64,
}

impl Block {
    fn is_empty(&self) -> bool {
        self.tag.is_none() && self.lines.is_empty()
    }

    /// The pieces from the closest to the commit to the farthest, with the distances of their edges to its line. The
    /// tag is always the closest, and the message reads downwards on both sides.
    fn stack(&self, is_above: bool) -> impl Iterator<Item = (&Piece, (f64, f64))> {
        let count = self.lines.len();
        let lines = (0..count).map(move |index| &self.lines[if is_above { count - 1 - index } else { index }]);
        self.tag.iter().chain(lines).scan(TEXT_OFFSET, |next, piece| {
            let near = *next;
            *next += piece.height;
            Some((piece, (near, near + piece.height)))
        })
    }

    /// The room it takes on its side of the line.
    fn height(&self) -> f64 {
        self.stack(false).last().map_or(DOT, |(_, (_, far))| far)
    }
}

/// What stays the same while the texts look for their places.
struct Plan<'a> {
    history: &'a History,
    turns: Vec<Turn>,
    lanes: Vec<usize>,
    texts: Texts,
    /// Width of the name of each branch, and where it stands.
    names: Vec<f64>,
    sides: Vec<Side>,
}

/// Where the name of a branch stands, at the height of its line.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Side {
    /// In the margin, with the others.
    Margin,
    /// Before the curve by which the branch comes, or after the last one by which it goes.
    Before,
    After,
    /// Over the start of the line, when there is no room at its height.
    Above,
}

fn render(diagram: &Diagram, theme: &Theme, fonts: &Fonts) -> Result<String> {
    let history = &diagram.history;
    let turns = history.turns();
    let lanes = assign_lanes(history, &turns);
    let texts = Texts::new(history);
    let names = history.branches.iter().map(|branch| fonts.width(&branch.title, texts.name)).collect();
    let sides = (0..history.branches.len())
        .map(|branch| if history.is_permanent(branch) { Side::Margin } else { Side::Before })
        .collect();
    let mut plan = Plan { history, turns, lanes, texts, names, sides };

    let (blocks, places) = plan.arrange(fonts);
    plan.choose_sides(&blocks, &places);
    // The widest curves that fit, then the largest step, then the commits even out what the texts keep apart.
    let mut shape = plan.shape(&blocks, &places);
    plan.widen(&mut shape, &blocks, &places);
    let widest = plan.width(&shape, &blocks, &places, STEPS.0).max(COMFORTABLE);
    let step = descending(STEPS, 2.0).find(|&step| plan.width(&shape, &blocks, &places, step) <= widest);
    let (columns, content) = plan.spacing(&shape, &blocks, &places, step.unwrap_or(STEPS.0)).spread();

    let mut canvas = Canvas::new(theme, fonts);
    let (width, top) = canvas.header(diagram, content);
    let left = ((width - content) / 2.0).round();
    let columns: Vec<f64> = columns.into_iter().map(|x| left + x).collect();
    let shape = shape.moved_down(top);
    plan.draw(&mut canvas, &shape, (&columns, left + content), &blocks, &places);
    Ok(canvas.finish(diagram, Size { width, height: ceil8(shape.bottom + MARGIN) }))
}

fn descending((smallest, largest): (f64, f64), by: f64) -> impl Iterator<Item = f64> {
    (0..).map(move |i| largest - by * f64::from(i)).take_while(move |value| *value >= smallest)
}

/// The texts of a history. A page of 1200 pixels shrinks a long one, so its texts start from a larger size: 18 for the
/// messages up to 14 commits, 22 from 24 on.
struct Texts {
    message: Style,
    name: Style,
}

impl Texts {
    fn new(history: &History) -> Self {
        let crowding = ((history.commits.len() as f64 - 14.0) / 10.0).clamp(0.0, 1.0);
        let size = LABEL.size + (4.0 * crowding).round();
        Self { message: Style { size, line_height: size + 6.0, ..LABEL }, name: Style { size, ..LABEL } }
    }

    fn tag(&self) -> Style {
        Style { size: self.message.size, line_height: self.message.line_height, ..GROUP_TITLE }
    }
}

fn measure(commit: &Commit, limit: f64, texts: &Texts, fonts: &Fonts) -> Block {
    let style = texts.message;
    let mut limit = limit * style.size / LABEL.size;
    let lines = commit.message.as_ref().map_or_else(Vec::new, |message| {
        loop {
            let lines = fonts.wrap(message, style, limit);
            if lines.len() <= MOST_LINES {
                return lines;
            }
            limit += 16.0;
        }
    });
    let line = |text: String| {
        let width = fonts.width(&text, style);
        Piece { text, is_tag: false, width, height: style.line_height }
    };
    let tag = |text: &String| {
        let width = fonts.width(text, texts.tag()).ceil();
        Piece { text: text.clone(), is_tag: true, width, height: style.line_height }
    };
    Block { tag: commit.tag.as_ref().map(tag), lines: lines.into_iter().map(line).collect() }
}

/// The smallest distances between the commits, and what each one needs up to the edges of the drawing.
struct Spacing {
    left: Vec<f64>,
    right: Vec<f64>,
    /// From a commit to one before it.
    between: Vec<Vec<f64>>,
}

impl Spacing {
    /// Every commit as far to the left as possible.
    fn pack(&self) -> Vec<f64> {
        let mut columns = Vec::with_capacity(self.left.len());
        for column in 0..self.left.len() {
            columns.push(self.earliest(&columns, column));
        }
        columns
    }

    fn earliest(&self, columns: &[f64], column: CommitId) -> f64 {
        let after = columns[..column].iter().zip(&self.between[column]).map(|(x, distance)| x + distance);
        after.fold(self.left[column], f64::max)
    }

    fn width(&self, columns: &[f64]) -> f64 {
        columns.iter().zip(&self.right).map(|(x, right)| x + right).fold(0.0, f64::max).ceil()
    }

    /// The same width with steps as even as possible: each commit moves towards the middle of its neighbours.
    fn spread(&self) -> (Vec<f64>, f64) {
        const ROUNDS: usize = 400;
        let mut columns = self.pack();
        let width = self.width(&columns);
        for _ in 0..ROUNDS {
            for column in 1..columns.len().saturating_sub(1) {
                let later = (column + 1..columns.len()).map(|next| columns[next] - self.between[next][column]);
                let latest = later.fold(width - self.right[column], f64::min);
                let middle = f64::midpoint(columns[column - 1], columns[column + 1]);
                columns[column] = middle.min(latest).max(self.earliest(&columns, column));
            }
        }
        (columns.into_iter().map(f64::round).collect(), width)
    }
}

impl Plan<'_> {
    fn lane(&self, commit: CommitId) -> usize {
        self.lanes[self.history.commits[commit].branch]
    }

    fn lane_count(&self) -> usize {
        self.lanes.iter().max().map_or(1, |last| last + 1)
    }

    /// Whether a curve touches `commit` on this side of its line: before it, after it.
    fn curves_at(&self, commit: CommitId, is_above: bool) -> (bool, bool) {
        let lane = self.lane(commit);
        let on_side = |turn: &&Turn| {
            let (top, bottom) = turn.lanes(&self.lanes);
            turn.column == commit && if is_above { top < lane } else { bottom > lane }
        };
        let mut turns = self.turns.iter().filter(on_side).map(|turn| turn.is_merge);
        let before = turns.clone().any(|is_merge| is_merge);
        (before, turns.any(|is_merge| !is_merge))
    }

    /// The places where no curve of the commit itself runs over its texts, the best first.
    fn places(&self, commit: CommitId, prefers_above: bool) -> Vec<Place> {
        let mut places: Vec<Place> = Vec::new();
        for is_above in [prefers_above, !prefers_above] {
            let side = if is_above == prefers_above { 0.0 } else { 90.0 };
            let (before, after) = self.curves_at(commit, is_above);
            let aligned = [
                (!before && !after, 0.0, Align::Center),
                (before && !after, 16.0, Align::Start),
                (after && !before, 18.0, Align::End),
                (after, 60.0, Align::Beyond),
            ];
            let free = aligned.into_iter().filter(|(is_free, ..)| *is_free);
            places.extend(free.map(|(_, cost, align)| Place { is_above, align, cost: side + cost }));
        }
        places.sort_by(|a, b| a.cost.total_cmp(&b.cost));
        places
    }

    /// The side of the messages of a branch: the outer one for the first and the last lanes, the one with the
    /// fewest curves for the others.
    fn prefers_above(&self, branch: BranchId) -> bool {
        let lane = self.lanes[branch];
        let busy = |is_above: bool| {
            let commits = (0..self.history.commits.len()).filter(|&id| self.history.commits[id].branch == branch);
            commits.map(|id| self.curves_at(id, is_above)).map(|(a, b)| usize::from(a) + usize::from(b)).sum::<usize>()
        };
        lane == 0 || (lane + 1 < self.lane_count() && busy(true) < busy(false))
    }

    /// Wraps the texts and gives them their places. Each message takes the best place of its commit, on lines that get
    /// shorter while the drawing is too wide. When that is not enough, the messages change sides where it is
    /// worth it: from those best places, then from sides that alternate along each branch.
    fn arrange(&self, fonts: &Fonts) -> (Vec<Block>, Vec<Place>) {
        let commits = &self.history.commits;
        let choices: Vec<Vec<Place>> =
            (0..commits.len()).map(|id| self.places(id, self.prefers_above(commits[id].branch))).collect();
        let best: Vec<Place> = choices.iter().map(|choices| choices[0]).collect();
        let measured =
            |limit: f64| commits.iter().map(|commit| measure(commit, limit, &self.texts, fonts)).collect::<Vec<_>>();
        let [.., last] = MESSAGE_WIDTHS;
        let narrowest = self.narrowest(&measured(last), &best).max(COMFORTABLE);
        let fits = |limit: &f64| self.narrowest(&measured(*limit), &best) <= narrowest;
        let blocks = measured(MESSAGE_WIDTHS.into_iter().find(fits).unwrap_or(last));
        if self.narrowest(&blocks, &best) <= CROWDED {
            return (blocks, best);
        }
        let mut is_other_side = vec![false; self.history.branches.len()];
        let mut alternated = best.clone();
        for id in (0..commits.len()).filter(|&id| !blocks[id].is_empty()) {
            let is_other = &mut is_other_side[commits[id].branch];
            let side = best[id].is_above != *is_other;
            alternated[id] = *choices[id].iter().find(|place| place.is_above == side).unwrap_or(&best[id]);
            *is_other = !*is_other;
        }
        let starts = [best, alternated].map(|start| self.improve(&blocks, &choices, start));
        let (_, places) = starts.into_iter().min_by(|a, b| a.0.total_cmp(&b.0)).expect("there are two starts");
        (blocks, places)
    }

    /// Moves one message at a time, and keeps each move that makes the drawing better.
    fn improve(&self, blocks: &[Block], choices: &[Vec<Place>], mut places: Vec<Place>) -> (f64, Vec<Place>) {
        const ROUNDS: usize = 2;
        let cost = |places: &[Place]| {
            let excess = (self.narrowest(blocks, places) - CROWDED).max(0.0);
            excess + places.iter().map(|place| place.cost).sum::<f64>()
        };
        let mut lowest = cost(&places);
        for _ in 0..ROUNDS {
            for id in (0..blocks.len()).filter(|&id| !blocks[id].is_empty()) {
                for &choice in &choices[id] {
                    let before = std::mem::replace(&mut places[id], choice);
                    let moved = cost(&places);
                    if moved < lowest { lowest = moved } else { places[id] = before }
                }
            }
        }
        (lowest, places)
    }

    /// The width of the drawing with its narrowest curves and its smallest steps.
    fn narrowest(&self, blocks: &[Block], places: &[Place]) -> f64 {
        self.width(&self.shape(blocks, places), blocks, places, STEPS.0)
    }

    fn width(&self, shape: &Lines, blocks: &[Block], places: &[Place], step: f64) -> f64 {
        let spacing = self.spacing(shape, blocks, places, step);
        spacing.width(&spacing.pack())
    }

    /// The heights of the lanes, where the texts of two lanes never meet, and the narrowest curves between them.
    fn shape(&self, blocks: &[Block], places: &[Place]) -> Lines {
        let room = |lane: usize, is_above: bool| {
            let texts = blocks.iter().zip(places).enumerate();
            let texts = texts.filter(|(id, (_, place))| self.lane(*id) == lane && place.is_above == is_above);
            let names = self.sides.iter().zip(&self.lanes);
            let has_name = is_above && names.clone().any(|(side, own)| *side == Side::Above && *own == lane);
            texts.map(|(_, (block, _))| block.height()).fold(if has_name { NAME_ABOVE.1 } else { NAME_REACH }, f64::max)
        };
        let mut heights = vec![room(0, true)];
        for lane in 1..self.lane_count() {
            let texts = room(lane - 1, false) + room(lane, true) + CLEARANCE;
            heights.push(heights[lane - 1] + ceil8(texts.max(NARROWEST_LANE)));
        }
        let last = heights.len() - 1;
        let bottom = heights[last] + room(last, false);
        let mut lines = Lines { heights, bottom, widths: Vec::new() };
        let climbs = self.climbs(&lines);
        let width = |id: usize| {
            let id = self.entry(&climbs, id);
            let higher = |other: &usize| self.is_fork(&climbs, id, *other) && climbs[*other].abs() > climbs[id].abs();
            CURVE_WIDTH + FORK * (0..climbs.len()).filter(higher).count() as f64
        };
        lines.widths = (0..climbs.len()).map(width).collect();
        lines
    }

    /// How far down each curve goes.
    fn climbs(&self, shape: &Lines) -> Vec<f64> {
        self.turns
            .iter()
            .map(|turn| shape.heights[self.lanes[turn.to]] - shape.heights[self.lanes[turn.from]])
            .collect()
    }

    /// Whether two curves leave the same commit on the same side.
    fn is_fork(&self, climbs: &[f64], a: usize, b: usize) -> bool {
        let place = |id: usize| (self.turns[id].column, self.turns[id].is_merge, climbs[id] > 0.0);
        place(a) == place(b)
    }

    /// The curve by which a branch comes, for one by which it goes back up as much: both have the same width.
    fn entry(&self, climbs: &[f64], id: usize) -> usize {
        let is_entry = |other: &usize| {
            let turn = &self.turns[*other];
            !turn.is_merge && turn.owner() == self.turns[id].owner() && climbs[*other].abs() == climbs[id].abs()
        };
        (0..self.turns.len()).find(is_entry).unwrap_or(id)
    }

    /// Gives each curve the width that suits its height. When the drawing would get too wide, they all grow together,
    /// and those of a branch stop when one of them has no more room, or meets a name: its entry and its exit look alike.
    fn widen(&self, shape: &mut Lines, blocks: &[Block], places: &[Place]) {
        const ROUNDS: u32 = 12;
        let width = self.width(shape, blocks, places, STEPS.0);
        let widest = (SOFTNESS * width).min(READABLE).max(width).max(COMFORTABLE);
        let climbs = self.climbs(shape);
        let turns = 0..self.turns.len();
        let growth = |id: usize| {
            let id = self.entry(&climbs, id);
            let forks = turns.clone().filter(|&other| self.is_fork(&climbs, id, other));
            let highest = forks.map(|other| climbs[other].abs()).fold(0.0, f64::max);
            (CURVE_SLOPE * highest).min(WIDEST_CURVE - CURVE_WIDTH)
        };
        let growths: Vec<f64> = turns.clone().map(growth).collect();
        let narrowest = shape.widths.clone();
        let clashes = |shape: &Lines| -> usize {
            let columns = self.spacing(shape, blocks, places, STEPS.0).pack();
            (0..self.names.len()).map(|branch| self.clashes(branch, shape, &columns)).sum()
        };
        let fewest = clashes(shape);
        let mut groups: Vec<Vec<usize>> = Vec::new();
        for id in turns.clone() {
            let is_alike = |&other: &usize| {
                self.turns[id].owner() == self.turns[other].owner() || self.is_fork(&climbs, id, other)
            };
            let (alike, others): (Vec<_>, Vec<_>) = groups.into_iter().partition(|group| group.iter().any(is_alike));
            groups = others;
            groups.push(alike.into_iter().flatten().chain([id]).collect());
        }
        for round in 1..=ROUNDS {
            groups.retain(|group| {
                let before = shape.widths.clone();
                for &id in group {
                    shape.widths[id] = (narrowest[id] + growths[id] * f64::from(round) / f64::from(ROUNDS)).round();
                }
                let fits = self.width(shape, blocks, places, STEPS.0) <= widest && clashes(shape) <= fewest;
                if !fits {
                    shape.widths = before;
                }
                fits
            });
        }
    }

    /// The room that the step, the curves and the texts ask for.
    fn spacing(&self, shape: &Lines, blocks: &[Block], places: &[Place], step: f64) -> Spacing {
        let count = blocks.len();
        let mut spacing =
            Spacing { left: vec![0.0; count], right: vec![0.0; count], between: vec![vec![0.0; count]; count] };
        for column in 1..count {
            spacing.between[column][column - 1] = step;
        }
        // A curve ends before the first commit of its branch, and starts after the last one it merges.
        for (turn, &width) in self.turns.iter().zip(&shape.widths) {
            let (before, after) = if turn.is_merge {
                (self.history.commits[turn.column].merged, Some(turn.column))
            } else {
                (Some(turn.column), self.history.commits.iter().position(|commit| commit.branch == turn.to))
            };
            if let (Some(before), Some(after)) = (before, after) {
                let own = if turn.is_merge { before } else { after };
                let dashes = if self.history.is_dashed(own) { QUIET_REACH + QUIET_GAP } else { 0.0 };
                let distance = &mut spacing.between[after][before];
                *distance = distance.max(width + dashes);
            }
        }
        spacing.right[count - 1] = LEAD_IN;
        let slots = self.slots(shape, blocks, places);
        for (column, slot) in &slots {
            spacing.left[*column] = spacing.left[*column].max(-slot.left);
            spacing.right[*column] = spacing.right[*column].max(slot.right);
            for (before, other) in slots.iter().filter(|(before, _)| before < column) {
                if let Some(needed) = slot.distance_from(other) {
                    let distance = &mut spacing.between[*column][*before];
                    *distance = distance.max(needed);
                }
            }
        }
        spacing
    }

    /// What sits around each commit.
    fn slots(&self, shape: &Lines, blocks: &[Block], places: &[Place]) -> Vec<(CommitId, Slot)> {
        let text =
            |left: f64, right: f64, (top, bottom): (f64, f64)| Slot { left, right, top, bottom, shape: Shape::Text };
        let mut slots: Vec<(CommitId, Slot)> = (0..self.turns.len())
            .map(|id| {
                (self.turns[id].column, Slot::curve(self.curve(id, shape, 0.0), self.turns[id].lanes(&self.lanes)))
            })
            .collect();
        for (column, (block, place)) in blocks.iter().zip(places).enumerate() {
            let lane = self.lane(column);
            let y = shape.heights[lane];
            let dot = Slot { left: -DOT, right: DOT, top: y - DOT, bottom: y + DOT, shape: Shape::Dot { lane } };
            slots.push((column, dot));
            for (piece, (near, far)) in block.stack(place.is_above) {
                let (left, right) = place.reach(piece.width, self.leaving_width(column, place.is_above, shape));
                let span = if place.is_above { (y - far, y - near) } else { (y + near, y + far) };
                slots.push((column, text(left, right, span)));
            }
        }
        for (branch, &width) in self.names.iter().enumerate() {
            let (column, left) = self.name_place(branch, shape);
            // Its dashes need room too.
            let (before, after) = match self.sides[branch] {
                Side::Before => (0.0, LEADER_GAP + LEADER),
                Side::After => (LEADER_GAP + LEADER, 0.0),
                Side::Margin | Side::Above => (0.0, 0.0),
            };
            slots.push((column, text(left - before, left + width + after, self.name_band(branch, shape))));
        }
        slots
    }

    /// The curve of a turn whose commit is at `x`.
    fn curve(&self, id: usize, shape: &Lines, x: f64) -> Curve {
        let (turn, width) = (&self.turns[id], shape.widths[id]);
        let (left, right) = if turn.is_merge { (x - width, x) } else { (x, x + width) };
        let [from, to] = [turn.from, turn.to].map(|branch| shape.heights[self.lanes[branch]]);
        Curve { from: Point::new(left, from), to: Point::new(right, to) }
    }

    /// Width of the curves that leave a commit on one side.
    fn leaving_width(&self, commit: CommitId, is_above: bool, shape: &Lines) -> f64 {
        let lane = self.lane(commit);
        let turns = self.turns.iter().zip(&shape.widths);
        let leaving = turns
            .filter(|(turn, _)| turn.column == commit && !turn.is_merge && (self.lanes[turn.to] < lane) == is_above);
        leaving.map(|(_, width)| *width).fold(0.0, f64::max)
    }

    /// The commit that the name of a branch is placed from, and its left edge from there.
    fn name_place(&self, branch: BranchId, shape: &Lines) -> (CommitId, f64) {
        let away = LEADER + 2.0 * LEADER_GAP;
        let origin = self.turns.iter().position(|turn| !turn.is_merge && turn.to == branch);
        let last = self.turns.iter().enumerate().filter(|(_, turn)| turn.is_merge && turn.from == branch);
        let last = last.max_by_key(|(_, turn)| turn.column);
        match (self.sides[branch], origin, last) {
            (Side::Before, Some(origin), _) => {
                let bend = 0.5 * shape.widths[origin];
                (self.turns[origin].column, bend - away - self.names[branch])
            }
            (Side::After, _, Some((id, turn))) => (turn.column, away - 0.5 * shape.widths[id]),
            (Side::Above, Some(origin), _) => (self.turns[origin].column, shape.widths[origin]),
            _ => (0, -LEAD_IN - away - self.names[branch]),
        }
    }

    /// The top and the bottom of the name of a branch.
    fn name_band(&self, branch: BranchId, shape: &Lines) -> (f64, f64) {
        let y = shape.heights[self.lanes[branch]];
        match self.sides[branch] {
            Side::Above => (y - NAME_ABOVE.1, y - NAME_ABOVE.0),
            _ => (y - NAME_REACH, y + NAME_REACH),
        }
    }

    /// The curves, with the commits at these places.
    fn curves(&self, shape: &Lines, columns: &[f64]) -> Vec<Curve> {
        self.turns.iter().enumerate().map(|(id, turn)| self.curve(id, shape, columns[turn.column])).collect()
    }

    /// Where the line of a branch starts and stops: from the end of the curve it comes from to the start of the last one that
    /// leaves it for good, or to the edge of the drawing.
    fn span(&self, branch: BranchId, curves: &[Curve], columns: &[f64], right: f64) -> (f64, f64) {
        let turns = || self.turns.iter().zip(curves);
        let origin = turns().find(|(turn, _)| !turn.is_merge && turn.to == branch);
        let start = origin.map_or(columns[0] - LEAD_IN, |(_, curve)| curve.to.x);
        if self.history.is_open(branch) {
            return (start, right);
        }
        let commits = (0..columns.len()).filter(|&id| self.history.commits[id].branch == branch);
        let merges = turns().filter(|(turn, _)| turn.is_merge && turn.from == branch);
        let ends = commits.map(|id| columns[id]).chain(merges.map(|(_, curve)| curve.from.x));
        (start, ends.fold(0.0, f64::max))
    }

    /// The dashes between the name of a branch and its line.
    fn leader(&self, branch: BranchId, curves: &[Curve], shape: &Lines, columns: &[f64]) -> Option<(f64, f64)> {
        let y = shape.heights[self.lanes[branch]];
        let (column, left) = self.name_place(branch, shape);
        let left = columns[column] + left;
        let turns = || self.turns.iter().zip(curves);
        // A curve is close to the line well before it joins it.
        let near = |curve: &Curve, other: f64| curve.x_at(y + (other - y).signum() * LEADER_GAP);
        match self.sides[branch] {
            Side::Above => None,
            Side::After => {
                let merges = turns().filter(|(turn, _)| turn.is_merge && turn.from == branch);
                let last = merges.map(|(_, curve)| near(curve, curve.to.y)).fold(0.0, f64::max);
                Some((last + LEADER_GAP, left - LEADER_GAP))
            }
            Side::Margin | Side::Before => {
                let origin = turns().find(|(turn, _)| !turn.is_merge && turn.to == branch);
                let start = origin.map_or(columns[0] - LEAD_IN, |(_, curve)| near(curve, curve.from.y));
                Some((left + self.names[branch] + LEADER_GAP, start - LEADER_GAP))
            }
        }
    }

    /// How many lines the name of a branch and its dashes run into.
    fn clashes(&self, branch: BranchId, shape: &Lines, columns: &[f64]) -> usize {
        const HEIGHTS: usize = 4;
        let curves = self.curves(shape, columns);
        let y = shape.heights[self.lanes[branch]];
        let (column, left) = self.name_place(branch, shape);
        let name = (columns[column] + left - CLEARANCE, columns[column] + left + self.names[branch] + CLEARANCE);
        let (top, bottom) = self.name_band(branch, shape);
        let leader = self.leader(branch, &curves, shape, columns);
        let reach = leader.map_or(name, |(from, to)| (name.0.min(from), name.1.max(to)));
        let through = |curve: &Curve, height: f64| {
            let (above, below) = (curve.from.y.min(curve.to.y), curve.from.y.max(curve.to.y));
            (above < height && height < below).then(|| curve.x_at(height))
        };
        let is_in = |(from, to): (f64, f64), x: f64| from < x && x < to;
        let on_curves = self.turns.iter().zip(&curves).filter(|(turn, curve)| {
            let heights = (0..=HEIGHTS).map(|step| top + (bottom - top) * step as f64 / HEIGHTS as f64);
            let mut crossed = heights.filter_map(|height| through(curve, height));
            // Above its line, a name starts right where the curve of its own branch ends.
            let is_own = turn.owner() == branch && self.sides[branch] == Side::Above;
            let name = if is_own { (name.0 + CLEARANCE, name.1 - CLEARANCE) } else { name };
            crossed.any(|x| is_in(name, x))
                || (turn.owner() != branch && leader.is_some() && through(curve, y).is_some_and(|x| is_in(reach, x)))
        });
        let neighbours =
            (0..self.lanes.len()).filter(|&other| other != branch && self.lanes[other] == self.lanes[branch]);
        // Over its line, a name is out of the way of the others on it.
        let on_lines = neighbours.filter(|&other| {
            let (start, end) = self.span(other, &curves, columns, f64::INFINITY);
            leader.is_some() && start < reach.1 && reach.0 < end
        });
        on_curves.count() + on_lines.count()
    }

    /// Gives each name the place where it touches nothing and keeps the drawing narrow.
    fn choose_sides(&mut self, blocks: &[Block], places: &[Place]) {
        const CLASH: f64 = 10_000.0;
        const ROUNDS: usize = 2;
        let branches = 0..self.sides.len();
        let lives: Vec<(usize, usize)> = branches.clone().map(|id| life(self.history, &self.turns, id)).collect();
        for branch in std::iter::repeat_n(branches, ROUNDS).flatten().filter(|&id| !self.history.is_permanent(id)) {
            let start = lives[branch].0;
            let is_first = (0..lives.len())
                .all(|other| other == branch || self.lanes[other] != self.lanes[branch] || lives[other].0 > start);
            let is_early = start as f64 <= EARLY * 4.0 * self.history.commits.len() as f64;
            let sides = [
                (is_first && is_early, 0.0, Side::Margin),
                (true, 120.0, Side::Before),
                (!self.history.is_open(branch), 128.0, Side::After),
                (true, 300.0, Side::Above),
            ];
            let cost = |plan: &Self| {
                let shape = plan.shape(blocks, places);
                let spacing = plan.spacing(&shape, blocks, places, STEPS.0);
                let columns = spacing.pack();
                CLASH * plan.clashes(branch, &shape, &columns) as f64 + spacing.width(&columns).max(COMFORTABLE)
            };
            let mut best = (f64::INFINITY, self.sides[branch]);
            for (_, preference, side) in sides.into_iter().filter(|(is_possible, ..)| *is_possible) {
                self.sides[branch] = side;
                let cost = cost(self) + preference;
                if cost < best.0 {
                    best = (cost, side);
                }
            }
            self.sides[branch] = best.1;
        }
    }

    fn draw(
        &self,
        canvas: &mut Canvas,
        shape: &Lines,
        (columns, right): (&[f64], f64),
        blocks: &[Block],
        places: &[Place],
    ) {
        let theme = canvas.theme;
        let color =
            |branch: BranchId| if self.history.branches[branch].highlighted { &theme.accent } else { &theme.link };
        let joints = self.curves(shape, columns);
        let curves: Vec<(&Turn, Curve)> = self.turns.iter().zip(joints.iter().copied()).collect();
        // Two branches that leave the same commit start together: the highlighted one stays visible.
        let is_highlighted = |(turn, _): &&(&Turn, Curve)| self.history.branches[turn.owner()].highlighted;
        let (highlighted, others): (Vec<_>, Vec<_>) = curves.iter().partition(is_highlighted);
        for (turn, curve) in others.into_iter().chain(highlighted) {
            canvas.path(&curve.path(), "none", Some((color(turn.owner()), LINE_WIDTH)));
        }
        for (branch, name) in self.history.branches.iter().enumerate() {
            let lane = self.lanes[branch];
            let y = shape.heights[lane];
            let (start, end) = self.span(branch, &joints, columns, right);
            for (turn, curve) in &curves {
                let (top, bottom) = turn.lanes(&self.lanes);
                if top < lane && lane < bottom {
                    let x = curve.x_at(y);
                    if start < x && x < end {
                        canvas.gap(Point::new(x - 14.0, y), Point::new(x + 14.0, y), &theme.canvas, 16.0);
                    }
                }
            }
            for (from, to, is_quiet) in self.stretches(branch, columns, (start, end)) {
                let data = format!("M{} {}H{}", num(from), num(y), num(to));
                if is_quiet {
                    canvas.dashes(&data, color(branch), LINE_WIDTH, (6.0, 6.0));
                } else {
                    canvas.path(&data, "none", Some((color(branch), LINE_WIDTH)));
                }
            }
            if let Some((from, to)) = self.leader(branch, &joints, shape, columns) {
                canvas.dashes(&format!("M{} {}H{}", num(from), num(y), num(to)), &theme.outline, 1.5, (4.0, 5.0));
            }
            let ink = if name.highlighted { &theme.accent } else { &theme.ink };
            let (column, left) = self.name_place(branch, shape);
            let (top, bottom) = self.name_band(branch, shape);
            let middle = f64::midpoint(top, bottom);
            let at = Point::new(columns[column] + left, middle + 0.36 * self.texts.name.size);
            canvas.text(&name.title, at, self.texts.name, ink, Anchor::Start);
        }
        for (id, commit) in self.history.commits.iter().enumerate().filter(|(id, _)| !self.history.is_quiet(*id)) {
            let center = Point::new(columns[id], shape.heights[self.lane(id)]);
            let color = if self.history.branches[commit.branch].highlighted { &theme.accent } else { &theme.ink };
            let radius = if commit.tag.is_some() { VERSION_DOT } else { DOT };
            for (radius, fill) in [(radius + HALO, &theme.canvas), (radius, color)] {
                canvas.rect(Rect::centered(center, 2.0 * radius, 2.0 * radius), radius, fill, None);
            }
            let curve = self.leaving_width(id, places[id].is_above, shape);
            draw_block(canvas, &blocks[id], &self.texts, places[id], center, curve);
        }
    }

    /// The parts of the line of a branch, from left to right, and whether each one stands for commits without a text.
    fn stretches(&self, branch: BranchId, columns: &[f64], (start, end): (f64, f64)) -> Vec<(f64, f64, bool)> {
        let own = (0..columns.len()).filter(|&id| self.history.commits[id].branch == branch);
        let mut quiet: Vec<(f64, f64)> = Vec::new();
        let mut follows = false;
        for id in own {
            let is_quiet = self.history.is_dashed(id);
            let x = columns[id];
            match quiet.last_mut() {
                Some(run) if is_quiet && follows => run.1 = x + QUIET_REACH,
                _ if is_quiet => quiet.push((x - QUIET_REACH, x + QUIET_REACH)),
                _ => {}
            }
            follows = is_quiet;
        }
        let mut stretches = Vec::new();
        let mut from = start;
        for (left, right) in quiet {
            let (left, right) = (left.max(start), right.min(end));
            stretches.extend([(from, left, false), (left, right, true)]);
            from = right;
        }
        stretches.push((from, end, false));
        stretches.retain(|(from, to, _)| to > from);
        stretches
    }
}

/// Where the lines go, whatever the columns of the commits.
struct Lines {
    /// Vertical position of each lane.
    heights: Vec<f64>,
    bottom: f64,
    /// Width of the curve of each turn.
    widths: Vec<f64>,
}

impl Lines {
    fn moved_down(mut self, by: f64) -> Self {
        self.heights.iter_mut().for_each(|height| *height += by);
        self.bottom += by;
        self
    }
}

/// A Bézier curve that leaves a line and joins another one without an angle.
#[derive(Debug, Clone, Copy)]
struct Curve {
    from: Point,
    to: Point,
}

impl Curve {
    /// Length of its handles, as a part of its width: 0.5 is the softest curve, and 1 stands up straight.
    fn handle(&self) -> f64 {
        let (width, height) = (self.to.x - self.from.x, (self.to.y - self.from.y).abs());
        (CURVE_RADIUS * height / 1.5).sqrt().max(0.5 * width).min(0.75 * width) / width
    }

    fn path(&self) -> String {
        let handle = self.handle() * (self.to.x - self.from.x);
        let [x0, y0, x1, y1] = [self.from.x, self.from.y, self.to.x, self.to.y].map(num);
        let [a, b] = [self.from.x + handle, self.to.x - handle].map(num);
        format!("M{x0} {y0}C{a} {y0} {b} {y1} {x1} {y1}")
    }

    /// Where it crosses a height, or its closest end.
    fn x_at(&self, y: f64) -> f64 {
        const PRECISION: usize = 16;
        let climbed = ((y - self.from.y) / (self.to.y - self.from.y)).clamp(0.0, 1.0);
        let (mut low, mut high) = (0.0, 1.0);
        for _ in 0..PRECISION {
            let t = f64::midpoint(low, high);
            if t * t * (3.0 - 2.0 * t) < climbed { low = t } else { high = t }
        }
        let t = f64::midpoint(low, high);
        let (rest, handle) = (1.0 - t, self.handle());
        let across = 3.0 * rest * t * (rest * handle + t * (1.0 - handle)) + t * t * t;
        self.from.x + (self.to.x - self.from.x) * across
    }
}

fn draw_block(canvas: &mut Canvas, block: &Block, texts: &Texts, place: Place, center: Point, curve: f64) {
    let theme = canvas.theme;
    for (piece, (near, far)) in block.stack(place.is_above) {
        let left = center.x + place.reach(piece.width, curve).0;
        let top = if place.is_above { center.y - far } else { center.y + near };
        let (style, ink) = if piece.is_tag { (texts.tag(), &theme.ink) } else { (texts.message, &theme.secondary) };
        canvas.text(&piece.text, Point::new(left, top + style.size), style, ink, Anchor::Start);
    }
}
