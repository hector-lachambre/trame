//! Git graphs: one line per branch, time from left to right, in the order of the source.

use std::collections::BTreeSet;

use crate::diagnostic::{Diagnostic, Result, Span, closest};
use crate::geometry::{Point, Rect, Size};
use crate::model::{Count, Diagram};
use crate::parser::{Line, Token, set};
use crate::shapes::ceil8;
use crate::svg::{Anchor, Canvas, MARGIN, OUTLINE_WIDTH, num};
use crate::text::{Fonts, GROUP_TITLE, LABEL, Style};
use crate::theme::Theme;

/// What a git graph shares with the other kinds. The rest of its statements are read here.
pub const SHARED: [&str; 4] = ["subtitle", "theme", "highlight", "legend"];
pub const STATEMENTS: [&str; 3] = ["branch", "commit", "merge"];
const WORDS: [&str; 3] = ["from", "into", "tag"];

type BranchId = usize;
/// Also its position in time.
type CommitId = usize;

/// The branches in the order of their creation, and the commits in the order of time.
#[derive(Debug, Clone, Default)]
pub struct History {
    pub branches: Vec<Branch>,
    pub commits: Vec<Commit>,
}

#[derive(Debug, Clone)]
pub struct Branch {
    name: String,
    pub title: String,
    /// The commit it leaves, none for the first branch.
    origin: Option<CommitId>,
    pub highlighted: bool,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct Commit {
    branch: BranchId,
    parent: Option<CommitId>,
    /// The last commit of the other branch, for a merge.
    merged: Option<CommitId>,
    pub message: Option<String>,
    pub tag: Option<String>,
    pub span: Span,
}

impl History {
    /// Reads a statement opened by `word`. `check_name` holds the rule of the names of the language.
    pub fn read(
        &mut self,
        (word, span): (&str, Span),
        line: &mut Line,
        check_name: impl Fn(&str, Span) -> Result<()>,
    ) -> Result<()> {
        match word {
            "branch" => self.branch(line, check_name),
            "commit" => {
                let branch = self.known(line, "the branch of the commit", "commit main \"Fix the login\"")?;
                self.commit(branch, None, line, span)
            }
            "merge" => self.merge(line, span),
            "grid" => Err(Diagnostic::at(span, "a git graph has no grid")
                .help("time goes from left to right, and the compiler gives each branch its line")),
            "checkout" | "switch" => Err(Diagnostic::at(span, "a git graph has no current branch")
                .help("each statement names its branch: `commit main \"Fix the login\"`")),
            _ => {
                let error = Diagnostic::at(span, format!("`{word}` is not a statement of a git graph"));
                Err(match closest(word, STATEMENTS.into_iter().chain(SHARED)) {
                    Some(statement) => error.help(format!("did you mean `{statement}`?")),
                    None => error.help("a history is written with `branch`, `commit` and `merge`"),
                })
            }
        }
    }

    fn branch(&mut self, line: &mut Line, check_name: impl Fn(&str, Span) -> Result<()>) -> Result<()> {
        let (name, span) = branch_name(line, "the name of the branch", "branch develop from main")?;
        if STATEMENTS.contains(&name.as_str()) || WORDS.contains(&name.as_str()) {
            return Err(Diagnostic::at(span, format!("`{name}` is a word of the language, not a name"))
                .help(format!("give a more precise name, such as `main-{name}`")));
        }
        check_name(&name, span).map_err(|error| match simple_name(&name) {
            Some(simple) if simple != name => {
                error.help(format!("keep the real name as a title: `branch {simple} title \"{name}\"`"))
            }
            _ => error,
        })?;
        if self.branches.iter().any(|branch| branch.name == name) {
            return Err(Diagnostic::at(span, format!("the branch `{name}` is created twice"))
                .help("give each branch its own name, two of them can have the same title"));
        }
        let (mut title, mut origin) = (None, None);
        while let Some((word, at)) = line.word() {
            match word.as_str() {
                "title" => set(&mut title, filled_text(line, "the title")?, "title", at)?,
                "from" => {
                    let other = self.known(line, "the branch it leaves", "branch develop from main")?;
                    set(&mut origin, self.own_commit(other)?, "from", at)?;
                }
                _ => {
                    return Err(Diagnostic::at(at, format!("unknown field `{word}`"))
                        .help(format!("write `branch {name} from main title \"…\"`")));
                }
            }
        }
        if origin.is_none()
            && let Some(first) = self.branches.first()
        {
            return Err(Diagnostic::at(span, format!("nothing tells where `{name}` starts"))
                .help(format!("only the first branch starts from nothing: `branch {name} from {}`", first.name)));
        }
        let title = title.unwrap_or_else(|| name.clone());
        self.branches.push(Branch { name, title, origin, highlighted: false, span });
        Ok(())
    }

    fn merge(&mut self, line: &mut Line, span: Span) -> Result<()> {
        const EXAMPLE: &str = "merge develop into main";
        let from = self.known(line, "the branch to merge", EXAMPLE)?;
        let here = line.here();
        if line.word().is_none_or(|(word, _)| word != "into") {
            return Err(Diagnostic::at(here, "expected `into`").help(format!("for example `{EXAMPLE}`")));
        }
        let into = self.known(line, "the branch that receives the merge", EXAMPLE)?;
        let [(source, _), (target, at)] = [from, into];
        let names = [source, target].map(|branch| self.branches[branch].name.clone());
        if source == target {
            return Err(Diagnostic::at(at, format!("`{}` is merged into itself", names[0]))
                .help(format!("name another branch: `{EXAMPLE}`")));
        }
        let merged = self.own_commit(from)?;
        if self.head(target).is_some_and(|head| self.holds(head, merged)) {
            return Err(Diagnostic::at(from.1, format!("`{}` has nothing new for `{}`", names[0], names[1]))
                .help(format!("commit on `{}` before this merge, or remove it", names[0])));
        }
        self.commit(into, Some(merged), line, span)
    }

    /// Reads the message and the tag, then adds the commit.
    fn commit(
        &mut self,
        (branch, _): (BranchId, Span),
        merged: Option<CommitId>,
        line: &mut Line,
        span: Span,
    ) -> Result<()> {
        let message = line.text().filter(|message| !message.trim().is_empty());
        let here = line.here();
        let mut tag = None;
        if let Some((word, at)) = line.word() {
            if word != "tag" {
                return Err(Diagnostic::at(at, format!("unknown field `{word}`"))
                    .help("a commit has a message, then a tag: `\"Release\" tag \"1.1.0\"`"));
            }
            let name = filled_text(line, "the tag")?;
            if self.commits.iter().any(|commit| commit.tag.as_ref() == Some(&name)) {
                return Err(Diagnostic::at(here, format!("the tag `{name}` is given twice"))
                    .help("a tag names a single commit"));
            }
            tag = Some(name);
            if matches!(line.peek(), Some(Token::Text(_))) {
                return Err(Diagnostic::at(line.here(), "the message comes before the tag")
                    .help("for example `\"Release\" tag \"1.1.0\"`"));
            }
        }
        self.commits.push(Commit { branch, parent: self.head(branch), merged, message, tag, span });
        Ok(())
    }

    /// Reads the name of a branch that exists at this point of the history.
    fn known(&self, line: &mut Line, what: &str, example: &str) -> Result<(BranchId, Span)> {
        let (name, span) = branch_name(line, what, example)?;
        self.find(&name, span)
    }

    fn find(&self, name: &str, span: Span) -> Result<(BranchId, Span)> {
        if let Some(branch) = self.branches.iter().position(|branch| branch.name == name) {
            return Ok((branch, span));
        }
        let error = Diagnostic::at(span, format!("there is no branch `{name}` yet"));
        // `feature/search` is often written where the source calls it `feature-search`.
        let same = simple_name(name).filter(|simple| self.branches.iter().any(|branch| branch.name == *simple));
        let close = same.or_else(|| closest(name, self.branches.iter().map(|b| b.name.as_str())).map(str::to_owned));
        Err(match (close, self.branches.first()) {
            (Some(close), _) => error.help(format!("did you mean `{close}`?")),
            (None, Some(first)) => {
                let name = simple_name(name).unwrap_or_else(|| "develop".to_owned());
                error.help(format!("create it first: `branch {name} from {}`", first.name))
            }
            (None, None) => error.help("start with the main branch: `branch main`"),
        })
    }

    /// The last commit made on a branch. Without any, a line drawn from it would leave another branch.
    fn own_commit(&self, (branch, span): (BranchId, Span)) -> Result<CommitId> {
        self.commits.iter().rposition(|commit| commit.branch == branch).ok_or_else(|| {
            let Branch { name, origin, .. } = &self.branches[branch];
            let error = Diagnostic::at(span, format!("`{name}` has no commit of its own yet"));
            error.help(match origin {
                Some(origin) => {
                    let parent = &self.branches[self.commits[*origin].branch].name;
                    format!("add `commit {name}` above, or name `{parent}`, where it starts")
                }
                None => format!("add `commit {name}` above"),
            })
        })
    }

    /// The commit a branch points to: its last one, or the one it starts from.
    fn head(&self, branch: BranchId) -> Option<CommitId> {
        self.commits.iter().rposition(|commit| commit.branch == branch).or(self.branches[branch].origin)
    }

    /// Whether `target` is `commit` or one of its ancestors.
    fn holds(&self, commit: CommitId, target: CommitId) -> bool {
        let mut held = BTreeSet::from([commit]);
        for id in (target..=commit).rev() {
            if held.contains(&id) {
                held.extend([self.commits[id].parent, self.commits[id].merged].into_iter().flatten());
            }
        }
        held.contains(&target)
    }

    /// Checks what can only be known at the end of the source.
    pub fn close(&mut self, highlight: Option<(String, Span)>) -> Result<()> {
        if self.branches.is_empty() {
            return Err(Diagnostic::new("the history has no branch").help("start with `branch main`"));
        }
        for (id, branch) in self.branches.iter().enumerate() {
            if self.commits.iter().all(|commit| commit.branch != id) {
                return Err(Diagnostic::at(branch.span, format!("the branch `{}` has no commit", branch.name))
                    .help(format!("add `commit {}`, or remove the branch", branch.name)));
            }
        }
        if let Some((name, span)) = highlight {
            let (branch, _) = self.find(&name, span)?;
            self.branches[branch].highlighted = true;
        }
        Ok(())
    }

    pub fn has_highlight(&self) -> bool {
        self.branches.iter().any(|branch| branch.highlighted)
    }

    /// Every text of the drawing, with the statement it comes from.
    pub fn texts(&self) -> impl Iterator<Item = (&str, Span)> {
        let names = self.branches.iter().map(|branch| (branch.title.as_str(), branch.span));
        let commits = self.commits.iter().flat_map(|commit| {
            [&commit.message, &commit.tag].into_iter().flatten().map(|text| (text.as_str(), commit.span))
        });
        names.chain(commits)
    }

    /// The curves between two branches.
    fn turns(&self) -> Vec<Turn> {
        let leaving = self.branches.iter().enumerate().filter_map(|(branch, Branch { origin, .. })| {
            let column = (*origin)?;
            Some(Turn { column, from: self.commits[column].branch, to: branch, is_merge: false })
        });
        let merges = self.commits.iter().enumerate().filter_map(|(column, commit)| {
            let from = self.commits[commit.merged?].branch;
            Some(Turn { column, from, to: commit.branch, is_merge: true })
        });
        leaving.chain(merges).collect()
    }
}

/// Reads a name with everything that touches it: `release/1.2` is a single mistake, not three.
fn branch_name(line: &mut Line, what: &str, example: &str) -> Result<(String, Span)> {
    let (mut name, mut span) =
        line.expect_word(what).map_err(|error| error.help(format!("for example `{example}`")))?;
    while line.here().column == span.column + span.length {
        let length = line.here().length;
        if let Some((word, _)) = line.word() {
            name.push_str(&word);
        } else if let Some(count) = line.count() {
            name.push_str(Count::ALL.iter().find(|(_, known)| *known == count).map_or("", |(symbol, _)| symbol));
        } else {
            break;
        }
        span.length += length;
    }
    Ok((name, span))
}

/// The name of the language closest to the real name of a branch: `feature-search` for `feature/search`.
fn simple_name(name: &str) -> Option<String> {
    let words = name.split(|c: char| !c.is_ascii_alphanumeric()).filter(|word| !word.is_empty());
    let simple = words.collect::<Vec<_>>().join("-").to_ascii_lowercase();
    simple.starts_with(|c: char| c.is_ascii_lowercase()).then_some(simple)
}

fn filled_text(line: &mut Line, what: &str) -> Result<String> {
    let here = line.here();
    let text = line.expect_text(what)?;
    if text.trim().is_empty() {
        return Err(Diagnostic::at(here, format!("{what} is empty")).help("write it, or remove the field"));
    }
    Ok(text)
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
                Some((lane_cost(&lanes, &lives, turns)?, lanes))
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
    (moments().min().unwrap_or(0), moments().max().unwrap_or(0))
}

/// How hard the lines are to follow, or none when two branches would share a lane at the same time.
fn lane_cost(lanes: &[Option<usize>], lives: &[(usize, usize)], turns: &[Turn]) -> Option<usize> {
    const CROSSING: usize = 100;
    /// A curve passes where the name of a branch should be.
    const HIDDEN_NAME: usize = 40;
    const LANE: usize = 15;
    const DISTANCE: usize = 10;
    let placed = || lanes.iter().enumerate().filter_map(|(branch, lane)| Some((branch, (*lane)?)));
    for (a, lane) in placed() {
        for (b, _) in placed().filter(|&(b, other)| b > a && other == lane) {
            if lives[a].0 <= lives[b].1 && lives[b].0 <= lives[a].1 {
                return None;
            }
        }
    }
    let mut cost = LANE * placed().map(|(_, lane)| lane).max().unwrap_or(0);
    for turn in turns {
        let (Some(from), Some(to)) = (lanes[turn.from], lanes[turn.to]) else { continue };
        let (top, bottom) = (from.min(to), from.max(to));
        cost += DISTANCE * (bottom - top);
        for (branch, lane) in placed().filter(|(_, lane)| (top..=bottom).contains(lane)) {
            let (start, end) = lives[branch];
            if lane != from && lane != to && start < turn.moment() && turn.moment() < end {
                cost += CROSSING;
            }
            if turn.is_merge && turn.moment() + 2 == start && lane != to {
                cost += HIDDEN_NAME;
            }
        }
    }
    Some(cost)
}

const LINE_WIDTH: f64 = 3.0;
const DOT: f64 = 8.0;
/// Between two commits, at least and at most.
const STEPS: (f64, f64) = (48.0, 144.0);
/// Width of the commits and of their texts on a canvas of 1200.
const COMFORTABLE: f64 = 1200.0 - 2.0 * MARGIN;
/// From this width on, the messages also change sides.
const CROWDED: f64 = 1440.0 - 2.0 * MARGIN;
/// Beyond this width, the texts get small on a page of 1200 pixels: curves do not widen the drawing any more.
const READABLE: f64 = 2200.0 - 2.0 * MARGIN;
/// How much wider a long history may get for wide curves, then for even steps.
const SOFTNESS: f64 = 1.1;
const EVENNESS: f64 = 1.02;
/// Widest line of a message, for its smallest size. A long history takes the next one before it gets wider.
const MESSAGE_WIDTHS: [f64; 3] = [184.0, 152.0, 128.0];
const MOST_LINES: usize = 3;
/// Width of the curves: this much, plus a part of the height they climb. A long history has narrower ones.
const CURVE_WIDTH: f64 = 48.0;
const CURVE_SLOPE: f64 = 0.4;
const WIDEST_CURVE: f64 = 176.0;
/// Among the branches that leave a commit on the same side, each one is this much wider than the next higher one, so that
/// their curves part at once and never cross.
const FORK: f64 = 28.0;
/// Radius of a curve where it leaves a line, as long as it does not have to stand up straight for it.
const CURVE_RADIUS: f64 = 26.0;
/// Half the height of the name of a branch.
const NAME_REACH: f64 = 12.0;
/// Between two things at the same height, and between two texts.
const CLEARANCE: f64 = 12.0;
const TEXT_CLEARANCE: f64 = 20.0;
const CURVE_CLEARANCE: f64 = 18.0;
/// From a line to the texts above and below it.
const TEXT_OFFSET: f64 = 18.0;
const TAG_PADDING: f64 = 12.0;
const TAG_GAP: f64 = 8.0;
/// Around a tag, above and below the letters of its size.
const TAG_MARGIN: f64 = 12.0;
const NARROWEST_LANE: f64 = 88.0;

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

/// A line of a message, or a tag with its frame.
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
            *next += piece.height + if piece.is_tag { TAG_GAP } else { 0.0 };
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
    /// Width of the name of each branch.
    names: Vec<f64>,
}

pub fn render(diagram: &Diagram, theme: &Theme, fonts: &Fonts) -> String {
    let history = &diagram.history;
    let turns = history.turns();
    let lanes = assign_lanes(history, &turns);
    let texts = Texts::new(history);
    let names = history.branches.iter().map(|branch| fonts.width(&branch.title, texts.name)).collect();
    let plan = Plan { history, turns, lanes, texts, names };

    let (blocks, places) = plan.arrange(fonts);
    // The widest curves that fit, then the largest step, then the commits even out what the texts keep apart.
    let mut shape = plan.shape(&blocks, &places);
    plan.widen(&mut shape, &blocks, &places);
    let widest = (EVENNESS * plan.width(&shape, &blocks, &places, STEPS.0)).max(COMFORTABLE);
    let step = descending(STEPS, 2.0).find(|&step| plan.width(&shape, &blocks, &places, step) <= widest);
    let (columns, content) = plan.spacing(&shape, &blocks, &places, step.unwrap_or(STEPS.0)).spread();

    let mut canvas = Canvas::new(theme, fonts);
    let (width, top) = canvas.header(diagram, content);
    let left = ((width - content) / 2.0).round();
    let columns: Vec<f64> = columns.into_iter().map(|x| left + x).collect();
    let shape = shape.moved_down(top);
    plan.draw(&mut canvas, &shape, &columns, &blocks, &places);
    canvas.finish(diagram, Size { width, height: ceil8(shape.bottom + MARGIN) })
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
        Self {
            message: Style { size, line_height: size + 6.0, ..LABEL },
            name: Style { size: size.min(20.0) + 3.0, ..GROUP_TITLE },
        }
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
        let width = (fonts.width(text, style) + 2.0 * TAG_PADDING).ceil();
        Piece { text: text.clone(), is_tag: true, width, height: style.size + TAG_MARGIN }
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
            let side = if is_above == prefers_above { 0.0 } else { 30.0 };
            let (before, after) = self.curves_at(commit, is_above);
            let aligned = [
                (!before && !after, 0.0, Align::Center),
                (before && !after, 16.0, Align::Start),
                (after && !before, 18.0, Align::End),
                (true, 60.0, Align::Beyond),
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
            texts.map(|(_, (block, _))| block.height()).fold(DOT, f64::max)
        };
        let mut heights = vec![room(0, true)];
        for lane in 1..self.lane_count() {
            let texts = room(lane - 1, false) + room(lane, true) + TEXT_CLEARANCE;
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
    /// and those of a branch stop when one of them has no more room: its entry and its exit look alike.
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
                let fits = self.width(shape, blocks, places, STEPS.0) <= widest;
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
                let distance = &mut spacing.between[after][before];
                *distance = distance.max(width);
            }
        }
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
            let (column, left) = self.name_start(branch, shape);
            // On the line, a piece of it stays visible before the first commit.
            let right = left + width + if left > 0.0 { CURVE_CLEARANCE + 6.0 } else { 0.0 };
            let y = shape.heights[self.lanes[branch]];
            slots.push((column, text(left, right, (y - NAME_REACH, y + NAME_REACH))));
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

    /// The name of a branch sits on its lane, just before its line. When another curve comes in between, it goes on the
    /// line itself, which then starts after it. Returns the commit it is placed from, and its left edge.
    fn name_start(&self, branch: BranchId, shape: &Lines) -> (CommitId, f64) {
        let width = self.names[branch];
        let Some(origin) = self.history.branches[branch].origin else { return (0, -DOT - CLEARANCE - width) };
        let lane = self.lanes[branch];
        let y = shape.heights[lane];
        let around = || {
            (0..self.turns.len()).filter(|&id| {
                let (top, bottom) = self.turns[id].lanes(&self.lanes);
                self.turns[id].column == origin && (top..=bottom).contains(&lane)
            })
        };
        if around().any(|id| self.turns[id].is_merge) {
            return (origin, self.leaving_width(origin, lane < self.lane(origin), shape) + CURVE_CLEARANCE);
        }
        let nearest = around().map(|id| {
            let curve = self.curve(id, shape, 0.0);
            curve.x_at(y - NAME_REACH).min(curve.x_at(y + NAME_REACH))
        });
        (origin, nearest.fold(f64::INFINITY, f64::min) - CURVE_CLEARANCE - width)
    }

    fn draw(&self, canvas: &mut Canvas, shape: &Lines, columns: &[f64], blocks: &[Block], places: &[Place]) {
        let theme = canvas.theme;
        let color =
            |branch: BranchId| if self.history.branches[branch].highlighted { &theme.accent } else { &theme.link };
        let curves: Vec<(&Turn, Curve)> = self
            .turns
            .iter()
            .enumerate()
            .map(|(id, turn)| (turn, self.curve(id, shape, columns[turn.column])))
            .collect();
        // Two branches that leave the same commit start together: the highlighted one stays visible.
        let is_highlighted = |(turn, _): &&(&Turn, Curve)| self.history.branches[turn.owner()].highlighted;
        let (highlighted, others): (Vec<_>, Vec<_>) = curves.iter().partition(is_highlighted);
        for (turn, curve) in others.into_iter().chain(highlighted) {
            canvas.path(&curve.path(), "none", Some((color(turn.owner()), LINE_WIDTH)));
        }
        for (branch, name) in self.history.branches.iter().enumerate() {
            let lane = self.lanes[branch];
            let y = shape.heights[lane];
            let (column, left) = self.name_start(branch, shape);
            let (left, right) = (columns[column] + left, columns[column] + left + self.names[branch]);
            // Its line goes from the end of the curve it comes from to the start of the last one that leaves it for good.
            let commits = (0..columns.len()).filter(|&id| self.history.commits[id].branch == branch);
            let merges = curves.iter().filter(|(turn, _)| turn.is_merge && turn.from == branch);
            let ends = commits.map(|id| columns[id]).chain(merges.map(|(_, curve)| curve.from.x));
            let (first, end) = ends.fold((f64::INFINITY, 0.0), |(a, b): (f64, f64), x| (a.min(x), b.max(x)));
            let origin = curves.iter().find(|(turn, _)| !turn.is_merge && turn.to == branch);
            let start = origin.map_or(first, |(_, curve)| curve.to.x);
            for (turn, curve) in &curves {
                let (top, bottom) = turn.lanes(&self.lanes);
                if top < lane && lane < bottom {
                    let x = curve.x_at(y);
                    if start < x && x < end {
                        canvas.gap(Point::new(x - 14.0, y), Point::new(x + 14.0, y), &theme.canvas, 16.0);
                    }
                }
            }
            let start = if right > start { right + CURVE_CLEARANCE } else { start };
            canvas.path(&format!("M{} {}H{}", num(start), num(y), num(end)), "none", Some((color(branch), LINE_WIDTH)));
            let ink = if name.highlighted { &theme.accent } else { &theme.ink };
            canvas.text(
                &name.title,
                Point::new(left, y + self.texts.name.size / 3.0),
                self.texts.name,
                ink,
                Anchor::Start,
            );
        }
        for (id, commit) in self.history.commits.iter().enumerate() {
            let center = Point::new(columns[id], shape.heights[self.lane(id)]);
            let color = color(commit.branch);
            let dot = Rect::centered(center, 2.0 * DOT, 2.0 * DOT);
            let fill = if commit.merged.is_some() { &theme.canvas } else { color };
            canvas.rect(dot, DOT, fill, Some((color, LINE_WIDTH)));
            let curve = self.leaving_width(id, places[id].is_above, shape);
            draw_block(canvas, &blocks[id], self.texts.message, places[id], center, curve);
        }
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

fn draw_block(canvas: &mut Canvas, block: &Block, style: Style, place: Place, center: Point, curve: f64) {
    let theme = canvas.theme;
    for (piece, (near, far)) in block.stack(place.is_above) {
        let left = center.x + place.reach(piece.width, curve).0;
        let top = if place.is_above { center.y - far } else { center.y + near };
        if piece.is_tag {
            let frame = Rect::new(left, top, piece.width, piece.height);
            canvas.rect(frame, 8.0, &theme.shape, Some((&theme.outline, OUTLINE_WIDTH)));
            let middle = frame.center();
            let baseline = Point::new(middle.x, middle.y + 0.36 * style.size);
            canvas.text(&piece.text, baseline, style, &theme.ink, Anchor::Middle);
        } else {
            canvas.text(&piece.text, Point::new(left, top + style.size), style, &theme.secondary, Anchor::Start);
        }
    }
}
