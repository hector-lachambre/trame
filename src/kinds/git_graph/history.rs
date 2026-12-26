//! The history of a git graph: how its branches and its commits are read, and what git would refuse in them.

use std::collections::BTreeSet;

use crate::diagnostic::{Diagnostic, Result, Span, closest};
use crate::grammar::*;
use crate::parser::Builder;
use crate::source::{Choice, Statement, Word, Words};

const FROM: Choice = Choice::name("from", "main", "The branch it leaves, at its last commit");
const TAG: Choice = Choice::text("tag", "The tag of the commit, such as the version of a release");

pub const GRAMMAR: Grammar = Grammar {
    aliases: &["git", "branches"],
    options: &[SUBTITLE, LANGUAGE, THEME, LEGEND_HIGHLIGHT],
    keywords: &[&[
        own(
            "branch",
            "branch develop [from: main]",
            "A branch, that starts at the last commit of the one it comes from",
            &[HIGHLIGHT, FROM],
            branch,
        ),
        about(
            "commit",
            "commit main \"Message\" [tag: \"v1.0.0\"]",
            "A commit on a branch. The message is optional",
            &[TAG],
            commit,
        ),
    ]],
    link: Some((merge, &[TAG])),
    hints: &[
        ("merge", "a merge is a link between two branches: `develop -> main`"),
        ("checkout", "there is no current branch, each statement names its own: `commit main \"Fix the login\"`"),
        ("switch", "there is no current branch, each statement names its own: `commit main \"Fix the login\"`"),
        ("grid", "a git graph has none: time goes from left to right, and the compiler gives each branch its line"),
    ],
    finish,
    ..Grammar::GRAPH
};

pub type BranchId = usize;
/// Also its position in time.
pub type CommitId = usize;

/// The branches in the order of their creation, and the commits in the order of time.
#[derive(Debug, Clone, Default)]
pub struct History {
    pub branches: Vec<Branch>,
    pub commits: Vec<Commit>,
}

#[derive(Debug, Clone)]
pub struct Branch {
    pub name: String,
    pub title: String,
    /// The commit it leaves, none for the first branch.
    pub origin: Option<CommitId>,
    pub highlighted: bool,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct Commit {
    pub branch: BranchId,
    pub parent: Option<CommitId>,
    /// The last commit of the other branch, for a merge.
    pub merged: Option<CommitId>,
    pub message: Option<String>,
    pub tag: Option<String>,
}

impl History {
    /// Reads the name of a branch that exists at this point of the history.
    fn known(&self, words: &mut Words, what: &str, example: &str) -> Result<(BranchId, Span)> {
        let (name, span) = branch_name(words, what, example)?;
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
                error.help(format!("create it first: `branch {name} [from: {}]`", first.name))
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
}

fn branch_name(words: &mut Words, what: &str, example: &str) -> Result<Word> {
    let here = words.here();
    let expected = || Diagnostic::at(here, format!("expected {what}")).help(format!("for example `{example}`"));
    words.whole_word().ok_or_else(expected)
}

/// The name of the language closest to the real name of a branch: `feature-search` for `feature/search`.
fn simple_name(name: &str) -> Option<String> {
    let words = name.split(|c: char| !c.is_ascii_alphanumeric()).filter(|word| !word.is_empty());
    let simple = words.collect::<Vec<_>>().join("-").to_ascii_lowercase();
    simple.starts_with(|c: char| c.is_ascii_lowercase()).then_some(simple)
}

fn branch(builder: &mut Builder, mut statement: Statement) -> Result<()> {
    let (name, span) = branch_name(&mut statement.words, "the name of the branch", "branch develop [from: main]")?;
    builder.check_name(&name, span).map_err(|error| match simple_name(&name) {
        Some(simple) if simple != name => {
            error.help(format!("keep the real name as a text: `branch {simple} \"{name}\"`"))
        }
        _ => error,
    })?;
    let history = &builder.diagram.history;
    if history.branches.iter().any(|branch| branch.name == name) {
        return Err(Diagnostic::at(span, format!("the branch `{name}` is created twice"))
            .help("give each branch its own name, two of them can have the same text"));
    }
    let title = filled("the name of the branch", statement.text.take())?.unwrap_or_else(|| name.clone());
    statement.end()?;
    let origin = match (statement.options.value(FROM.name), history.branches.first()) {
        (Some((from, at)), _) => Some(history.own_commit(history.find(&from, at)?)?),
        (None, None) => None,
        (None, Some(first)) => {
            return Err(Diagnostic::at(span, format!("nothing tells where `{name}` starts"))
                .help(format!("only the first branch starts from nothing: `branch {name} [from: {}]`", first.name)));
        }
    };
    let highlighted = builder.highlight(&statement.options)?;
    builder.diagram.history.branches.push(Branch { name, title, origin, highlighted, span });
    Ok(())
}

fn commit(builder: &mut Builder, mut statement: Statement) -> Result<()> {
    const EXAMPLE: &str = "commit main \"Fix the login\"";
    let history = &builder.diagram.history;
    let (branch, _) = history.known(&mut statement.words, "the branch of the commit", EXAMPLE)?;
    add_commit(builder, branch, None, statement)
}

/// `develop -> main "Release" [tag: "1.1.0"]`.
fn merge(builder: &mut Builder, mut statement: Statement) -> Result<()> {
    const EXAMPLE: &str = "develop -> main";
    let history = &builder.diagram.history;
    let from = history.known(&mut statement.words, "the branch to merge", EXAMPLE)?;
    let here = statement.words.here();
    if statement.words.arrow() != Some((false, false)) {
        return Err(Diagnostic::at(here, "a merge is written `->`").help(format!("for example `{EXAMPLE}`")));
    }
    let into = history.known(&mut statement.words, "the branch that receives the merge", EXAMPLE)?;
    let [(source, _), (target, at)] = [from, into];
    let [name, other] = [source, target].map(|branch| &history.branches[branch].name);
    if source == target {
        return Err(Diagnostic::at(at, format!("`{name}` is merged into itself"))
            .help(format!("name another branch: `{EXAMPLE}`")));
    }
    let merged = history.own_commit(from)?;
    if history.head(target).is_some_and(|head| history.holds(head, merged)) {
        return Err(Diagnostic::at(from.1, format!("`{name}` has nothing new for `{other}`"))
            .help(format!("commit on `{name}` before this merge, or remove it")));
    }
    add_commit(builder, target, Some(merged), statement)
}

/// Reads the message and the tag, then adds the commit.
fn add_commit(
    builder: &mut Builder,
    branch: BranchId,
    merged: Option<CommitId>,
    mut statement: Statement,
) -> Result<()> {
    let message = statement.text().filter(|message| !message.trim().is_empty());
    statement.end()?;
    let history = &mut builder.diagram.history;
    let tag = filled("the tag", statement.options.value(TAG.name))?;
    if tag.is_some() && history.commits.iter().any(|commit| commit.tag == tag) {
        let span = statement.options.span(TAG.name).unwrap_or(statement.span);
        let tag = tag.unwrap_or_default();
        return Err(Diagnostic::at(span, format!("the tag `{tag}` is given twice")).help("a tag names a single commit"));
    }
    history.commits.push(Commit { branch, parent: history.head(branch), merged, message, tag });
    Ok(())
}

fn filled(what: &str, text: Option<Word>) -> Result<Option<String>> {
    match text {
        Some((text, span)) if text.trim().is_empty() => {
            Err(Diagnostic::at(span, format!("{what} is empty")).help("write it, or remove it"))
        }
        text => Ok(text.map(|(text, _)| text)),
    }
}

fn finish(builder: &mut Builder) -> Result<()> {
    let History { branches, commits } = &builder.diagram.history;
    if branches.is_empty() {
        return Err(Diagnostic::new("the history has no branch").help("start with `branch main`"));
    }
    let is_unused = |id: BranchId| commits.iter().all(|commit| commit.branch != id);
    match branches.iter().enumerate().find(|(id, _)| is_unused(*id)) {
        Some((_, Branch { name, span, .. })) => {
            Err(Diagnostic::at(*span, format!("the branch `{name}` has no commit"))
                .help(format!("add `commit {name}`, or remove the branch")))
        }
        None => Ok(()),
    }
}
