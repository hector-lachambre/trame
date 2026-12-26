//! Layers and the components they hold.

use crate::diagnostic::{Diagnostic, Result, Span};
use crate::grammar::*;
use crate::model::{Frame, Group, Role, Stroke};
use crate::parser::Builder;
use crate::source::Choice;

pub const GRAMMAR: Grammar = Grammar {
    aliases: &["stack"],
    options: &[DELTA, NUMBERED, SUBTITLE, LANGUAGE, THEME, LEGEND_HIGHLIGHT],
    keywords: &[&[LAYER, COMPONENT, ACROSS]],
    link: None,
    hints: &[
        ("->", "their order is enough: each layer uses the one under it"),
        ("group", "a stack has none: `layer data { … }` gathers its components"),
        ("grid", "a stack has none: the order of the source decides where everything goes"),
    ],
    is_stacked: true,
    check_place,
    finish,
    ..Grammar::GRAPH
};

const OPTIONS: &[Choice] = &[DESCRIPTION, HIGHLIGHT];
const LAYER: Keyword = Keyword {
    word: "layer",
    help: "A layer, that uses the one under it. The first one is at the top",
    options: OPTIONS,
    ..GROUP
};
const ACROSS: Keyword = Keyword {
    word: "across",
    help: "What concerns every layer, drawn beside them",
    options: OPTIONS,
    meaning: Meaning::Group(Some(&BESIDE)),
    ..GROUP
};
const COMPONENT: Keyword = element("component", Role::Component, Icon::None, "A part of the layer that holds it");

/// What stands beside the layers.
const BESIDE: Frame = Frame { keyword: "across", title: "", color: None, stroke: Stroke::Solid, icon: None };
/// More of them would leave no room for the layers.
const MOST_BESIDE: usize = 2;

/// Refuses a layer in a layer, and a component outside of them.
fn check_place(what: &str, name: &str, open: Option<&Group>, span: Span) -> Result<()> {
    let error = match (what, open) {
        ("component", None) => Diagnostic::at(span, format!("`{name}` is outside the layers"))
            .help(format!("write it in the one it belongs to: `layer data {{ component {name} }}`")),
        ("component", Some(_)) | (_, None) => return Ok(()),
        (_, Some(open)) => Diagnostic::at(span, format!("`{name}` is inside the layer `{}`", open.name))
            .help("layers follow each other: close the first one with a `}` before this line"),
    };
    Err(error)
}

fn finish(builder: &mut Builder) -> Result<()> {
    let (beside, layers): (Vec<&Group>, Vec<&Group>) =
        builder.diagram.groups.iter().partition(|group| group.frame.is_some());
    if let Some(extra) = beside.get(MOST_BESIDE) {
        return Err(Diagnostic::at(extra.span, format!("only {MOST_BESIDE} layers can stand beside the others"))
            .help(format!("make `{}` an ordinary `layer`, or put its components in one of the others", extra.name)));
    }
    if layers.is_empty() {
        return Err(Diagnostic::at(builder.header, "the stack has no layer")
            .help("write them from the top one to the lowest one: `layer data { component database }`"));
    }
    Ok(())
}
