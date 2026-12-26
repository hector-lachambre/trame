//! Entities: the tables of a data model, their fields and their relations.

use super::Kind;
use crate::diagnostic::{Diagnostic, Result, Span};
use crate::grammar::*;
use crate::graph::{Profile, Traits};
use crate::model::{Change, Count, Diagram, Edge, Endpoint, Field, Relation, Role};
use crate::parser::{self, Builder};
use crate::source::{Choice, Statement, Token, Word};
use crate::table;

const KEY: Choice = Choice::flag("key", "The field is the primary key, or a part of it");
const UNIQUE: Choice = Choice::flag("unique", "Two rows cannot have the same value");
const NULL: Choice = Choice::flag("null", "The field can be empty");
const LABEL: Choice = Choice::text("label", "The name of the relation that `ref` draws");

pub static KIND: Kind = Kind {
    name: "entities",
    help: "A data model, its tables and their relations in crow's foot notation",
    page: include_str!("../../docs/kinds/entities.md"),
    grammar: GRAMMAR,
    traits: Traits {
        weights: Profile {
            ratio: (0.9, 1.8),
            reversal: 8.0,
            fold: 8.0,
            interposed: 70.0,
            twins: 0.0,
            span: 1,
            ..Profile::STANDARD
        },
        // An entity stands near the ones it is related to.
        is_directed: false,
        symbol: table::SYMBOL,
        ..Traits::STANDARD
    },
    ..Kind::GRAPH
};

const GRAMMAR: Grammar = Grammar {
    aliases: &["er", "erd", "erdiagram", "entity", "datamodel", "database"],
    options: &[DELTA, SUBTITLE, LANGUAGE, THEME, LEGEND_HIGHLIGHT],
    keywords: &[&[
        own(
            "entity",
            "entity customer { … }",
            "A table, with a field on each line between the braces, or only the name of an entity",
            &[DESCRIPTION, HIGHLIGHT],
            entity,
        ),
        GROUP,
        GRID,
    ]],
    link: Some((relation, &[])),
    fields: &[KEY, UNIQUE, NULL, REF, LABEL],
    check_link,
    ..Grammar::GRAPH
};

fn entity(builder: &mut Builder, mut statement: Statement) -> Result<()> {
    let block = statement.block.take();
    let node = builder.element("entity", Role::Entity, Icon::None, &mut statement)?;
    statement.end()?;
    let Some(block) = block else { return Ok(()) };
    let name = builder.diagram.nodes[node].name.clone();
    if let Some(at) = statement.options.span(DESCRIPTION.name) {
        return Err(Diagnostic::at(at, format!("`{name}` has a description and fields"))
            .help("a table has no room for a description: keep one of them"));
    }
    let mut fields: Vec<(Field, Statement)> = Vec::new();
    for mut statement in block {
        let field = field(builder, &mut statement)?;
        // Each version of the table can have its own.
        let is_met = |other: &Field| {
            let changes = [field.change, other.change];
            !(changes.contains(&Some(Change::Added)) && changes.contains(&Some(Change::Removed)))
        };
        if fields.iter().any(|(other, _)| other.name == field.name && is_met(other)) {
            let message = format!("`{name}` already has a field `{}`", field.name);
            return Err(Diagnostic::at(statement.span, message));
        }
        fields.push((field, statement));
    }
    let keys = fields.iter().filter(|(field, _)| field.key).count();
    for (field, Statement { options, span: at, .. }) in &fields {
        let Some(target) = options.value(REF.name) else { continue };
        let is_alone = field.unique || (field.key && keys == 1);
        let relation = Relation {
            from: if field.null { Count::ZeroOrOne } else { Count::One },
            to: if is_alone { Count::ZeroOrOne } else { Count::ZeroOrMany },
        };
        // The relation comes and goes with the field that holds it, or with its whole table.
        let change = field.change.or(builder.diagram.nodes[node].change).filter(|change| *change != Change::Changed);
        let edge = Edge { label: options.text(LABEL.name), relation: Some(relation), change, ..Edge::new(target.1) };
        relate(builder, &target, &(name.clone(), *at), edge)?;
    }
    builder.diagram.nodes[node].fields = fields.into_iter().map(|(field, _)| field).collect();
    Ok(())
}

/// `customer_id uuid [null, ref: customer, label: "places"]`.
fn field(builder: &Builder, statement: &mut Statement) -> Result<Field> {
    let (name, _) = statement.words.expect("the name of a field")?;
    // A type of several words is a text.
    let kind = statement.words.word().map(|(kind, _)| kind).or_else(|| statement.text());
    if let Some(Token::Word(word)) = statement.words.peek() {
        let error = Diagnostic::at(statement.words.here(), format!("`{word}` says nothing about a field"));
        return Err(match word.to_lowercase().as_str() {
            "primary" | "pk" => error.help("its key is an option: `[key]`"),
            "references" | "foreign" | "fk" => error.help("it points to an entity with an option: `[ref: customer]`"),
            "not" => error.help("a field always has a value, unless it is written `[null]`"),
            _ => error.help("after its name and its type, a field has options: `[key]`, `[unique]`, `[null]`"),
        });
    }
    if statement.words.peek().is_some_and(Token::is_link) {
        return Err(Diagnostic::at(statement.words.here(), "a field points to an entity with an option")
            .help("write `[ref: customer]`"));
    }
    statement.end()?;
    let options = &statement.options;
    builder.check_options(options, "a field", GRAMMAR.fields)?;
    let has = |choice: Choice| options.has(choice.name);
    if has(KEY) && has(NULL) {
        return Err(Diagnostic::at(statement.span, "a key is never null").help("remove `key` or `null`"));
    }
    if let Some(span) = options.span(LABEL.name).filter(|_| !has(REF)) {
        return Err(Diagnostic::at(span, "this label belongs to no relation").help("add the entity: `[ref: customer]`"));
    }
    Ok(Field {
        name,
        kind,
        key: has(KEY),
        unique: has(UNIQUE),
        null: has(NULL),
        foreign: has(REF),
        change: parser::change(options)?,
        span: statement.span,
    })
}

/// `customer 1 -- * order "places"`.
fn relation(builder: &mut Builder, mut statement: Statement) -> Result<()> {
    const EXAMPLE: &str = "write how many on each side: `customer 1 -- * order`";
    let words = &mut statement.words;
    let from = words.expect("the first entity")?;
    if matches!(words.peek(), Some(Token::Arrow { .. } | Token::Send | Token::Comma)) {
        return Err(Diagnostic::at(words.here(), "entities are joined by relations").help(EXAMPLE));
    }
    let missing = |span: Span| Diagnostic::at(span, "expected `1`, `0..1`, `*` or `1..*`").help(EXAMPLE);
    let first = words.count().ok_or_else(|| missing(words.here()))?;
    if !words.take(&Token::Relation) {
        return Err(Diagnostic::at(words.here(), "expected `--`").help(EXAMPLE));
    }
    let second = words.count().ok_or_else(|| missing(words.here()))?;
    let to = words.expect("the other entity")?;
    let label = statement.text();
    statement.end()?;
    let change = parser::change(&statement.options)?;
    let relation = Some(Relation { from: first, to: second });
    relate(builder, &from, &to, Edge { label, relation, change, ..Edge::new(from.1) })
}

fn relate(builder: &mut Builder, from: &Word, to: &Word, edge: Edge) -> Result<()> {
    let label = edge.label.filter(|label| !label.is_empty());
    builder.join(from, to, Edge { label, ..edge })
}

fn check_link(diagram: &Diagram, edge: &Edge) -> Result<()> {
    for end in [edge.from, edge.to] {
        if let Endpoint::Group(group) = end {
            let name = &diagram.groups[group].name;
            return Err(Diagnostic::at(edge.span, format!("`{name}` is a group, and only entities have relations"))
                .help("write the relation with one of its entities"));
        }
    }
    Ok(())
}
