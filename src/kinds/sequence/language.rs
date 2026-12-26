//! Messages, and the fragments and the sections that hold them.

use crate::diagnostic::{Diagnostic, Result, Span};
use crate::grammar::*;
use crate::model::{Edge, Operator, Role, Step};
use crate::parser::{self, Builder};
use crate::source::{ELSE, SECTION, Statement, Token, Word};

pub const GRAMMAR: Grammar = Grammar {
    aliases: &["sequencediagram"],
    options: &[DELTA, NUMBERED, SUBTITLE, LANGUAGE, THEME, LEGEND_DASHED, LEGEND_HIGHLIGHT],
    keywords: &[&[
        SERVICE,
        // Nothing is drawn around a participant, so its shape says nothing.
        element("store", Role::Store, Icon::Default("store"), "Where data is kept: a database, a bucket, a cache"),
        QUEUE,
        PERSON,
        EXTERNAL,
        own(SECTION, "section \"Title\" { … }", "A part of the exchange, under its title", &[], section),
        own(
            "alt",
            "alt \"paid\" { … } else \"refused\" { … }",
            "Messages that depend on a condition, one case after the other",
            &[],
            |builder, statement| fragment(builder, Operator::Alt, statement),
        ),
        own(
            "opt",
            "opt \"first visit\" { … }",
            "Messages that are sent only under a condition",
            &[],
            |builder, statement| fragment(builder, Operator::Opt, statement),
        ),
        own("loop", "loop \"each item\" { … }", "Messages that are sent several times", &[], |builder, statement| {
            fragment(builder, Operator::Loop, statement)
        }),
    ]],
    link: Some((message, &[])),
    hints: &[
        ("grid", "a sequence has none: participants appear in the order they are declared"),
        ("group", "a sequence has none: `section \"Title\" {` separates the parts of the exchange"),
        (ELSE, "it follows the first case of an `alt`: `alt \"…\" {`, then `} else \"…\" {`"),
    ],
    own_link: OwnLink::Kept,
    is_ordered: true,
    ..Grammar::GRAPH
};

fn message(builder: &mut Builder, statement: Statement) -> Result<()> {
    let span = statement.span;
    builder.check_section(span)?;
    parser::links(builder, statement, |words| {
        let here = words.here();
        if words.take(&Token::Send) {
            return Ok(Edge { asynchronous: true, ..Edge::new(span) });
        }
        match words.arrow() {
            Some((dashed, false)) => Ok(Edge { dashed, ..Edge::new(span) }),
            Some((_, true)) => Err(Diagnostic::at(here, "a message goes one way")
                .help("write the call with `->`, then its reply with `..>`")),
            None => Err(Diagnostic::at(here, "expected a message").help("for example `app -> accounts \"sign in\"`")),
        }
    })
}

fn section(builder: &mut Builder, statement: Statement) -> Result<()> {
    builder.section(statement, |builder, title| builder.step(Step::Section(title)))
}

/// `alt "paid" { … } else "refused" { … }`, `opt "…" { … }` and `loop "…" { … }`.
fn fragment(builder: &mut Builder, operator: Operator, mut statement: Statement) -> Result<()> {
    let (name, span) = (operator.name(), statement.span);
    builder.check_section(span)?;
    let (guard, at) = statement.expect_text(&format!("the condition of the `{name}`"))?;
    let example = format!("such as `{name} \"the code is valid\" {{`");
    let block = statement.block.take();
    let others = if operator == Operator::Alt { std::mem::take(&mut statement.others) } else { Vec::new() };
    statement.end()?;
    let Some(block) = block else {
        return Err(Diagnostic::at(at, format!("the messages of this `{name}` go between braces")).help(example));
    };
    builder.step(Step::Open(operator, condition((guard, at))?));
    case(builder, block, name, span)?;
    for mut other in others {
        let guard = other.text.take().map_or(Ok("else".to_owned()), condition)?;
        builder.step(Step::Else(guard));
        case(builder, other.block.unwrap_or_default(), ELSE, other.span)?;
    }
    builder.step(Step::Close);
    Ok(())
}

fn condition((guard, span): Word) -> Result<String> {
    if guard.starts_with('[') {
        return Err(Diagnostic::at(span, "the brackets of a condition are drawn by the compiler")
            .help("write the condition alone: `alt \"paid\" {`"));
    }
    Ok(guard)
}

/// Reads the messages of a fragment that depend on one condition.
fn case(builder: &mut Builder, block: Vec<Statement>, name: &str, span: Span) -> Result<()> {
    let links = builder.link_count();
    builder.inside_block(|builder| builder.read(block))?;
    if builder.link_count() == links {
        return Err(Diagnostic::at(span, format!("this `{name}` has no message")).help("add one, or remove it"));
    }
    Ok(())
}
