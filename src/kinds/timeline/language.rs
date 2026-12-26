//! Events and periods, whose dates stand where the other kinds have a name.

use crate::diagnostic::{Diagnostic, Result, Span};
use crate::grammar::*;
use crate::model::{Node, Role, Section};
use crate::parser::{self, Builder};
use crate::source::{Choice, Statement, Token, Words};
use crate::time::calendar::{Date, Dates, Precision};

const OPTIONS: &[Choice] = &[DESCRIPTION, ICON, HIGHLIGHT];

pub const GRAMMAR: Grammar = Grammar {
    aliases: &["roadmap"],
    options: &[SUBTITLE, LANGUAGE, THEME, LEGEND_HIGHLIGHT],
    keywords: &[&[
        dated(
            "event",
            "event 2026-02-12 \"Scope approved\"",
            "Something that happens on a date",
            |builder, statement| entry(builder, Role::Event, statement),
        ),
        dated(
            "period",
            "period 2026-01..2026-03 \"Design\"",
            "Something that lasts, from one date to another",
            |builder, statement| entry(builder, Role::Period, statement),
        ),
        own("section", "section \"Title\" { … }", "Events and periods under one title", &[], section),
    ]],
    link: None,
    hints: &[
        ("->", "the order of the dates is enough, and `..` joins the two dates of a period: `period 2026-03..2026-05`"),
        ("group", "a timeline has none: `section \"Title\" {` gathers its events and its periods"),
        ("grid", "a timeline has none: the dates decide where everything goes"),
    ],
    finish,
    ..Grammar::GRAPH
};

const fn dated(word: &'static str, example: &'static str, help: &'static str, read: Read) -> Keyword {
    Keyword { names: Names::None, ..own(word, example, help, OPTIONS, read) }
}

fn section(builder: &mut Builder, statement: Statement) -> Result<()> {
    builder.section(statement, |builder, title| {
        builder.diagram.sections.push(Section { title: Some(title), entries: Vec::new() });
    })
}

/// `event 2026-02-12 "Scope approved"`, `period 2026-01..2026-03 "Design"`.
fn entry(builder: &mut Builder, role: Role, mut statement: Statement) -> Result<()> {
    let span = statement.span;
    builder.check_section(span)?;
    let dates = dates(role, &mut statement.words)?;
    let first = builder.diagram.sections.iter().flat_map(|section| &section.entries).next();
    if first.is_some_and(|(_, first)| first.from.is_clock() != dates.from.is_clock()) {
        return Err(mixed_dates(span, dates.from));
    }
    let what = if role == Role::Event { "what happens" } else { "what lasts" };
    if statement.words.peek().is_none() && statement.text.is_none() {
        let at = statement.words.here();
        return Err(Diagnostic::at(at, format!("expected {what}")).help(example(role)));
    }
    let title = statement.text().unwrap_or_default();
    statement.end()?;
    let node = Node {
        icon: parser::icon(&statement.options)?,
        description: statement.options.text(DESCRIPTION.name),
        highlighted: builder.highlight(&statement.options)?,
        ..Node::new(String::new(), role, title, span)
    };
    let diagram = &mut builder.diagram;
    diagram.nodes.push(node);
    if diagram.sections.is_empty() {
        diagram.sections.push(Section { title: None, entries: Vec::new() });
    }
    let section = diagram.sections.last_mut().expect("there is at least one");
    section.entries.push((diagram.nodes.len() - 1, dates));
    Ok(())
}

fn dates(role: Role, words: &mut Words) -> Result<Dates> {
    let is_event = role == Role::Event;
    let from = date(role, words, if is_event { "the date of the event" } else { "its first date" })?;
    let here = words.here();
    let is_range = words.peek() == Some(&Token::Range);
    if is_event {
        return if is_range {
            Err(Diagnostic::at(here, "an event has a single date").help("what lasts is a `period`"))
        } else {
            Ok(Dates { from, to: from })
        };
    }
    if !words.take(&Token::Range) {
        return Err(Diagnostic::at(here, "expected `..` and the end of the period")
            .help(format!("{}. What does not last is an `event`", example(role))));
    }
    let here = words.here();
    let to = date(role, words, "its last date")?;
    if from.is_clock() != to.is_clock() {
        return Err(mixed_dates(here, to));
    }
    if to.end <= from.start {
        let is_instant = to.end == from.start && to.start == from.start;
        let message = if is_instant { "this period ends when it starts" } else { "this period ends before it starts" };
        let error = Diagnostic::at(here, message);
        return Err(if is_instant {
            error.help("what does not last is an `event`")
        } else if from.is_clock() {
            error.help("past midnight, write the day too: `2026-03-15T23:50..2026-03-16T00:20`")
        } else {
            error.help("write the first date, then the last one")
        });
    }
    Ok(Dates { from, to })
}

fn date(role: Role, words: &mut Words, what: &str) -> Result<Date> {
    let (word, span) = words.expect(what).map_err(|error| error.help(example(role)))?;
    if !word.starts_with(|c: char| c.is_ascii_digit()) {
        return Err(Diagnostic::at(span, format!("expected {what}")).help(example(role)));
    }
    let date = Date::parse(&word, span)?;
    if let Some(Token::Word(next)) = words.peek()
        && next.starts_with(|c: char| c.is_ascii_digit())
    {
        let error = |message: &str| Diagnostic::at(words.here(), message);
        let is_time = next.contains(':') && !next.contains('T') && date.precision == Precision::Day;
        return Err(if is_time {
            error("a day and its time are written in one word").help("join them with a `T`: `2026-03-15T14:30`")
        } else {
            error("two dates are written in one word")
                .help(format!("join them with two points: `period {word}..{next}`"))
        });
    }
    Ok(date)
}

fn finish(builder: &mut Builder) -> Result<()> {
    if builder.diagram.nodes.is_empty() {
        return Err(Diagnostic::new("the timeline has no entry").help(example(Role::Event)));
    }
    Ok(())
}

fn example(role: Role) -> &'static str {
    if role == Role::Period {
        "for example `period 2026-01..2026-03 \"Design\"`"
    } else {
        "for example `event 2026-03-15 \"Launch\"`"
    }
}

fn mixed_dates(span: Span, date: Date) -> Diagnostic {
    if date.is_clock() {
        Diagnostic::at(span, "this time has no day, while the dates before it have one")
            .help("write the day too: `2026-03-15T14:30`")
    } else {
        Diagnostic::at(span, "this date has a day, while the times before it have none")
            .help("write the day everywhere: `2026-03-15T14:30`")
    }
}
