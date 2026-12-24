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

    /// What it covers around its commit.
    fn reach(self, width: f64) -> (f64, f64) {
        if self.is_merge { (-width, 0.0) } else { (0.0, width) }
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
/// How much wider a long history may get for even steps.
const EVENNESS: f64 = 1.02;
/// Widest line of a message, for its smallest size. A long history takes the next one before it gets wider.
const MESSAGE_WIDTHS: [f64; 3] = [184.0, 152.0, 128.0];
const MOST_LINES: usize = 3;
/// Between two things on the same row, and between two texts.
const CLEARANCE: f64 = 12.0;
const TEXT_CLEARANCE: f64 = 20.0;
/// From a line to the texts above and below it.
const TEXT_OFFSET: f64 = 18.0;
const TAG_PADDING: f64 = 12.0;
const TAG_GAP: f64 = 8.0;
/// Around a tag, above and below the letters of its size.
const TAG_MARGIN: f64 = 12.0;
const NARROWEST_LANE: f64 = 88.0;

/// Where two things can collide: on the line of a lane, above it or below it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Row {
    Line(usize),
    Above(usize),
    Below(usize),
}

impl Row {
    fn index(self) -> usize {
        match self {
            Row::Line(lane) => 3 * lane,
            Row::Above(lane) => 3 * lane + 1,
            Row::Below(lane) => 3 * lane + 2,
        }
    }
}

/// Something with a width, placed from the position of a commit.
struct Slot {
    row: Row,
    left: f64,
    right: f64,
    /// Closest and farthest points from the line of the lane.
    span: (f64, f64),
    /// Curves and dots follow the commits. Only the texts need room of their own.
    is_text: bool,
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
    fn row(self, lane: usize) -> Row {
        if self.is_above { Row::Above(lane) } else { Row::Below(lane) }
    }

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
    // The largest step that fits, then the commits even out what the texts keep apart.
    let (smallest, largest) = STEPS;
    let widest = (EVENNESS * plan.width(&blocks, &places, smallest)).max(COMFORTABLE);
    let mut steps = (0..).map(|i| largest - 2.0 * f64::from(i)).take_while(|step| *step > smallest);
    let step = steps.find(|&step| plan.width(&blocks, &places, step) <= widest).unwrap_or(smallest);
    let (columns, content) = plan.spacing(&blocks, &places, step).spread();

    let mut canvas = Canvas::new(theme, fonts);
    let (width, top) = canvas.header(diagram, content);
    let left = ((width - content) / 2.0).round();
    let columns: Vec<f64> = columns.into_iter().map(|x| left + x).collect();
    let (heights, bottom) = plan.heights(&blocks, &places, top);
    plan.draw(&mut canvas, &Positions { columns, heights, curve: curve_width(step) }, &blocks, &places);
    canvas.finish(diagram, Size { width, height: ceil8(bottom + MARGIN) })
}

/// Curves get softer when the commits have room.
fn curve_width(step: f64) -> f64 {
    (0.75 * step).clamp(44.0, 80.0)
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
        let narrowest = self.width(&measured(last), &best, STEPS.0).max(COMFORTABLE);
        let fits = |limit: &f64| self.width(&measured(*limit), &best, STEPS.0) <= narrowest;
        let blocks = measured(MESSAGE_WIDTHS.into_iter().find(fits).unwrap_or(last));
        if self.width(&blocks, &best, STEPS.0) <= CROWDED {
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
            let excess = (self.width(blocks, places, STEPS.0) - CROWDED).max(0.0);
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

    fn width(&self, blocks: &[Block], places: &[Place], step: f64) -> f64 {
        let spacing = self.spacing(blocks, places, step);
        spacing.width(&spacing.pack())
    }

    /// The room that the step, the curves and the texts ask for.
    fn spacing(&self, blocks: &[Block], places: &[Place], step: f64) -> Spacing {
        let curve = curve_width(step);
        let count = blocks.len();
        let mut spacing =
            Spacing { left: vec![0.0; count], right: vec![0.0; count], between: vec![vec![0.0; count]; count] };
        for column in 1..count {
            spacing.between[column][column - 1] = self.step_before(column, step, curve);
        }
        let mut rows: Vec<Vec<(CommitId, Slot)>> = (0..3 * self.lane_count()).map(|_| Vec::new()).collect();
        for (column, slot) in self.slots(blocks, places, curve) {
            spacing.left[column] = spacing.left[column].max(-slot.left);
            spacing.right[column] = spacing.right[column].max(slot.right);
            rows[slot.row.index()].push((column, slot));
        }
        for row in &rows {
            for (column, slot) in row {
                for (before, other) in row.iter().filter(|(before, _)| before < column) {
                    let clearance = match (slot.is_text, other.is_text) {
                        (true, true) => TEXT_CLEARANCE,
                        (false, false) => continue,
                        _ => CLEARANCE,
                    };
                    if slot.span.0 >= other.span.1 || other.span.0 >= slot.span.1 {
                        continue;
                    }
                    let distance = &mut spacing.between[*column][*before];
                    *distance = distance.max(other.right + clearance - slot.left);
                }
            }
        }
        spacing
    }

    /// Two curves that share a lane between the same commits come one after the other, they never cross.
    fn step_before(&self, column: CommitId, step: f64, curve: f64) -> f64 {
        let at = |column: CommitId, is_merge: bool| {
            self.turns.iter().filter(move |turn| turn.column == column && turn.is_merge == is_merge)
        };
        let meets = |a: &Turn, b: &Turn| {
            let (a, b) = (a.lanes(&self.lanes), b.lanes(&self.lanes));
            a.0 <= b.1 && b.0 <= a.1
        };
        let is_shared = at(column - 1, false).any(|leaving| at(column, true).any(|merge| meets(leaving, merge)));
        if is_shared { step.max(1.5 * curve + CLEARANCE) } else { step }
    }

    /// What sits around each commit.
    fn slots(&self, blocks: &[Block], places: &[Place], curve: f64) -> Vec<(CommitId, Slot)> {
        const WHOLE: (f64, f64) = (0.0, f64::INFINITY);
        let mut slots = Vec::new();
        for turn in &self.turns {
            let (top, bottom) = turn.lanes(&self.lanes);
            let (left, right) = turn.reach(curve);
            let rows = (top..=bottom).map(Row::Line);
            let rows = rows.chain((top..bottom).map(Row::Below)).chain((top + 1..=bottom).map(Row::Above));
            slots.extend(rows.map(|row| (turn.column, Slot { row, left, right, span: WHOLE, is_text: false })));
        }
        for (column, (block, place)) in blocks.iter().zip(places).enumerate() {
            let lane = self.lane(column);
            slots.push((column, Slot { row: Row::Line(lane), left: -DOT, right: DOT, span: WHOLE, is_text: false }));
            for (piece, span) in block.stack(place.is_above) {
                let (left, right) = place.reach(piece.width, curve);
                slots.push((column, Slot { row: place.row(lane), left, right, span, is_text: true }));
            }
        }
        for (branch, &width) in self.names.iter().enumerate() {
            let (column, left) = self.name_start(branch, curve);
            // On the line, a piece of it stays visible before the first commit.
            let right = left + width + if left > 0.0 { 1.5 * CLEARANCE } else { 0.0 };
            slots.push((column, Slot { row: Row::Line(self.lanes[branch]), left, right, span: WHOLE, is_text: true }));
        }
        slots
    }

    /// The name of a branch sits on its lane, just before its line. When another curve comes in between, it goes on the
    /// line itself, which then starts after it. Returns the commit it is placed from, and its left edge.
    fn name_start(&self, branch: BranchId, curve: f64) -> (CommitId, f64) {
        let width = self.names[branch];
        let Some(origin) = self.history.branches[branch].origin else { return (0, -DOT - CLEARANCE - width) };
        let lane = self.lanes[branch];
        let is_hidden = self.turns.iter().any(|turn| {
            let (top, bottom) = turn.lanes(&self.lanes);
            turn.column == origin && turn.is_merge && (top..=bottom).contains(&lane)
        });
        let left = if is_hidden { curve + CLEARANCE } else { curve / 2.0 - CLEARANCE - width };
        (origin, left)
    }

    /// Vertical position of each lane, and the bottom of the drawing. The texts of two lanes never share a row.
    fn heights(&self, blocks: &[Block], places: &[Place], top: f64) -> (Vec<f64>, f64) {
        let room = |row: Row| {
            let on_row = blocks.iter().zip(places).enumerate();
            let on_row = on_row.filter(|(id, (_, place))| place.row(self.lane(*id)) == row);
            on_row.map(|(_, (block, _))| block.height()).fold(DOT, f64::max)
        };
        let mut heights = vec![top + room(Row::Above(0))];
        for lane in 1..self.lane_count() {
            let texts = room(Row::Below(lane - 1)) + room(Row::Above(lane)) + TEXT_CLEARANCE;
            heights.push(heights[lane - 1] + ceil8(texts.max(NARROWEST_LANE)));
        }
        let last = heights.len() - 1;
        let bottom = heights[last] + room(Row::Below(last));
        (heights, bottom)
    }

    fn draw(&self, canvas: &mut Canvas, at: &Positions, blocks: &[Block], places: &[Place]) {
        let theme = canvas.theme;
        let color =
            |branch: BranchId| if self.history.branches[branch].highlighted { &theme.accent } else { &theme.link };
        // Two branches that leave the same commit share a vertical: the highlighted one stays visible.
        let is_highlighted = |turn: &&Turn| self.history.branches[turn.owner()].highlighted;
        let (highlighted, others): (Vec<&Turn>, Vec<&Turn>) = self.turns.iter().partition(is_highlighted);
        for turn in others.into_iter().chain(highlighted) {
            let data = at.curve(turn, &self.lanes).path();
            canvas.path(&data, "none", Some((color(turn.owner()), LINE_WIDTH)));
        }
        for (branch, name) in self.history.branches.iter().enumerate() {
            let y = at.heights[self.lanes[branch]];
            let (column, left) = self.name_start(branch, at.curve);
            let (left, right) = (at.columns[column] + left, at.columns[column] + left + self.names[branch]);
            let (start, end) = self.line(branch, at);
            for turn in &self.turns {
                let (top, bottom) = turn.lanes(&self.lanes);
                let x = at.curve(turn, &self.lanes).vertical();
                if top < self.lanes[branch] && self.lanes[branch] < bottom && start < x && x < end {
                    canvas.gap(Point::new(x - 14.0, y), Point::new(x + 14.0, y), &theme.canvas, 16.0);
                }
            }
            let start = if right > start { right + CLEARANCE } else { start };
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
            let center = Point::new(at.columns[id], at.heights[self.lane(id)]);
            let color = color(commit.branch);
            let dot = Rect::centered(center, 2.0 * DOT, 2.0 * DOT);
            let fill = if commit.merged.is_some() { &theme.canvas } else { color };
            canvas.rect(dot, DOT, fill, Some((color, LINE_WIDTH)));
            draw_block(canvas, &blocks[id], self.texts.message, places[id], center, at.curve);
        }
    }

    /// Start and end of the straight line of a branch.
    fn line(&self, branch: BranchId, at: &Positions) -> (f64, f64) {
        let commits = || (0..at.columns.len()).filter(|&id| self.history.commits[id].branch == branch);
        let merges = self.turns.iter().filter(|turn| turn.is_merge && turn.from == branch);
        let last = commits().map(|id| at.columns[id]).fold(0.0, f64::max);
        let end = merges.map(|turn| at.columns[turn.column] - at.curve).fold(last, f64::max);
        let start = match self.history.branches[branch].origin {
            Some(origin) => at.columns[origin] + at.curve,
            None => commits().next().map_or(0.0, |id| at.columns[id]),
        };
        (start, end)
    }
}

struct Positions {
    columns: Vec<f64>,
    heights: Vec<f64>,
    /// Width of the curves.
    curve: f64,
}

impl Positions {
    fn curve(&self, turn: &Turn, lanes: &[usize]) -> Curve {
        let (left, right) = turn.reach(self.curve);
        let x = self.columns[turn.column];
        Curve {
            from: Point::new(x + left, self.heights[lanes[turn.from]]),
            to: Point::new(x + right, self.heights[lanes[turn.to]]),
        }
    }
}

/// Two quarter circles joined by a vertical line. All the curves of a drawing have the same radius, and the branches
/// that leave the same commit share their vertical.
struct Curve {
    from: Point,
    to: Point,
}

impl Curve {
    fn path(&self) -> String {
        let radius = (self.to.x - self.from.x) / 2.0;
        let down = if self.to.y > self.from.y { 1.0 } else { -1.0 };
        let (sweep, back) = if down > 0.0 { (1, 0) } else { (0, 1) };
        let [x0, y0, x1, y1] = [self.from.x, self.from.y, self.to.x, self.to.y].map(num);
        let [r, x, top, bottom] =
            [radius, self.vertical(), self.from.y + down * radius, self.to.y - down * radius].map(num);
        format!("M{x0} {y0}A{r} {r} 0 0 {sweep} {x} {top}V{bottom}A{r} {r} 0 0 {back} {x1} {y1}")
    }

    fn vertical(&self) -> f64 {
        f64::midpoint(self.from.x, self.to.x)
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
