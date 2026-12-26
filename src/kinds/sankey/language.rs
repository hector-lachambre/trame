//! Nodes, the stages they stand in, and flows that carry a quantity from one to another.

use super::network::{self, Network};
use super::scale;
use crate::diagnostic::{Diagnostic, Result, Span};
use crate::grammar::*;
use crate::model::{Diagram, Edge, Endpoint, Group, NodeId, Role};
use crate::parser::Builder;
use crate::quantity::Quantity;
use crate::source::{self, Statement, Token};

pub const GRAMMAR: Grammar = Grammar {
    aliases: &["flows"],
    options: &[UNIT, SUBTITLE, LANGUAGE, THEME, LEGEND_HIGHLIGHT],
    keywords: &[&[NODE, STAGE]],
    link: Some((flow, &[])),
    hints: &[
        ("group", "a `stage` gathers the nodes of a column: `stage teams \"Teams\" {`"),
        ("grid", "the compiler orders the nodes of each stage itself"),
    ],
    check_place,
    check_link,
    check,
    ..Grammar::GRAPH
};

const NODE: Keyword = Keyword {
    options: &[HIGHLIGHT],
    ..element("node", Role::Step, Icon::None, "Where a quantity comes from, or goes to")
};
const STAGE: Keyword = Keyword { word: "stage", help: "The nodes of one column", ..GROUP };

const EXAMPLE: &str = "such as `product -> compute 46`";

/// `product -> compute 46`.
fn flow(builder: &mut Builder, mut statement: Statement) -> Result<()> {
    let words = &mut statement.words;
    let from = words.expect("the node the flow starts from").map_err(|error| error.help(EXAMPLE))?;
    if words.peek() == Some(&Token::Comma) {
        return Err(Diagnostic::at(words.here(), "a flow has a single source")
            .help("write one line for each of them, with its own quantity"));
    }
    let here = words.here();
    if words.arrow() != Some((false, false)) {
        return Err(Diagnostic::at(here, "expected `->`").help(format!("a flow goes one way, {EXAMPLE}")));
    }
    let to = words.expect("the node the flow leads to").map_err(|error| error.help(EXAMPLE))?;
    if words.peek() == Some(&Token::Comma) {
        return Err(Diagnostic::at(words.here(), "a flow has a single target")
            .help("write one line for each of them, with its own quantity"));
    }
    if source::is_number(&to.0) {
        return Err(Diagnostic::at(to.1, "expected the node the flow leads to").help(EXAMPLE));
    }
    let here = words.here();
    let Some((number, span)) = words.number() else {
        let example = format!("such as `{} -> {} 46`", from.0, to.0);
        return Err(Diagnostic::at(here, "expected the quantity of the flow").help(example));
    };
    let quantity = Quantity::parse(&number, span)?;
    if quantity.is_zero() {
        return Err(Diagnostic::at(span, "nothing goes through this flow").help("remove it, or write its quantity"));
    }
    match words.peek() {
        Some(Token::Comma) => {
            return Err(Diagnostic::at(words.here(), "decimals come after a point").help("such as `12.5`"));
        }
        Some(Token::Word(_) | Token::Count(_)) => {
            return Err(Diagnostic::at(words.here(), "a quantity is a single number")
                .help("write `12500` without a space, and the unit on the first line: `[unit: \"k€\"]`"));
        }
        _ => {}
    }
    if let Some((_, span)) = statement.text {
        return Err(Diagnostic::at(span, "a flow has no text")
            .help("its ends and its width say everything: a title goes on the nodes"));
    }
    statement.end()?;
    builder.join(&from, &to, Edge { quantity: Some(quantity), ..Edge::new(from.1) })
}

fn check_place(what: &str, _: &str, open: Option<&Group>, span: Span) -> Result<()> {
    match open {
        Some(open) if what == STAGE.word => {
            Err(Diagnostic::at(span, format!("this stage is inside the stage `{}`", open.name))
                .help("stages follow each other: close the first one with a `}` before this line"))
        }
        _ => Ok(()),
    }
}

fn check_link(diagram: &Diagram, edge: &Edge) -> Result<()> {
    let node = |end: Endpoint| match end {
        Endpoint::Node(node) => Ok(node),
        Endpoint::Group(stage) => {
            let name = &diagram.groups[stage].name;
            Err(Diagnostic::at(edge.span, format!("`{name}` is a stage, and a flow joins two nodes"))
                .help("write a flow for each of its nodes"))
        }
    };
    let (from, to) = (node(edge.from)?, node(edge.to)?);
    let [source, target] = [from, to].map(|node| &diagram.nodes[node]);
    let earlier: Vec<&Edge> = diagram.edges().take_while(|other| other.span != edge.span).collect();
    if let Some(same) = earlier.iter().find(|other| (other.from, other.to) == (edge.from, edge.to)) {
        let total: Quantity = [same, edge].into_iter().filter_map(|edge| edge.quantity).sum();
        return Err(Diagnostic::at(edge.span, format!("line {} already has this flow", same.span.line)).help(format!(
            "keep one of them, or add them up: `{} -> {} {}`",
            source.name,
            target.name,
            total.source()
        )));
    }
    if let (Some(left), Some(right)) = (source.parent, target.parent)
        && left >= right
    {
        let [left, right] = [left, right].map(|stage| &diagram.groups[stage].name);
        let message = format!("this flow goes from the stage `{left}` to the stage `{right}`");
        return Err(Diagnostic::at(edge.span, message).help("a flow goes to a later stage, in the order of the source"));
    }
    if leads(&earlier, to, from) {
        let message = format!("this flow makes a cycle: `{}` already leads to `{}`", target.name, source.name);
        return Err(Diagnostic::at(edge.span, message)
            .help("give what comes back a node of its own, at the end of the diagram"));
    }
    Ok(())
}

/// Whether flows go from one node to another, through any number of others.
fn leads(flows: &[&Edge], from: NodeId, to: NodeId) -> bool {
    let mut reached = vec![Endpoint::Node(from)];
    let mut next = 0;
    while let Some(&node) = reached.get(next) {
        let targets: Vec<Endpoint> = flows.iter().filter(|flow| flow.from == node).map(|flow| flow.to).collect();
        targets.into_iter().for_each(|target| {
            if !reached.contains(&target) {
                reached.push(target);
            }
        });
        next += 1;
    }
    reached.contains(&Endpoint::Node(to))
}

fn check(diagram: &Diagram) -> Result<()> {
    for (id, node) in diagram.nodes.iter().enumerate() {
        let name = &node.name;
        if let Some(stage) = diagram.groups.first().filter(|_| node.parent.is_none()) {
            return Err(Diagnostic::at(node.span, format!("`{name}` is outside the stages")).help(format!(
                "write it in the one it belongs to, such as `stage {} {{`, or remove them all",
                stage.name
            )));
        }
        if !diagram.edges().any(|edge| [edge.from, edge.to].contains(&Endpoint::Node(id))) {
            return Err(Diagnostic::at(node.span, format!("`{name}` has no flow"))
                .help(format!("write what comes in or what goes out, such as `{name} -> other 12`, or remove it")));
        }
    }
    Ok(())
}

/// Nodes that lose or create something, and flows too small for the scale.
pub fn warnings(diagram: &Diagram) -> Vec<Diagnostic> {
    let unbalanced = diagram.nodes.iter().zip(network::totals(diagram)).filter_map(|(node, (received, sent))| {
        let is_through = !received.is_zero() && !sent.is_zero();
        (is_through && received != sent).then(|| {
            let what = if received > sent { "goes nowhere" } else { "comes from nowhere" };
            let (name, difference) = (&node.name, received.abs_diff(sent));
            Diagnostic::at(node.span, format!("`{name}` receives {received} and sends {sent}: {difference} {what}"))
                .warning()
                .help("add the missing flow, or a node for what is lost")
        })
    });
    let smallest = diagram.edges().min_by_key(|edge| edge.quantity);
    let scale = scale(&Network::new(diagram));
    let thickened = smallest.filter(|edge| scale * network::quantity(edge).value() < 1.0).map(|edge| {
        let quantity = network::quantity(edge);
        Diagnostic::at(edge.span, format!("{quantity} is too small for the scale: this flow is drawn wider than it is"))
            .warning()
            .help("gather the smallest flows in one node, such as `others`")
    });
    unbalanced.chain(thickened).collect()
}
