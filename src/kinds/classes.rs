//! Classes: what a program is made of, the members of each class and how the classes depend on each other.

use super::Kind;
use crate::diagnostic::{Diagnostic, Result, Span};
use crate::grammar::*;
use crate::graph::{Profile, Traits};
use crate::model::{Class, Diagram, Edge, End, Endpoint, Member, NodeId, Parameter, Role, Tip};
use crate::parser::Builder;
use crate::source::{Choice, Statement, Token, Word};

const ABSTRACT: Choice = Choice::flag("abstract", "It cannot be instantiated, or has no body: its name is in italics");
const EXTENDS: Choice = Choice::names("extends", "Shape", "The class or the interface that this one inherits from");
const IMPLEMENTS: Choice = Choice::names("implements", "Drawable, Printable", "The interfaces that it provides");
const COMPOSITION: Choice =
    Choice::flag("composition", "The whole owns the part, which does not exist without it: a filled diamond");
const AGGREGATION: Choice =
    Choice::flag("aggregation", "The whole gathers parts that exist without it: a hollow diamond");

const CLASS: &[Choice] = &[ABSTRACT, EXTENDS, IMPLEMENTS, HIGHLIGHT];
const INTERFACE: &[Choice] = &[EXTENDS, HIGHLIGHT];
const ENUMERATION: &[Choice] = &[IMPLEMENTS, HIGHLIGHT];

pub static KIND: Kind = Kind {
    name: "classes",
    help: "The classes of a program, their members, inheritance and relations",
    page: include_str!("../../docs/kinds/classes.md"),
    grammar: GRAMMAR,
    traits: Traits {
        weights: Profile {
            ratio: (0.9, 1.8),
            reversal: 8.0,
            fold: 8.0,
            interposed: 70.0,
            twins: 0.0,
            ..Profile::STANDARD
        },
        // A class stands near the ones it is related to.
        is_directed: false,
        trunk: Some(Tip::Triangle),
        ..Traits::STANDARD
    },
    // Each kind of relation has its own line, which UML defines.
    warnings: |_| Vec::new(),
    ..Kind::GRAPH
};

const GRAMMAR: Grammar = Grammar {
    aliases: &["class", "classdiagram", "uml"],
    options: &[SUBTITLE, LANGUAGE, THEME, LEGEND_HIGHLIGHT],
    keywords: &[&[
        own("class", "class Order { … }", "A class, with its members between the braces", CLASS, class),
        own("interface", "interface Drawable { … }", "What a class has to provide", INTERFACE, interface),
        own("enumeration", "enumeration Status { … }", "A type with a fixed list of values", ENUMERATION, enumeration),
        GROUP,
        GRID,
    ]],
    link: Some((relation, &[COMPOSITION, AGGREGATION])),
    fields: &[ABSTRACT],
    has_members: true,
    has_identifiers: true,
    hints: &[
        ("enum", "write `enumeration`"),
        ("package", "write `group`"),
        ("entity", "write `class`, or start a data model with `entities \"…\"`"),
    ],
    check_link,
    ..Grammar::GRAPH
};

fn class(builder: &mut Builder, statement: Statement) -> Result<()> {
    classifier(builder, statement, "class", CLASS)
}

fn interface(builder: &mut Builder, statement: Statement) -> Result<()> {
    classifier(builder, statement, "interface", INTERFACE)
}

fn enumeration(builder: &mut Builder, statement: Statement) -> Result<()> {
    classifier(builder, statement, "enumeration", ENUMERATION)
}

fn classifier(builder: &mut Builder, mut statement: Statement, word: &'static str, choices: &[Choice]) -> Result<()> {
    let block = statement.block.take();
    let id = builder.element(word, Role::Class, Icon::None, &mut statement)?;
    statement.end()?;
    let options = &statement.options;
    let (name, at) = (builder.diagram.nodes[id].name.clone(), builder.diagram.nodes[id].span);
    let mut class = Class {
        stereotype: (word != "class").then_some(word),
        is_abstract: options.has(ABSTRACT.name),
        ..Class::default()
    };
    for mut statement in block.into_iter().flatten() {
        if word == "enumeration" && read_literal(&name, &mut class, &statement)? {
            continue;
        }
        let member = member(builder, &mut statement)?;
        if member.is_abstract && !class.is_abstract && word != "interface" {
            let error =
                Diagnostic::at(statement.span, format!("`{name}` is not abstract, and one of its operations is"));
            return Err(match word {
                "class" => error.help(format!("write `class {name} [abstract]`")),
                _ => error.help("remove `[abstract]`"),
            });
        }
        let is_operation = member.parameters.is_some();
        let known = if is_operation { &mut class.operations } else { &mut class.attributes };
        // Two operations can share a name when their parameters differ.
        if known.iter().any(|other| other.name == member.name && other.parameters == member.parameters) {
            let what = if is_operation { "an operation" } else { "an attribute" };
            return Err(Diagnostic::at(statement.span, format!("`{name}` already has {what} `{}`", member.name)));
        }
        known.push(member);
    }
    builder.diagram.nodes[id].class = Some(class);

    let extended = options.names(EXTENDS.name, choices);
    if let Some((_, span)) = extended.get(1).filter(|_| word == "class") {
        return Err(Diagnostic::at(*span, "a class extends a single class")
            .help("the others are interfaces: `[extends: Shape, implements: Drawable, Printable]`"));
    }
    let implemented = options.names(IMPLEMENTS.name, choices);
    let parents = extended.iter().map(|parent| (parent, false)).chain(implemented.iter().map(|parent| (parent, true)));
    for (index, (parent, dashed)) in parents.clone().enumerate() {
        if parents.clone().take(index).any(|((other, _), _)| *other == parent.0) {
            return Err(Diagnostic::at(parent.1, format!("`{}` is given twice", parent.0)).help("keep one of them"));
        }
        let ends = [End::default(), End::with(Tip::Triangle)];
        builder.join(
            &(name.clone(), at),
            parent,
            Edge { dashed, ends: Some(Box::new(ends)), ..Edge::new(parent.1) },
        )?;
    }
    Ok(())
}

/// Reads a line of an enumeration when it is one of its values.
fn read_literal(name: &str, class: &mut Class, statement: &Statement) -> Result<bool> {
    let Some((text, span)) = statement.words.clone().member() else { return Ok(false) };
    if text.starts_with(SIGNS) || text.contains(['(', ':']) {
        return Ok(false);
    }
    if text.contains(char::is_whitespace) || text.contains(',') {
        return Err(Diagnostic::at(span, "an enumeration has one value on each line").help("without any comma"));
    }
    statement.options.check("a value", &[])?;
    if class.literals.contains(&text) {
        return Err(Diagnostic::at(span, format!("`{name}` already has a value `{text}`")));
    }
    class.literals.push(text);
    Ok(true)
}

/// Whether a word is a type of the usual languages, or a name written as the ones of classes.
fn is_type(word: &str) -> bool {
    const TYPES: [&str; 14] = [
        "bool", "boolean", "byte", "char", "date", "decimal", "double", "float", "int", "integer", "long", "str",
        "string", "void",
    ];
    word.starts_with(char::is_uppercase) || TYPES.contains(&word)
}

/// Public, private, protected and visible in its package.
const SIGNS: [char; 5] = ['+', '-', '\u{2212}', '#', '~'];

/// `- amount: Money`, `+ capture(amount: Money): Receipt [abstract]`.
fn member(builder: &Builder, statement: &mut Statement) -> Result<Member> {
    const EXAMPLE: &str = "a member is written `- amount: Money` or `+ capture(amount: Money): Receipt`";
    let Some((text, span)) = statement.words.member() else {
        return Err(Diagnostic::at(statement.span, "expected the name of a member").help(EXAMPLE));
    };
    statement.end()?;
    builder.check_options(&statement.options, "a member", GRAMMAR.fields)?;
    // Points at the end of what is read, which `rest` follows.
    let at = |rest: &str| {
        let start = text.chars().count() - rest.chars().count();
        Span { column: span.column + start, length: rest.chars().count().max(1), ..span }
    };
    let visibility = text.chars().next().filter(|sign| SIGNS.contains(sign));
    let unsigned = visibility.map_or(text.as_str(), |sign| &text[sign.len_utf8()..]).trim_start();
    let end = unsigned.find(|c: char| !(c.is_alphanumeric() || c == '_')).unwrap_or(unsigned.len());
    let (name, rest) = unsigned.split_at(end);
    if name.is_empty() {
        return Err(Diagnostic::at(at(unsigned), "expected the name of a member").help(EXAMPLE));
    }
    let (parameters, rest) = match rest.strip_prefix('(') {
        Some(inside) => {
            let error = || Diagnostic::at(at(rest), "this parenthesis is never closed").help(EXAMPLE);
            let end = closing(inside).ok_or_else(error)?;
            let parameters = parameters(&inside[..end]).ok_or_else(|| {
                Diagnostic::at(at(rest), "these parameters cannot be read")
                    .help("such as `(amount: Money, reason: String)`")
            })?;
            (Some(parameters), &inside[end + 1..])
        }
        None => (None, rest),
    };
    let rest = rest.trim_start();
    let kind = match rest.strip_prefix(':') {
        Some(kind) if kind.trim().is_empty() => {
            return Err(Diagnostic::at(at(rest), "expected a type after this colon").help(EXAMPLE));
        }
        Some(kind) => Some(tidy(kind)),
        None if rest.is_empty() => None,
        None => {
            let sign = visibility.map_or(String::new(), |sign| format!("{sign} "));
            let call = if parameters.is_some() { "()" } else { "" };
            let written = match rest.trim_end() {
                // `int id` or `void pay()`, as in Java.
                after if is_type(name) && parameters.is_none() => format!("{after}: {name}"),
                after if after.chars().all(char::is_alphanumeric) => format!("{name}{call}: {after}"),
                _ => format!("{name}{call}: Money"),
            };
            return Err(Diagnostic::at(at(rest), "the type of a member comes after a colon")
                .help(format!("such as `{sign}{written}`")));
        }
    };
    let is_abstract = statement.options.has(ABSTRACT.name);
    if let Some(span) = statement.options.span(ABSTRACT.name).filter(|_| parameters.is_none()) {
        return Err(Diagnostic::at(span, "an attribute is never abstract")
            .help(format!("an operation has parentheses: `{name}()`")));
    }
    let visibility = visibility.map(|sign| if sign == '\u{2212}' { '-' } else { sign });
    Ok(Member { visibility, name: name.to_owned(), parameters, kind, is_abstract })
}

/// One space between two words.
fn tidy(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Where the parenthesis that is open closes.
fn closing(text: &str) -> Option<usize> {
    let mut depth = 0;
    text.char_indices().find_map(|(at, c)| {
        match c {
            '(' => depth += 1,
            ')' if depth == 0 => return Some(at),
            ')' => depth -= 1,
            _ => {}
        }
        None
    })
}

/// `amount: Money, reasons: Map<String, Reason>`. Nothing when a parameter has no name, or no type after its colon.
fn parameters(text: &str) -> Option<Vec<Parameter>> {
    if text.trim().is_empty() {
        return Some(Vec::new());
    }
    let mut depth = 0;
    let parts = text.split(|c: char| {
        match c {
            '(' | '<' | '[' | '{' => depth += 1,
            ')' | '>' | ']' | '}' => depth -= 1,
            _ => {}
        }
        c == ',' && depth <= 0
    });
    let parameter = |part: &str| {
        let (name, kind) = part.split_once(':').map_or((part, None), |(name, kind)| (name, Some(tidy(kind))));
        let parameter = Parameter { name: tidy(name), kind };
        (!parameter.name.is_empty() && parameter.kind.as_deref() != Some("")).then_some(parameter)
    };
    parts.map(parameter).collect()
}

/// `Order 1 -- 1..* OrderLine "lines" [composition]`, `Renderer ..> Shape`.
fn relation(builder: &mut Builder, mut statement: Statement) -> Result<()> {
    const EXAMPLE: &str = "such as `Order 1 -- 1..* OrderLine \"lines\" [composition]`";
    let words = &mut statement.words;
    let from = words.expect("the first class")?;
    let first = words.bounds();
    let here = words.here();
    let (dashed, tip) = match words.peek() {
        Some(Token::Relation) => (false, None),
        Some(Token::Arrow { dashed, both_ways: false }) => (*dashed, Some(Tip::Open)),
        Some(Token::Arrow { both_ways: true, .. }) => {
            return Err(Diagnostic::at(here, "this link leads both ways").help("write `--` between the two classes"));
        }
        Some(Token::Comma) => {
            return Err(Diagnostic::at(here, "a relation joins two classes").help("write one line for each of them"));
        }
        _ => {
            return Err(Diagnostic::at(here, "expected `--`, `->` or `..>`").help(EXAMPLE));
        }
    };
    words.skip();
    let second = words.bounds();
    let to: Word = words.expect("the other class")?;
    let label = statement.text().filter(|label| !label.is_empty());
    statement.end()?;
    let options = &statement.options;
    if let Some(bounds) = first.as_ref().or(second.as_ref()).filter(|_| dashed) {
        return Err(Diagnostic::at(here, format!("a dependency has no `{bounds}`"))
            .help("write `--` for an association, or remove how many there are"));
    }
    let whole = match (options.span(COMPOSITION.name), options.span(AGGREGATION.name)) {
        (Some(_), Some(span)) => {
            return Err(Diagnostic::at(span, "this is already a composition").help("keep one of them"));
        }
        (Some(span), _) | (_, Some(span)) if dashed => {
            return Err(Diagnostic::at(span, "a dependency holds nothing").help("write `--` between the two classes"));
        }
        (Some(_), None) => Some(Tip::FilledDiamond),
        (None, Some(_)) => Some(Tip::HollowDiamond),
        (None, None) => None,
    };
    // What a class calls the other one is written beside it. A dependency has a name instead.
    let (label, role) = if dashed { (label, None) } else { (None, label) };
    let ends = [End { tip: whole, bounds: first, role: None }, End { tip, bounds: second, role }];
    builder.join(&from, &to, Edge { label, dashed, ends: Some(Box::new(ends)), ..Edge::new(from.1) })
}

fn check_link(diagram: &Diagram, edge: &Edge) -> Result<()> {
    let node = |end: Endpoint| match end {
        Endpoint::Node(node) => Ok(node),
        Endpoint::Group(group) => {
            let name = &diagram.groups[group].name;
            Err(Diagnostic::at(edge.span, format!("`{name}` is a group, and only classes have relations"))
                .help("write the relation with one of its classes"))
        }
    };
    let (from, to) = (node(edge.from)?, node(edge.to)?);
    if !edge.points_with(Tip::Triangle) {
        if from != to {
            return Ok(());
        }
        let name = &diagram.nodes[from].name;
        return Err(Diagnostic::at(edge.span, format!("this link joins `{name}` to itself"))
            .help(format!("write it as an attribute of the class: `- parent: {name}`")));
    }
    let word = |node: NodeId| diagram.nodes[node].class.as_ref().and_then(|class| class.stereotype).unwrap_or("class");
    let (child, parent) = (&diagram.nodes[from].name, &diagram.nodes[to].name);
    let error = |message: String| Diagnostic::at(edge.span, message);
    match (word(from), edge.dashed, word(to)) {
        ("class", false, "class") | (_, true, "interface") | ("interface", false, "interface") => {}
        ("interface", false, other) => {
            return Err(error(format!(
                "`{parent}` is {}, and an interface only extends interfaces",
                with_article(other)
            ))
            .help(format!("declare it with `interface {parent}`")));
        }
        (_, false, "interface") => {
            return Err(error(format!("`{parent}` is an interface")).help(format!("write `[implements: {parent}]`")));
        }
        (_, true, "class") => {
            return Err(error(format!("`{parent}` is a class")).help(format!("write `[extends: {parent}]`")));
        }
        (_, _, other) => return Err(error(format!("`{parent}` is {}, which has no children", with_article(other)))),
    }
    // Follows the parents: none of them can be the child.
    let parents = |node: NodeId| {
        diagram
            .edges()
            .filter(move |edge| edge.points_with(Tip::Triangle) && edge.from == Endpoint::Node(node))
            .filter_map(|edge| match edge.to {
                Endpoint::Node(parent) => Some(parent),
                Endpoint::Group(_) => None,
            })
    };
    let mut above = vec![to];
    let mut next = 0;
    while let Some(&node) = above.get(next) {
        if node == from {
            return Err(error(format!("`{child}` is its own ancestor")).help("remove one of the links between them"));
        }
        above.extend(parents(node).filter(|parent| !above.contains(parent)).collect::<Vec<_>>());
        next += 1;
    }
    Ok(())
}

fn with_article(word: &str) -> String {
    format!("{} {word}", if word.starts_with(['i', 'e']) { "an" } else { "a" })
}
