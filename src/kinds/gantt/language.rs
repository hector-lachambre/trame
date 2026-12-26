//! Tasks with a duration, milestones, and the dependencies that decide when each one starts.

use std::ops::Range;

use crate::diagnostic::{Diagnostic, Result, Span};
use crate::grammar::*;
use crate::model::{Diagram, Edge, NodeId, Role};
use crate::parser::{self, Builder};
use crate::source::{Choice, Statement, Word};
use crate::time::calendar::{self, DAY, Date, Minutes, Precision};

use super::schedule::{Schedule, WEEK};

const DURATION: Choice =
    Choice::word("duration", "2w", "How long the task takes, in working days (`3d`) or in weeks (`2w`)");
/// The day that a task waits for.
const NOT_BEFORE: Choice = Choice::word(START.name, "2027-03-15", "The task starts on this day, and not before");
/// The day of a milestone.
const DATE: Choice = Choice::word("date", "2027-03-15", "The day it is reached, which the schedule has to respect");
/// Digits of the longest duration.
const DIGITS: usize = 3;

pub const GRAMMAR: Grammar = Grammar {
    aliases: &["schedule", "projectplan", "ganttchart"],
    options: &[START, SUBTITLE, LANGUAGE, THEME, LEGEND_HIGHLIGHT],
    keywords: &[&[
        own(
            "task",
            "task design \"Design\" [duration: 2w]",
            "Work that takes time, and starts when all it depends on is finished",
            &[DURATION, NOT_BEFORE, DESCRIPTION, HIGHLIGHT],
            task,
        ),
        own(
            "milestone",
            "milestone launch \"Launch\"",
            "A moment that takes no time, drawn as a diamond",
            &[DATE, DESCRIPTION, HIGHLIGHT],
            milestone,
        ),
        own("section", "section \"Title\" { … }", "Tasks under one title", &[], section),
    ]],
    link: Some((dependencies, &[])),
    hints: &[
        ("group", "a schedule has none: `section \"Title\" {` gathers its tasks"),
        ("grid", "a schedule has none: the dates decide where everything goes"),
        ("event", "what takes no time is a `milestone`"),
        ("period", "what lasts is a `task`, with its `duration`"),
    ],
    finish,
    check_link: |diagram, edge| if edge.from == edge.to { Err(own_dependency(diagram, edge)) } else { Ok(()) },
    check: |diagram| Schedule::new(diagram).map(drop),
    ..Grammar::GRAPH
};

/// What a schedule is made of, in the order of the source.
#[derive(Debug, Clone, Default)]
pub struct Plan {
    /// Its first day. Without it, the days are only counted.
    pub start: Option<Minutes>,
    pub tasks: Vec<Task>,
    /// The title of each section, with the rank of its first task.
    pub sections: Vec<(String, usize)>,
}

impl Plan {
    /// The section that starts with this task: its title and the ranks of its tasks.
    pub fn section_at(&self, task: usize) -> Option<(&str, Range<usize>)> {
        let at = self.sections.iter().position(|(_, first)| *first == task)?;
        let end = self.sections.get(at + 1).map_or(self.tasks.len(), |(_, first)| *first);
        Some((&self.sections[at].0, task..end))
    }
}

/// A task or a milestone.
#[derive(Debug, Clone)]
pub struct Task {
    pub node: NodeId,
    /// In working days: none for a milestone.
    pub duration: i64,
    /// The day that the author imposes, and where it is written.
    pub date: Option<(Minutes, Span)>,
}

fn section(builder: &mut Builder, statement: Statement) -> Result<()> {
    builder.section(statement, |builder, title| {
        let plan = &mut builder.diagram.plan;
        plan.sections.push((title, plan.tasks.len()));
    })
}

fn task(builder: &mut Builder, statement: Statement) -> Result<()> {
    let duration = statement.options.value(DURATION.name).map(|(word, span)| duration(&word, span)).transpose()?;
    let date = statement.options.value(START.name);
    entry(builder, Role::Task, statement, |name, span| {
        let missing = || {
            Diagnostic::at(span, format!("`{name}` has no duration"))
                .help("add `duration: 3d` or `duration: 2w` to its options. What takes no time is a `milestone`")
        };
        Ok((duration.ok_or_else(missing)?, date))
    })
}

fn milestone(builder: &mut Builder, statement: Statement) -> Result<()> {
    let date = statement.options.value(DATE.name);
    entry(builder, Role::Milestone, statement, |_, _| Ok((0, date)))
}

/// Adds a task or a milestone, whose duration and date come from `read` once its name is known.
fn entry(
    builder: &mut Builder,
    role: Role,
    mut statement: Statement,
    read: impl FnOnce(&str, Span) -> Result<(i64, Option<Word>)>,
) -> Result<()> {
    builder.check_section(statement.span)?;
    let word = if role == Role::Task { "task" } else { "milestone" };
    let node = builder.element(word, role, Icon::None, &mut statement)?;
    statement.end()?;
    let known = &builder.diagram.nodes[node];
    let (duration, date) = read(&known.name, known.span)?;
    let date = date.map(|(word, span)| Ok((working_day(&word, span)?, span))).transpose()?;
    builder.diagram.plan.tasks.push(Task { node, duration, date });
    Ok(())
}

/// `3d` or `2w`, in working days.
fn duration(word: &str, span: Span) -> Result<i64> {
    let refuse = |message: String, help: &str| Err(Diagnostic::at(span, message).help(help));
    let digits = word.trim_end_matches(|c: char| !c.is_ascii_digit());
    let unit = match &word[digits.len()..] {
        "d" => 1,
        "w" => WEEK,
        "" => {
            return refuse(
                format!("`{word}` has no unit"),
                &format!("write `{word}d` for days or `{word}w` for weeks"),
            );
        }
        _ => {
            return refuse(
                format!("`{word}` is not a duration"),
                "a duration is written in days or in weeks: `3d`, `2w`",
            );
        }
    };
    if digits.is_empty() || !digits.bytes().all(|c| c.is_ascii_digit()) {
        return refuse(
            format!("`{word}` is not a duration"),
            "a duration is a whole number of days or weeks: `3d`, `2w`",
        );
    }
    if digits.len() > DIGITS {
        return refuse(format!("`{word}` is too long for a task"), "a task lasts at most 999 days or 999 weeks");
    }
    match digits.parse() {
        Ok(0) | Err(_) => refuse("a task lasts at least a day".to_owned(), "what takes no time is a `milestone`"),
        Ok(count) => Ok(unit * count),
    }
}

fn working_day(word: &str, span: Span) -> Result<Minutes> {
    let date = Date::parse(word, span)?;
    if date.precision != Precision::Day {
        return Err(Diagnostic::at(span, format!("`{word}` is not a day")).help("write the whole date: `2027-03-15`"));
    }
    let monday = calendar::week_start(date.start) + calendar::WEEK;
    let name = match (monday - date.start) / DAY {
        1 => "Sunday",
        2 => "Saturday",
        _ => return Ok(date.start),
    };
    Err(Diagnostic::at(span, format!("`{word}` is a {name}")).help(format!(
        "a schedule counts the working days, from Monday to Friday: the next one is `{}`",
        calendar::iso_day(monday)
    )))
}

/// `a, b -> c`: the second one starts once those before it are finished.
fn dependencies(builder: &mut Builder, statement: Statement) -> Result<()> {
    if let Some((_, span)) = statement.text {
        return Err(Diagnostic::at(span, "a dependency has no label")
            .help("say it in the `description` of the task that starts next"));
    }
    parser::links(builder, statement, |words| {
        let here = words.here();
        match words.arrow() {
            Some((false, false)) => Ok(Edge::new(here)),
            None if words.peek().is_none_or(|token| !token.is_link()) => {
                Err(Diagnostic::at(here, "expected a link").help("for example `a, b -> c`"))
            }
            _ => Err(Diagnostic::at(here, "a dependency is written `->`")
                .help("it goes from a task to the one that starts after it: `design -> build`")),
        }
    })
}

fn own_dependency(diagram: &Diagram, edge: &Edge) -> Diagnostic {
    let crate::model::Endpoint::Node(node) = edge.from else { unreachable!("a schedule has no groups") };
    Diagnostic::at(edge.span, format!("`{}` cannot depend on itself", diagram.nodes[node].name))
        .help("a dependency joins two tasks: `design -> build`")
}

fn finish(builder: &mut Builder) -> Result<()> {
    let start = builder.diagram.start.take();
    let plan = &mut builder.diagram.plan;
    if plan.tasks.is_empty() {
        return Err(
            Diagnostic::new("the schedule has no task").help("add one: `task design \"Design\" [duration: 2w]`")
        );
    }
    plan.start = start.map(|(word, span)| working_day(&word, span)).transpose()?;
    let dates = plan.tasks.iter().filter_map(|task| Some((&builder.diagram.nodes[task.node], task.date?)));
    for (node, (date, span)) in dates {
        let Some(start) = plan.start else {
            return Err(Diagnostic::at(span, "the schedule has no start, so this date has no place in it").help(
                format!("add the first day of the schedule to its first line: `[start: {}]`", calendar::iso_day(date)),
            ));
        };
        if date < start {
            let start = calendar::iso_day(start);
            return Err(Diagnostic::at(span, format!("`{}` comes before the start of the schedule", node.name))
                .help(format!("the schedule starts on `{start}`: change this date, or that one")));
        }
    }
    Ok(())
}
