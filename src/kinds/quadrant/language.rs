//! Two axes, the quarters they make, and items that say where they stand with the names of the axes.

use crate::diagnostic::{Diagnostic, Result, Span};
use crate::geometry::Point;
use crate::grammar::*;
use crate::model::{NodeId, Role};
use crate::parser::Builder;
use crate::source::{Choice, Statement};

const FROM: Choice = Choice::text("from", "The low end of the axis");
const TO: Choice = Choice::text("to", "The high end of the axis");
const AT: Choice =
    Choice::one_of("at", &["top-left", "top-right", "bottom-left", "bottom-right"], "The quarter that gets this name");
/// The end of each axis.
const HIGHEST: f64 = 100.0;

pub const GRAMMAR: Grammar = Grammar {
    aliases: &["quadrantchart", "matrix"],
    options: &[SUBTITLE, LANGUAGE, THEME, LEGEND_HIGHLIGHT],
    keywords: &[&[
        own(
            "axis",
            "axis effort [from: \"Low effort\", to: \"High effort\"]",
            "One of the two axes: the first one goes across, the second one goes up",
            &[FROM, TO],
            axis,
        ),
        own(
            "quarter",
            "quarter \"Quick wins\" [at: top-left]",
            "The name of one of the four quarters",
            &[AT, HIGHLIGHT],
            quarter,
        ),
        Keyword {
            measures: Some("axis"),
            ..own(
                "item",
                "item search \"Search\" [effort: 30, value: 80]",
                "A point, with its place on each axis, from 0 to 100",
                &[DESCRIPTION, HIGHLIGHT],
                item,
            )
        },
    ]],
    link: None,
    hints: &[
        ("->", "the place of the items is enough, or use a `flowchart`"),
        ("group", "a quadrant has none: its axes make four quarters, and `quarter` names them"),
        ("grid", "a quadrant has none: the numbers decide where everything goes"),
    ],
    finish: |builder| axes(builder).map(drop),
    ..Grammar::GRAPH
};

/// What a quadrant is made of, in the order of the source.
#[derive(Debug, Clone, Default)]
pub struct Quadrant {
    /// The one that goes across, then the one that goes up.
    pub axes: Vec<Axis>,
    pub quarters: Vec<(NodeId, Corner)>,
    /// Each item, with its number on both axes.
    pub items: Vec<(NodeId, Point)>,
}

/// The names of the ends of an axis. An axis that only has a title shows it at its high end.
#[derive(Debug, Clone)]
pub struct Axis {
    pub from: Option<String>,
    pub to: String,
}

/// One of the four quarters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Corner {
    pub is_right: bool,
    pub is_top: bool,
}

impl Corner {
    /// The quarter of an item. The high half holds the middle.
    pub fn of(score: Point) -> Self {
        Self { is_right: score.x >= HIGHEST / 2.0, is_top: score.y >= HIGHEST / 2.0 }
    }
}

/// The names of both axes, which are the options of an item.
fn axes(builder: &Builder) -> Result<[&str; 2]> {
    match builder.measures.as_slice() {
        [across, up, ..] => Ok([across, up]),
        names => {
            Err(Diagnostic::at(builder.header, "a quadrant has two axes, the first one across, the second one up")
                .help(if names.is_empty() {
                    "add `axis effort [from: \"Low effort\", to: \"High effort\"]`, then another one"
                } else {
                    "add the second one: `axis value [from: \"Low value\", to: \"High value\"]`"
                }))
        }
    }
}

fn axis(builder: &mut Builder, mut statement: Statement) -> Result<()> {
    if builder.diagram.quadrant.axes.len() == 2 {
        return Err(Diagnostic::at(statement.span, "a quadrant has two axes, and this is another one")
            .help("remove it, or say it in the `description` of the items"));
    }
    let title = statement.text.as_ref().map(|(_, span)| *span);
    let options = statement.options.clone();
    let id = builder.element("axis", Role::Item, Icon::None, &mut statement)?;
    statement.end()?;
    let node = &builder.diagram.nodes[id];
    let ends = match (options.text(FROM.name), options.text(TO.name)) {
        (Some(_), Some(_)) if title.is_some() => {
            return Err(Diagnostic::at(
                title.unwrap_or(node.span),
                "this title is never drawn: the axis names its ends",
            )
            .help("remove the title, or both `from` and `to`"));
        }
        (Some(from), Some(to)) => Axis { from: Some(from), to },
        (None, None) => Axis { from: None, to: node.title.clone() },
        (from, _) => {
            let missing = if from.is_some() { TO } else { FROM };
            return Err(Diagnostic::at(node.span, format!("`{}` names only one of its ends", node.name))
                .help(format!("add `{}: \"…\"`", missing.name)));
        }
    };
    builder.diagram.quadrant.axes.push(ends);
    Ok(())
}

fn quarter(builder: &mut Builder, mut statement: Statement) -> Result<()> {
    let id = builder.element("quarter", Role::Item, Icon::None, &mut statement)?;
    statement.end()?;
    let node = &builder.diagram.nodes[id];
    let Some((place, span)) = statement.options.value(AT.name) else {
        return Err(Diagnostic::at(node.span, format!("`{}` does not say which quarter it is", node.name))
            .help("add `at: top-left`, `top-right`, `bottom-left` or `bottom-right`"));
    };
    let corner = Corner { is_right: place.ends_with("right"), is_top: place.starts_with("top") };
    let quarters = &mut builder.diagram.quadrant.quarters;
    if let Some((other, _)) = quarters.iter().find(|(_, other)| *other == corner) {
        let line = builder.diagram.nodes[*other].span.line;
        return Err(Diagnostic::at(span, format!("line {line} already names the quarter `{place}`"))
            .help("keep one of them, or give this one another place"));
    }
    quarters.push((id, corner));
    Ok(())
}

fn item(builder: &mut Builder, mut statement: Statement) -> Result<()> {
    let [across, up] = axes(builder)?.map(str::to_owned);
    let id = builder.element("item", Role::Item, Icon::None, &mut statement)?;
    statement.end()?;
    let node = &builder.diagram.nodes[id];
    let score = |axis: &str| {
        let Some((score, span)) = statement.options.number(axis) else {
            return Err(Diagnostic::at(node.span, format!("`{}` has no place on the axis `{axis}`", node.name))
                .help(format!("add `{axis}: 50` to its options, from 0 to 100")));
        };
        if score <= HIGHEST { Ok(score) } else { Err(out_of_range(axis, span)) }
    };
    let score = Point::new(score(&across)?, score(&up)?);
    builder.diagram.quadrant.items.push((id, score));
    Ok(())
}

fn out_of_range(axis: &str, span: Span) -> Diagnostic {
    Diagnostic::at(span, format!("`{axis}` goes from 0 to 100"))
        .help("0 is the low end of the axis, 50 its middle and 100 its high end")
}
