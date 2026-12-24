//! Reads a `.trame` source into a [`Diagram`].
//!
//! The language is line oriented: one statement per line, opened by a keyword or by the name of the
//! element a link starts from.

use std::collections::HashMap;

use crate::architecture_delta;
use crate::aws::{self, Frame};
use crate::diagnostic::{Diagnostic, Result, Span, closest};
use crate::git_graph::{self, History};
use crate::icons;
use crate::model::*;
use crate::states;
use crate::swimlane;
use crate::timeline::calendar::{Date, Dates};

#[derive(Debug, Clone, PartialEq)]
pub enum Token {
    Word(String),
    Text(String),
    Arrow {
        dashed: bool,
        both_ways: bool,
    },
    /// `->>`, a message that waits for no answer.
    Send,
    /// `--`, between two entities.
    Relation,
    Count(Count),
    Comma,
    Open,
    Close,
}

type Spanned = (Token, Span);

const STATEMENTS: [&str; 12] =
    ["subtitle", "theme", "links", "highlight", "legend", "grid", "group", "section", "alt", "else", "opt", "loop"];
const FIELDS: [&str; 3] = ["title", "description", "icon"];

/// A close match for `changed`, which would say the opposite.
const UNCHANGED: &str = "unchanged";

/// How each link is written: symbol, dashed, both ways.
const ARROWS: [(&str, bool, bool); 4] =
    [("<..>", true, true), ("<->", false, true), ("..>", true, false), ("->", false, false)];
/// Mermaid draws `-->` as a solid line, so accepting it as a dashed one would mislead.
const REFUSED_ARROWS: [(&str, &str); 3] = [("<-->", "<..>"), ("-->", "..>"), ("<--", "..>")];

pub fn parse(source: &str) -> Result<Diagram> {
    let lines =
        source.lines().enumerate().map(|(index, line)| tokenize(line, index + 1)).collect::<Result<Vec<_>>>()?;
    Parser::new(lines)?.run()
}

fn tokenize(line: &str, number: usize) -> Result<Vec<Spanned>> {
    let chars: Vec<char> = line.chars().collect();
    let mut tokens = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let start = i;
        let rest = &chars[i..];
        // `1` is a count on its own, and the start of a word in `1st`.
        let count = Count::ALL.into_iter().find(|(symbol, _)| {
            let next = rest.get(symbol.len());
            starts_with(rest, symbol) && next.is_none_or(|c| c.is_whitespace())
        });
        if let Some((symbol, count)) = count {
            i += symbol.len();
            tokens.push((Token::Count(count), Span { line: number, column: start + 1, length: symbol.len() }));
            continue;
        }
        let token = match chars[i] {
            c if c.is_whitespace() => {
                i += 1;
                continue;
            }
            '#' => break,
            '[' => {
                let length = rest.iter().position(|&c| c == ']').map_or(1, |end| end + 1);
                let span = Span { line: number, column: start + 1, length };
                return Err(Diagnostic::at(span, "a name never holds a bracket")
                    .help("in a `states` diagram, `[*]` is written `start` or `end`"));
            }
            '{' => Token::Open,
            '}' => Token::Close,
            ',' => Token::Comma,
            '"' => {
                let mut text = String::new();
                i += 1;
                loop {
                    match chars.get(i) {
                        None => {
                            let span = Span { line: number, column: start + 1, length: i - start };
                            return Err(Diagnostic::at(span, "this text is never closed")
                                .help("end it with a double quote on the same line"));
                        }
                        Some('"') => break,
                        Some('\\') => {
                            let Some(&escaped @ ('"' | '\\')) = chars.get(i + 1) else {
                                let span = Span { line: number, column: i + 1, length: 1 };
                                return Err(Diagnostic::at(span, "this backslash escapes nothing")
                                    .help("write `\\\\` for a backslash and `\\\"` for a double quote"));
                            };
                            text.push(escaped);
                            i += 2;
                        }
                        Some(&c) => {
                            text.push(c);
                            i += 1;
                        }
                    }
                }
                Token::Text(text)
            }
            '-' | '<' | '.' => {
                if starts_with(rest, "->>") {
                    i += 2;
                    Token::Send
                } else if let Some((symbol, dashed, both_ways)) =
                    ARROWS.into_iter().find(|(s, ..)| starts_with(rest, s))
                {
                    i += symbol.len() - 1;
                    Token::Arrow { dashed, both_ways }
                } else if let Some((symbol, right)) = REFUSED_ARROWS.into_iter().find(|(s, _)| starts_with(rest, s)) {
                    let span = Span { line: number, column: start + 1, length: symbol.len() };
                    return Err(Diagnostic::at(span, format!("`{symbol}` is not a link"))
                        .help(format!("a link is written `->`, or `{right}` when it is dashed")));
                } else if starts_with(rest, "--") {
                    i += 1;
                    Token::Relation
                } else if chars[i] == '.' {
                    Token::Word(".".to_owned())
                } else {
                    let span = Span { line: number, column: start + 1, length: 1 };
                    let follows_a_date = matches!(tokens.last(), Some((Token::Word(word), _)) if word.starts_with(|c: char| c.is_ascii_digit()));
                    return Err(if follows_a_date {
                        Diagnostic::at(span, "this does not join two dates").help("write `2026-01 to 2026-03`")
                    } else {
                        Diagnostic::at(span, "this is not a link")
                            .help("links are written `->`, `..>` (dashed), `<->` or `<..>`")
                    });
                }
            }
            c if is_word(c) => {
                let length = rest
                    .iter()
                    .enumerate()
                    .take_while(|(k, c)| {
                        (is_word(**c) || is_time(rest, *k))
                            && !starts_with(&rest[*k..], "->")
                            && !starts_with(&rest[*k..], "-->")
                    })
                    .count();
                let length = length + parameters(&rest[length..]);
                i += length - 1;
                Token::Word(rest[..length].iter().collect())
            }
            c => {
                let span = Span { line: number, column: start + 1, length: 1 };
                let error = Diagnostic::at(span, format!("unexpected character `{c}`"));
                let is_link = tokens.iter().any(|(token, _)| matches!(token, Token::Arrow { .. }));
                return Err(if c == ':' && is_link {
                    error.help("a label follows the link between double quotes: `a -> b \"…\"`")
                } else if c == ':' {
                    error.help("a field and its value are separated by a space: `icon browser`")
                } else {
                    error
                });
            }
        };
        i += 1;
        tokens.push((token, Span { line: number, column: start + 1, length: i - start }));
    }
    Ok(tokens)
}

fn starts_with(chars: &[char], prefix: &str) -> bool {
    prefix.chars().enumerate().all(|(i, c)| chars.get(i) == Some(&c))
}

/// Length of what completes the name of a type: `(12, 2)` in `numeric(12, 2)`, `[]` in `text[]`.
fn parameters(chars: &[char]) -> usize {
    let close = match chars.first() {
        Some('(') => ')',
        Some('[') => ']',
        _ => return 0,
    };
    chars.iter().position(|&c| c == close).map_or(0, |end| end + 1)
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | '-' | '/')
}

/// Whether this is the colon of `14:30`.
fn is_time(chars: &[char], at: usize) -> bool {
    let is_digit = |at: usize| chars.get(at).is_some_and(char::is_ascii_digit);
    chars[at] == ':' && at > 0 && is_digit(at - 1) && is_digit(at + 1)
}

/// A link whose ends are still names.
struct PendingEdge {
    from: (String, Span),
    to: (String, Span),
    edge: Edge,
}

enum PendingStep {
    Message(Box<PendingEdge>),
    /// What needs no name to be looked up.
    Ready(Step),
}

type GridRow = Vec<(String, Span)>;

/// What an author can say about an element or a group, in any order.
#[derive(Default)]
struct Fields {
    title: Option<String>,
    description: Option<String>,
    icon: Option<(String, Span)>,
    change: Option<Change>,
}

struct Parser {
    /// The kind of the diagram, on its first line.
    header: Span,
    lines: std::vec::IntoIter<Vec<Spanned>>,
    diagram: Diagram,
    links: Option<LinkStyle>,
    highlight: Option<(String, Span)>,
    /// Where each legend entry was written, to point at the ones that explain nothing.
    legends: Vec<(&'static str, Span)>,
    names: HashMap<String, Endpoint>,
    pending: Vec<PendingStep>,
    grid: Option<(Vec<GridRow>, Span)>,
    open_groups: Vec<GroupId>,
    /// Fragments of a sequence, with whether their current case has a message.
    open_fragments: Vec<(Operator, Span, bool)>,
}

impl Parser {
    fn new(lines: Vec<Vec<Spanned>>) -> Result<Self> {
        let mut lines = lines.into_iter();
        let header = lines.find(|line| !line.is_empty()).unwrap_or_default();
        let mut header = Line::new(header);
        let kinds = || {
            let kinds: Vec<_> = DiagramKind::ALL.iter().map(|(name, _)| format!("`{name}`")).collect();
            kinds.join(", ")
        };
        let start = header.here();
        let kind = match header.word() {
            Some((word, span)) => DiagramKind::parse(&word).ok_or_else(|| {
                Diagnostic::at(span, format!("`{word}` is not a kind of diagram"))
                    .help(format!("the first line is a kind and a title. The kinds are {}", kinds()))
            })?,
            None => {
                return Err(Diagnostic::at(header.here(), "a diagram starts with its kind and its title")
                    .help(format!("for example `architecture \"Order processing\"`. The kinds are {}", kinds())));
            }
        };
        let title = header.expect_text("the title of the diagram")?;
        header.end()?;
        Ok(Self {
            header: start,
            lines,
            diagram: Diagram {
                kind,
                title,
                subtitle: None,
                theme: None,
                links: LinkStyle::default(),
                nodes: Vec::new(),
                groups: Vec::new(),
                steps: Vec::new(),
                sections: Vec::new(),
                legend: Legend::default(),
                grid: None,
                history: History::default(),
            },
            links: None,
            highlight: None,
            legends: Vec::new(),
            names: HashMap::new(),
            pending: Vec::new(),
            grid: None,
            open_groups: Vec::new(),
            open_fragments: Vec::new(),
        })
    }

    fn run(mut self) -> Result<Diagram> {
        while let Some(line) = self.lines.next() {
            if !line.is_empty() {
                self.statement(Line::new(line))?;
            }
        }
        if let Some(&group) = self.open_groups.last() {
            let (word, group) = (self.diagram.kind.group_word(), &self.diagram.groups[group]);
            return Err(Diagnostic::at(group.span, format!("the {word} `{}` is never closed", group.name))
                .help("add a `}` on its own line after its last element"));
        }
        if let Some((operator, span, _)) = self.open_fragments.last() {
            return Err(Diagnostic::at(*span, format!("this `{}` is never closed", operator.name()))
                .help("add a `}` on its own line after its last message"));
        }
        if self.diagram.kind == DiagramKind::GitGraph {
            self.diagram.history.close(self.highlight.take())?;
        }
        if self.diagram.kind == DiagramKind::States {
            self.settle_discs();
        }
        self.resolve_steps()?;
        self.resolve_highlight()?;
        self.resolve_grid()?;
        self.validate()?;
        Ok(self.diagram)
    }

    fn statement(&mut self, mut line: Line) -> Result<()> {
        if line.take(&Token::Close) {
            let span = line.previous();
            if let Some(Token::Word(word)) = line.peek()
                && self.change_named(word).is_some()
            {
                return Err(Diagnostic::at(line.here(), format!("`{word}` goes on the first line of the group"))
                    .help(format!("write `group platform {word} {{`")));
            }
            line.end()?;
            if !self.open_fragments.is_empty() {
                return self.close_fragment();
            }
            return match self.open_groups.pop() {
                Some(_) => Ok(()),
                None => Err(Diagnostic::at(
                    span,
                    format!("there is no open {} to close here", self.diagram.kind.group_word()),
                )),
            };
        }
        let Some((word, span)) = line.word() else {
            return Err(Diagnostic::at(line.here(), "a line starts with a keyword or with the name of an element"));
        };
        if self.diagram.kind == DiagramKind::GitGraph && !git_graph::SHARED.contains(&word.as_str()) {
            let mut history = std::mem::take(&mut self.diagram.history);
            history.read((&word, span), &mut line, |name, span| self.check_name(name, span))?;
            self.diagram.history = history;
            return line.end();
        }
        if matches!(line.peek(), Some(Token::Arrow { .. } | Token::Send | Token::Comma)) {
            return self.link((word, span), line);
        }
        if matches!(line.peek(), Some(Token::Count(_) | Token::Relation)) {
            return self.relation((word, span), line);
        }
        if let Some(role) = states::disc(self.diagram.kind, &word) {
            return Err(states::misplaced_disc(role, span));
        }
        if let Some(role) = Role::parse(&word) {
            return self.node(role, span, line);
        }
        if let Some(frame) = aws::frame_of(&word) {
            return self.group(Some(frame), line, span);
        }
        match word.as_str() {
            "subtitle" => set(&mut self.diagram.subtitle, line.expect_text("the subtitle")?, "subtitle", span)?,
            "theme" => {
                let theme = line.expect_word_or_text("`light`, `dark` or the path of a theme file in double quotes")?;
                set(&mut self.diagram.theme, theme, "theme", span)?;
            }
            "links" => {
                if self.diagram.kind == DiagramKind::Sequence {
                    return Err(Diagnostic::at(span, "the messages of a sequence are always straight"));
                }
                if self.diagram.kind == DiagramKind::Entities {
                    return Err(Diagnostic::at(span, "the relations between entities always have right angles"));
                }
                if self.diagram.kind == DiagramKind::Timeline {
                    return Err(no_link_in_a_timeline(span));
                }
                if self.diagram.kind == DiagramKind::Swimlane {
                    return Err(Diagnostic::at(span, "the links of a swimlane always have right angles")
                        .help("remove this line"));
                }
                let (style, at) = line.expect_word("`curved` or `orthogonal`")?;
                let style = match style.as_str() {
                    "curved" => LinkStyle::Curved,
                    "orthogonal" => LinkStyle::Orthogonal,
                    _ => {
                        return Err(Diagnostic::at(at, format!("links cannot be `{style}`"))
                            .help("use `curved` or `orthogonal`"));
                    }
                };
                set(&mut self.links, style, "links", span)?;
                self.diagram.links = style;
            }
            "highlight" => {
                if self.diagram.kind == DiagramKind::Aws {
                    return Err(Diagnostic::at(span, "an AWS diagram has no highlighted element")
                        .help("the colours of AWS already tell the services apart"));
                }
                let target = line.expect_word("the name of an element")?;
                set(&mut self.highlight, target, "highlight", span)?;
            }
            "legend" => {
                let (entry, at) = line.expect_word("`highlight` or `dashed`")?;
                let meaning = line.expect_text("what it means")?;
                let (name, slot) = match entry.as_str() {
                    "highlight" => ("highlight", &mut self.diagram.legend.highlight),
                    "dashed" => ("dashed", &mut self.diagram.legend.dashed),
                    _ if self.change_named(&entry).is_some() => {
                        return Err(Diagnostic::at(at, format!("the legend already explains `{entry}`"))
                            .help("remove this line: it is drawn as soon as something changes"));
                    }
                    _ => {
                        return Err(Diagnostic::at(at, format!("`{entry}` has no legend entry"))
                            .help("only `highlight` and `dashed` carry a meaning the reader cannot guess"));
                    }
                };
                set(slot, meaning, &format!("legend {name}"), span)?;
                self.legends.push((name, at));
            }
            "section" if self.diagram.kind == DiagramKind::Timeline => {
                let title = line.expect_text("the title of the section")?;
                self.close_section()?;
                self.diagram.sections.push(Section { title: Some(title), entries: Vec::new(), span });
            }
            "section" => {
                if self.diagram.kind != DiagramKind::Sequence {
                    return Err(Diagnostic::at(span, "sections only exist in a sequence diagram and in a timeline")
                        .help(format!("use `{}` to gather elements", self.diagram.kind.group_word())));
                }
                if let Some((operator, ..)) = self.open_fragments.last() {
                    return Err(Diagnostic::at(span, format!("a section cannot start inside `{}`", operator.name()))
                        .help("close the fragment with `}` first"));
                }
                let title = line.expect_text("the title of the section")?;
                self.pending.push(PendingStep::Ready(Step::Section(title)));
            }
            "alt" | "opt" | "loop" | "else" => return self.fragment(&word, line, span),
            "branch" | "commit" | "merge" => {
                return Err(Diagnostic::at(span, format!("`{word}` only exists in a git graph"))
                    .help("start the source with `git-graph`"));
            }
            "grid" => return self.read_grid(line, span),
            "group" | "lane" if self.diagram.kind == DiagramKind::Swimlane => {
                self.check_place(&word, "", span)?;
                return self.group(None, line, span);
            }
            "group" => return self.group(None, line, span),
            _ if self.change_named(&word).is_some() => {
                return Err(Diagnostic::at(span, format!("`{word}` does not start a line"))
                    .help(format!("write it last: `service api {word}`")));
            }
            "lane" => {
                return Err(Diagnostic::at(span, "lanes only exist in a swimlane")
                    .help("start the source with `swimlane`, or use `group`"));
            }
            _ => {
                let kind = self.diagram.kind;
                let roles = kind.roles().iter().map(|role| role.name());
                let frames = aws::FRAMES.iter().filter(|_| kind == DiagramKind::Aws).map(|frame| frame.keyword);
                let lane = (kind == DiagramKind::Swimlane).then_some("lane");
                let keywords = STATEMENTS.into_iter().chain(roles).chain(frames).chain(lane);
                let error = Diagnostic::at(span, format!("`{word}` is not a statement"));
                return Err(match closest(&word, keywords) {
                    Some(keyword) => error.help(format!("did you mean `{keyword}`?")),
                    None if kind == DiagramKind::Timeline => {
                        error.help("what happens is an `event`, what lasts is a `period`: `event launch 2026-03-15`")
                    }
                    None => error
                        .help(format!("elements are declared with their role: `{} {word}`", kind.roles()[0].name())),
                });
            }
        }
        line.end()
    }

    fn node(&mut self, role: Role, keyword: Span, mut line: Line) -> Result<()> {
        let kind = self.diagram.kind;
        if !kind.roles().contains(&role) {
            let roles: Vec<_> = kind.roles().iter().map(|role| format!("`{}`", role.name())).collect();
            let error = Diagnostic::at(keyword, format!("`{}` does not belong in `{}`", role.name(), kind.name()));
            return Err(match (kind, role) {
                (DiagramKind::Aws, Role::Store | Role::Queue) => {
                    error.help("write `service` and name what it is with an icon: `service orders icon aws/dynamodb`")
                }
                (_, Role::Period) => error.help("start the source with `timeline`"),
                (_, Role::Decision | Role::Event | Role::Step) => {
                    error.help(format!("start the source with `flowchart`, or use {}", roles.join(", ")))
                }
                _ => error.help(format!("its elements are {}", roles.join(", "))),
            });
        }
        let (name, span) = line.expect_word("the name of the element")?;
        if kind == DiagramKind::Timeline && name.starts_with(|c: char| c.is_ascii_digit()) {
            return Err(Diagnostic::at(span, "the name comes before the date").help(dated_example(role)));
        }
        self.check_name(&name, span)?;
        self.check_place(role.name(), &name, span)?;
        let dates = if kind == DiagramKind::Timeline { Some(self.dates(role, &mut line)?) } else { None };
        let allowed: &[&str] = if matches!(role, Role::Entity | Role::State) { &FIELDS[..2] } else { &FIELDS };
        let fields = self.fields(&mut line, allowed)?;
        let change = fields.change;
        // The shape of a store already says what it is, except in a sequence where nothing is drawn around it.
        let shape_is_enough = role == Role::Store && kind != DiagramKind::Sequence;
        let icon = match fields.icon {
            Some((icon, _)) if icon == "none" => None,
            Some((icon, span)) => {
                check_icon(&icon, span)?;
                Some(icon)
            }
            None if kind == DiagramKind::Aws => match role {
                Role::Person => Some("aws/user".to_owned()),
                Role::External => Some("aws/generic-application".to_owned()),
                _ => {
                    let error = Diagnostic::at(span, format!("`{name}` has no icon"));
                    return Err(error.help("name the AWS service: `icon aws/lambda`. `trame icons aws` lists them"));
                }
            },
            None => role.default_icon().filter(|_| !shape_is_enough).map(str::to_owned),
        };
        let role = if kind == DiagramKind::Aws { Role::Icon } else { role };
        self.declare(&name, span, Endpoint::Node(self.diagram.nodes.len()))?;
        let parent = self.open_groups.last().copied();
        let title = fields.title.unwrap_or_else(|| title_from(&name));
        let description = fields.description;
        if description.is_some() && role == Role::Entity && line.peek() == Some(&Token::Open) {
            return Err(Diagnostic::at(line.here(), format!("`{name}` has a description and fields"))
                .help("a table has no room for a description: keep one of them"));
        }
        if let Some(dates) = dates {
            line.end()?;
            if self.diagram.sections.is_empty() {
                self.diagram.sections.push(Section { title: None, entries: Vec::new(), span });
            }
            let section = self.diagram.sections.last_mut().expect("there is at least one");
            section.entries.push((self.diagram.nodes.len(), dates));
        }
        let fields =
            if line.peek() == Some(&Token::Open) { self.entity_fields(role, line, &name, span)? } else { Vec::new() };
        self.diagram.nodes.push(Node {
            name,
            role,
            title,
            description,
            icon,
            highlighted: false,
            change,
            fields,
            own_relation: None,
            loops: Vec::new(),
            parent,
            span,
        });
        Ok(())
    }

    /// `2026-02-12` for an event, `2026-01 to 2026-03` for a period.
    fn dates(&self, role: Role, line: &mut Line) -> Result<Dates> {
        let from =
            self.date(role, line, if role == Role::Event { "the date of the event" } else { "its first date" })?;
        let here = line.here();
        let is_range = matches!(line.peek(), Some(Token::Word(word)) if word == "to");
        if role == Role::Event {
            return if is_range {
                Err(Diagnostic::at(here, "an event has a single date").help("what lasts is a `period`"))
            } else {
                Ok(Dates { from, to: from })
            };
        }
        if !is_range {
            return Err(Diagnostic::at(here, "expected `to` and the end of the period")
                .help(format!("{}. What does not last is an `event`", dated_example(role))));
        }
        line.word();
        let here = line.here();
        let to = self.date(role, line, "its last date")?;
        if from.is_clock() != to.is_clock() {
            return Err(mixed_dates(here, to));
        }
        if to.end <= from.start {
            let is_instant = to.end == from.start && to.start == from.start;
            let message =
                if is_instant { "this period ends when it starts" } else { "this period ends before it starts" };
            let error = Diagnostic::at(here, message);
            return Err(if is_instant {
                error.help("what does not last is an `event`")
            } else if from.is_clock() {
                error.help("past midnight, write the day too: `2026-03-15T23:50 to 2026-03-16T00:20`")
            } else {
                error.help("write the first date, then the last one")
            });
        }
        Ok(Dates { from, to })
    }

    fn date(&self, role: Role, line: &mut Line, what: &str) -> Result<Date> {
        let expected = |error: Diagnostic| error.help(dated_example(role));
        let (word, span) = line.expect_word(what).map_err(expected)?;
        if FIELDS.contains(&word.as_str()) {
            return Err(expected(Diagnostic::at(span, format!("expected {what} before `{word}`"))));
        }
        let date = Date::parse(&word, span)?;
        let first = self.diagram.sections.iter().flat_map(|section| &section.entries).next();
        if first.is_some_and(|(_, dates)| dates.from.is_clock() != date.is_clock()) {
            return Err(mixed_dates(span, date));
        }
        if matches!(line.peek(), Some(Token::Word(word)) if word.contains(':')) {
            return Err(Diagnostic::at(line.here(), "a day and its time are written in one word")
                .help("join them with a `T`: `2026-03-15T14:30`"));
        }
        Ok(date)
    }

    fn close_section(&self) -> Result<()> {
        match self.diagram.sections.last() {
            Some(section) if section.entries.is_empty() => Err(Diagnostic::at(section.span, "this section is empty")
                .help("write its events and its periods on the lines that follow")),
            _ => Ok(()),
        }
    }

    /// Reads the fields of an entity, up to its `}`. A field that points to another entity is also a relation.
    fn entity_fields(&mut self, role: Role, mut line: Line, entity: &str, span: Span) -> Result<Vec<Field>> {
        if role != Role::Entity {
            return Err(Diagnostic::at(line.here(), format!("`{entity}` cannot hold anything"))
                .help("use `group` to gather elements"));
        }
        line.expect_open()?;
        line.end()?;
        let mut fields: Vec<Field> = Vec::new();
        let mut references = Vec::new();
        loop {
            let Some(line) = self.lines.next() else {
                return Err(Diagnostic::at(span, format!("the entity `{entity}` is never closed"))
                    .help("add a `}` on its own line after its last field"));
            };
            let mut line = Line::new(line);
            if line.take(&Token::Close) {
                line.end()?;
                break;
            }
            if line.peek().is_none() {
                continue;
            }
            let (name, at) = line.expect_word("the name of a field")?;
            if fields.iter().any(|field| field.name == name) {
                return Err(Diagnostic::at(at, format!("`{entity}` already has a field `{name}`")));
            }
            let mut field = Field { name, kind: line.text(), key: false, unique: false, null: false, foreign: false };
            while let Some((word, span)) = line.word() {
                match word.as_str() {
                    "key" => field.key = true,
                    "unique" => field.unique = true,
                    "null" => field.null = true,
                    _ if field.kind.is_none() && !(field.key || field.unique || field.null) => field.kind = Some(word),
                    _ => {
                        return Err(Diagnostic::at(span, format!("`{word}` says nothing about a field"))
                            .help("after its name and its type, a field can be `key`, `unique` or `null`"));
                    }
                }
            }
            if field.key && field.null {
                return Err(Diagnostic::at(at, "a key is never null").help("remove `key` or `null`"));
            }
            let here = line.here();
            if let Some((dashed, both_ways)) = line.arrow() {
                if dashed || both_ways {
                    return Err(Diagnostic::at(here, "a field points to an entity with `->`"));
                }
                let target = line.expect_word("the entity this field points to")?;
                field.foreign = true;
                references.push((fields.len(), target, line.text(), at));
            }
            line.end()?;
            fields.push(field);
        }
        let keys = fields.iter().filter(|field| field.key).count();
        for (index, target, label, span) in references {
            let field = &fields[index];
            let is_alone = field.unique || (field.key && keys == 1);
            let relation = Relation {
                from: if field.null { Count::ZeroOrOne } else { Count::One },
                to: if is_alone { Count::ZeroOrOne } else { Count::ZeroOrMany },
            };
            self.relate(target, (entity.to_owned(), span), relation, label);
        }
        Ok(fields)
    }

    /// `customer 1 -- * order "places"`.
    fn relation(&mut self, from: (String, Span), mut line: Line) -> Result<()> {
        const EXAMPLE: &str = "write how many on each side: `customer 1 -- * order`";
        if self.diagram.kind != DiagramKind::Entities {
            return Err(Diagnostic::at(line.here(), "this only exists between entities").help("write `a -> b`"));
        }
        let missing = |line: &Line| Diagnostic::at(line.here(), "expected `1`, `0..1`, `*` or `1..*`").help(EXAMPLE);
        let first = line.count().ok_or_else(|| missing(&line))?;
        if !line.take(&Token::Relation) {
            return Err(Diagnostic::at(line.here(), "expected `--`").help(EXAMPLE));
        }
        let second = line.count().ok_or_else(|| missing(&line))?;
        let to = line.expect_word("the other entity")?;
        let label = line.text();
        line.end()?;
        self.relate(from, to, Relation { from: first, to: second }, label);
        Ok(())
    }

    fn relate(&mut self, from: (String, Span), to: (String, Span), relation: Relation, label: Option<String>) {
        let edge = Edge {
            from: Endpoint::Node(0),
            to: Endpoint::Node(0),
            label: label.filter(|label| !label.is_empty()),
            dashed: false,
            both_ways: false,
            asynchronous: false,
            relation: Some(relation),
            change: None,
            span: from.1,
        };
        self.pending.push(PendingStep::Message(Box::new(PendingEdge { from, to, edge })));
    }

    fn group(&mut self, frame: Option<&'static Frame>, mut line: Line, keyword: Span) -> Result<()> {
        let kind = self.diagram.kind;
        if kind == DiagramKind::Sequence {
            return Err(Diagnostic::at(keyword, "a sequence diagram has no groups")
                .help("use `section \"Title\"` to separate the steps"));
        }
        if kind == DiagramKind::Timeline {
            return Err(Diagnostic::at(keyword, "a timeline has no groups")
                .help("write `section \"Title\"` above the entries it gathers"));
        }
        if let Some(frame) = frame.filter(|_| kind != DiagramKind::Aws) {
            return Err(Diagnostic::at(keyword, format!("`{}` only exists in an AWS diagram", frame.keyword))
                .help("start the source with `aws`, or use `group`"));
        }
        let is_lane = kind == DiagramKind::Swimlane;
        let word = kind.group_word();
        let example = |error: Diagnostic| error.help(format!("such as `{word} finance title \"Finance team\" {{`"));
        let (name, span) = line.expect_word(&format!("the name of the {word}")).map_err(example)?;
        self.check_name(&name, span)?;
        let fields = self.fields(&mut line, if is_lane { &["title", "icon"] } else { &["title"] })?;
        if let Some((icon, span)) = fields.icon.as_ref().filter(|(icon, _)| icon != "none") {
            check_icon(icon, *span)?;
        }
        line.expect_open().map_err(example)?;
        line.end()?;
        let id = self.diagram.groups.len();
        self.declare(&name, span, Endpoint::Group(id))?;
        let parent = self.open_groups.last().copied();
        let title = fields.title.unwrap_or_else(|| frame.map_or_else(|| title_from(&name), |f| f.title.to_owned()));
        let frame = frame.or((kind == DiagramKind::Aws).then_some(&aws::GENERIC));
        let icon = fields.icon.map(|(icon, _)| icon).filter(|icon| icon != "none");
        self.diagram.groups.push(Group { name, title, frame, icon, change: fields.change, parent, span });
        self.open_groups.push(id);
        Ok(())
    }

    /// Reads `title "…"`, `description "…"` and `icon …`, up to the end of the line or to a `{`.
    fn fields(&self, line: &mut Line, allowed: &[&str]) -> Result<Fields> {
        let mut fields = Fields::default();
        let example = allowed
            .iter()
            .filter(|field| **field != "icon")
            .map(|field| format!("`{field} \"…\"`"))
            .collect::<Vec<_>>()
            .join(" or ");
        loop {
            let here = line.here();
            if line.text().is_some() {
                return Err(Diagnostic::at(here, "this text has no name").help(format!("write {example}")));
            }
            let Some((field, span)) = line.word() else { break };
            match field.as_str() {
                "title" => set(&mut fields.title, line.expect_text("the title")?, "title", span)?,
                "description" if allowed.contains(&"description") => {
                    set(&mut fields.description, line.expect_text("the description")?, "description", span)?;
                }
                "icon" if allowed.contains(&"icon") => {
                    set(&mut fields.icon, line.expect_word("the name of an icon")?, "icon", span)?;
                }
                "highlight" => {
                    return Err(Diagnostic::at(span, "`highlight` is a statement of its own")
                        .help("write `highlight <name>` on its own line"));
                }
                _ if Change::parse(&field).is_some() => {
                    fields.change = self.change(&field, span, line)?;
                    break;
                }
                UNCHANGED if self.has_changes() => return Err(needless(span)),
                _ => {
                    let error = Diagnostic::at(span, format!("unknown field `{field}`"));
                    let changes = Change::ALL.iter().filter(|_| self.has_changes()).map(|(name, _)| *name);
                    return Err(match closest(&field, allowed.iter().copied().chain(changes)) {
                        Some(close) => error.help(format!("did you mean `{close}`?")),
                        None => error.help(format!("write {example}")),
                    });
                }
            }
        }
        if line.peek() != Some(&Token::Open) {
            line.end()?;
        }
        Ok(fields)
    }

    fn has_changes(&self) -> bool {
        self.diagram.kind == DiagramKind::ArchitectureDelta
    }

    /// The change that a word means in this kind of diagram.
    fn change_named(&self, word: &str) -> Option<Change> {
        Change::parse(word).filter(|_| self.has_changes())
    }

    /// Reads the `word` that says what happens to an element, a group or a link, at the end of its line.
    fn change(&self, word: &str, span: Span, line: &Line) -> Result<Option<Change>> {
        let Some(change) = Change::parse(word) else {
            if !self.has_changes() {
                return Err(unexpected(span));
            }
            if word == UNCHANGED {
                return Err(needless(span));
            }
            let error = Diagnostic::at(span, format!("`{word}` is not a change"));
            return Err(match closest(word, Change::ALL.iter().map(|(name, _)| *name)) {
                Some(close) => error.help(format!("did you mean `{close}`?")),
                None => error.help("end the line with `added`, `removed` or `changed`, or with nothing"),
            });
        };
        if !self.has_changes() {
            return Err(Diagnostic::at(span, format!("`{word}` only exists between two versions of an architecture"))
                .help("start the source with `architecture-delta`"));
        }
        match line.peek() {
            None | Some(Token::Open) => Ok(Some(change)),
            Some(Token::Word(other)) if Change::parse(other).is_some() => {
                Err(Diagnostic::at(line.here(), format!("this is already `{word}`")).help("keep one of them"))
            }
            Some(_) => Err(Diagnostic::at(span, format!("`{word}` comes last")).help("move it to the end of the line")),
        }
    }

    /// In a swimlane, every element is in a lane, and nothing but elements.
    fn check_place(&self, what: &str, name: &str, span: Span) -> Result<()> {
        if self.diagram.kind != DiagramKind::Swimlane {
            return Ok(());
        }
        let open = self.open_groups.last().map(|&lane| &self.diagram.groups[lane]);
        swimlane::check_place(what, name, open, span)
    }

    /// Names are lower case words joined by hyphens, different from the words of the language.
    fn check_name(&self, name: &str, span: Span) -> Result<()> {
        if let Some(role) = states::disc(self.diagram.kind, name) {
            return Err(states::reserved_name(role, span));
        }
        let is_reserved = STATEMENTS.contains(&name)
            || FIELDS.contains(&name)
            || Role::parse(name).is_some()
            || self.change_named(name).is_some()
            || (self.diagram.kind == DiagramKind::Aws && aws::frame_of(name).is_some())
            || (self.diagram.kind == DiagramKind::Swimlane && name == "lane");
        if is_reserved {
            return Err(Diagnostic::at(span, format!("`{name}` is a word of the language, not a name"))
                .help(format!("give a more precise name, such as `main-{name}`")));
        }
        let words_are_valid = name
            .split('-')
            .all(|word| !word.is_empty() && word.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit()));
        if words_are_valid && name.starts_with(|c: char| c.is_ascii_lowercase()) {
            return Ok(());
        }
        let error = Diagnostic::at(span, format!("`{name}` is not a valid name"));
        let suggestion = name.to_lowercase().replace(['_', '/'], "-");
        let is_usable = suggestion.is_ascii() && suggestion.starts_with(|c: char| c.is_ascii_lowercase());
        Err(if is_usable && suggestion != name && !suggestion.ends_with('-') {
            error.help(format!("names are lower case words joined by hyphens: `{suggestion}`"))
        } else {
            error.help("names are lower case words joined by hyphens, and start with a letter: `order-api`")
        })
    }

    fn declare(&mut self, name: &str, span: Span, endpoint: Endpoint) -> Result<()> {
        match self.names.insert(name.to_owned(), endpoint) {
            None => Ok(()),
            Some(_) => Err(Diagnostic::at(span, format!("`{name}` is declared twice"))
                .help("give each element and each group its own name")),
        }
    }

    fn link(&mut self, first: (String, Span), mut line: Line) -> Result<()> {
        if self.diagram.kind == DiagramKind::Entities {
            return Err(Diagnostic::at(line.here(), "entities are joined by relations")
                .help("write how many on each side: `customer 1 -- * order`"));
        }
        if self.diagram.kind == DiagramKind::Timeline {
            return Err(no_link_in_a_timeline(line.here()));
        }
        let sources = line.names_after(first)?;
        let is_sequence = self.diagram.kind == DiagramKind::Sequence;
        let here = line.here();
        let asynchronous = line.take(&Token::Send);
        if asynchronous && !is_sequence {
            return Err(Diagnostic::at(here, "`->>` only exists in a sequence").help("write `->`"));
        }
        let arrow = if asynchronous { Some((false, false)) } else { line.arrow() };
        let Some((dashed, both_ways)) = arrow else {
            return Err(Diagnostic::at(here, "expected a link").help("for example `a, b -> c`"));
        };
        if both_ways && is_sequence {
            return Err(Diagnostic::at(here, "a message goes one way")
                .help("write the call with `->`, then its reply with `..>`"));
        }
        if let Some((_, _, is_filled)) = self.open_fragments.last_mut() {
            *is_filled = true;
        }
        if self.diagram.kind == DiagramKind::States {
            states::check_arrow(dashed, both_ways, here)?;
        }
        let first = line.expect_word("the element the link points to")?;
        let targets = line.names_after(first)?;
        let label = line.text().filter(|label| !label.is_empty());
        if label.is_none()
            && matches!(line.peek(), Some(Token::Word(word)) if !self.has_changes() && Change::parse(word).is_none())
        {
            return Err(Diagnostic::at(line.here(), "a label is a text").help("write it between double quotes"));
        }
        let change = match line.word() {
            Some((word, span)) => self.change(&word, span, &line)?,
            None => None,
        };
        line.end()?;
        for from in &sources {
            for to in &targets {
                let edge = Edge {
                    from: Endpoint::Node(0),
                    to: Endpoint::Node(0),
                    label: label.clone(),
                    dashed,
                    both_ways,
                    asynchronous,
                    relation: None,
                    change,
                    span: from.1,
                };
                let pending = PendingEdge { from: self.disc(from)?, to: self.disc(to)?, edge };
                self.pending.push(PendingStep::Message(Box::new(pending)));
            }
        }
        Ok(())
    }

    /// `alt "paid" {`, `opt "…" {`, `loop "…" {`, and the `else "…"` that separates the cases of an `alt`.
    fn fragment(&mut self, keyword: &str, mut line: Line, span: Span) -> Result<()> {
        if self.diagram.kind != DiagramKind::Sequence {
            return Err(Diagnostic::at(span, format!("`{keyword}` only exists in a sequence diagram"))
                .help("use a `decision` in a `flowchart`"));
        }
        let here = line.here();
        let guard = line.text();
        if guard.as_ref().is_some_and(|guard| guard.starts_with('[')) {
            return Err(Diagnostic::at(here, "the brackets of a condition are drawn by the compiler")
                .help("write the condition alone: `alt \"paid\" {`"));
        }
        let Some(&(_, operator)) = Operator::ALL.iter().find(|(name, _)| *name == keyword) else {
            line.end()?;
            return match self.open_fragments.last_mut() {
                Some((Operator::Alt, _, is_filled)) if *is_filled => {
                    *is_filled = false;
                    self.pending.push(PendingStep::Ready(Step::Else(guard.unwrap_or_else(|| "else".to_owned()))));
                    Ok(())
                }
                Some((Operator::Alt, ..)) => Err(Diagnostic::at(span, "the case before this `else` has no message")),
                _ => Err(Diagnostic::at(span, "`else` separates the cases of an `alt`")
                    .help("write it on its own line, between `alt \"…\" {` and `}`")),
            };
        };
        let Some(guard) = guard else {
            return Err(Diagnostic::at(here, format!("expected the condition of the `{keyword}`"))
                .help(format!("for example `{keyword} \"the code is valid\" {{`")));
        };
        line.expect_open()?;
        line.end()?;
        self.open_fragments.push((operator, span, false));
        self.pending.push(PendingStep::Ready(Step::Open(operator, guard)));
        Ok(())
    }

    fn close_fragment(&mut self) -> Result<()> {
        let (operator, span, is_filled) = self.open_fragments.pop().expect("called with an open fragment");
        if !is_filled {
            return Err(Diagnostic::at(span, format!("the last case of this `{}` has no message", operator.name())));
        }
        if let Some((_, _, is_filled)) = self.open_fragments.last_mut() {
            *is_filled = true;
        }
        self.pending.push(PendingStep::Ready(Step::Close));
        Ok(())
    }

    /// The name of an end of a link, where `start` and `end` belong to the group they are written in.
    fn disc(&mut self, (word, span): &(String, Span)) -> Result<(String, Span)> {
        let Some(role) = states::disc(self.diagram.kind, word) else { return Ok((word.clone(), *span)) };
        let parent = self.open_groups.last().copied();
        let name = states::disc_name(&self.diagram, parent, word);
        if !self.names.contains_key(&name) {
            self.declare(&name, *span, Endpoint::Node(self.diagram.nodes.len()))?;
            self.diagram.nodes.push(states::disc_node(name.clone(), role, parent, *span));
        }
        Ok((name, *span))
    }

    /// Gives each transition its final disc, and puts the initial ones first.
    fn settle_discs(&mut self) {
        for node in self.diagram.nodes.clone().into_iter().filter(|node| node.role == Role::End) {
            let is_way = |step: &&mut PendingStep| matches!(step, PendingStep::Message(link) if link.to.0 == node.name);
            let mut ways: Vec<_> = self.pending.iter_mut().filter(is_way).collect();
            let count = ways.len();
            for (position, way) in ways.iter_mut().enumerate() {
                let PendingStep::Message(link) = way else { continue };
                link.to.0 = states::end_name(&node.name, position, count);
                if link.to.0 != node.name {
                    let name = link.to.0.clone();
                    self.diagram.nodes.push(states::disc_node(name, node.role, node.parent, link.to.1));
                }
            }
        }
        self.diagram.nodes.sort_by_key(states::reading_order);
        for (id, node) in self.diagram.nodes.iter().enumerate() {
            self.names.insert(node.name.clone(), Endpoint::Node(id));
        }
    }

    fn read_grid(&mut self, mut line: Line, span: Span) -> Result<()> {
        if self.diagram.kind == DiagramKind::Sequence {
            return Err(Diagnostic::at(span, "a sequence diagram has no grid")
                .help("participants appear in the order they are declared"));
        }
        if self.diagram.kind == DiagramKind::Timeline {
            return Err(Diagnostic::at(span, "a timeline has no grid").help("the dates decide where everything goes"));
        }
        line.expect_open()?;
        line.end()?;
        let mut rows = Vec::new();
        loop {
            let Some(row) = self.lines.next() else {
                return Err(Diagnostic::at(span, "the grid is never closed").help("add a `}` after its last row"));
            };
            let mut row = Line::new(row);
            if row.take(&Token::Close) {
                row.end()?;
                break;
            }
            let mut names = Vec::new();
            while let Some(name) = row.word() {
                names.push(name);
            }
            row.end()?;
            if !names.is_empty() {
                rows.push(names);
            }
        }
        self.grid = Some((rows, span));
        Ok(())
    }

    fn lookup(&self, (name, span): &(String, Span)) -> Result<Endpoint> {
        self.names.get(name).copied().ok_or_else(|| {
            let mut names: Vec<&str> = self.names.keys().map(String::as_str).collect();
            names.sort_unstable();
            let error = Diagnostic::at(*span, format!("`{name}` is not declared"));
            match closest(name, names) {
                Some(close) => error.help(format!("did you mean `{close}`?")),
                None => error.help(format!("declare it: `{} {name}`", self.diagram.kind.roles()[0].name())),
            }
        })
    }

    fn resolve_steps(&mut self) -> Result<()> {
        for step in std::mem::take(&mut self.pending) {
            let step = match step {
                PendingStep::Ready(step) => step,
                PendingStep::Message(pending) => {
                    let from = self.lookup(&pending.from)?;
                    let to = self.lookup(&pending.to)?;
                    for (end, (name, span)) in [(from, &pending.from), (to, &pending.to)] {
                        if pending.edge.relation.is_some() && matches!(end, Endpoint::Group(_)) {
                            return Err(Diagnostic::at(
                                *span,
                                format!("`{name}` is a group, and only entities have relations"),
                            )
                            .help("write the relation with one of its entities"));
                        }
                    }
                    if let (Endpoint::Node(node), Some(relation), true) = (from, pending.edge.relation, from == to) {
                        if pending.edge.label.is_some() {
                            return Err(Diagnostic::at(
                                pending.edge.span,
                                "a relation of an entity with itself has no label",
                            )
                            .help("name the field that holds it: `manager_id uuid -> employee`"));
                        }
                        self.diagram.nodes[node].own_relation.get_or_insert(relation);
                        continue;
                    }
                    let edge = Edge { from, to, ..pending.edge };
                    if let (Endpoint::Node(node), DiagramKind::States, true) = (from, self.diagram.kind, from == to) {
                        states::check_loop(&edge)?;
                        self.diagram.nodes[node].loops.push(edge);
                        continue;
                    }
                    Step::Message(edge)
                }
            };
            self.diagram.steps.push(step);
        }
        Ok(())
    }

    fn resolve_highlight(&mut self) -> Result<()> {
        let Some(target) = self.highlight.take() else { return Ok(()) };
        if states::disc(self.diagram.kind, &target.0).is_some() {
            return Err(Diagnostic::at(target.1, format!("`{}` cannot be highlighted", target.0))
                .help("highlight the one state the diagram is about"));
        }
        let Endpoint::Node(node) = self.lookup(&target)? else {
            let word = self.diagram.kind.group_word();
            return Err(Diagnostic::at(target.1, format!("`{}` is a {word}", target.0))
                .help("highlight the one element the diagram is about"));
        };
        self.diagram.nodes[node].highlighted = true;
        Ok(())
    }

    fn resolve_grid(&mut self) -> Result<()> {
        let Some((rows, span)) = self.grid.take() else { return Ok(()) };
        let width = rows.first().map_or(0, Vec::len);
        let mut cells: Vec<Option<Cells>> = vec![None; self.diagram.nodes.len()];
        for (y, row) in rows.iter().enumerate() {
            if row.len() != width {
                let last = row.last().map_or(span, |(_, span)| *span);
                return Err(Diagnostic::at(
                    last,
                    format!("this row has {} cells, the first one has {width}", row.len()),
                )
                .help("write `.` for an empty cell"));
            }
            for (x, name) in row.iter().enumerate().filter(|(_, (name, _))| name != ".") {
                let Endpoint::Node(node) = self.lookup(name)? else {
                    let word = self.diagram.kind.group_word();
                    return Err(Diagnostic::at(name.1, format!("`{}` is a {word}", name.0))
                        .help("place its elements instead, the frame follows them"));
                };
                let cell = Cells::single(x, y);
                cells[node] = Some(cells[node].map_or(cell, |known| known.union(cell)));
            }
        }
        let mut resolved = Vec::with_capacity(cells.len());
        for (node, cells) in self.diagram.nodes.iter().zip(cells) {
            let Some(cells) = cells else {
                return Err(Diagnostic::at(node.span, format!("`{}` has no cell in the grid", node.name))
                    .help("add its name to a row, or remove the grid to let the compiler compose"));
            };
            for (y, row) in rows.iter().enumerate().take(cells.bottom + 1).skip(cells.top) {
                for (name, span) in &row[cells.left..=cells.right] {
                    if *name != node.name {
                        return Err(Diagnostic::at(
                            *span,
                            format!("`{}` does not cover a rectangle in row {}", node.name, y + 1),
                        )
                        .help("repeat a name over adjacent cells to stretch the element"));
                    }
                }
            }
            resolved.push(cells);
        }
        self.diagram.grid = Some(resolved);
        if self.diagram.kind == DiagramKind::Swimlane {
            return swimlane::check_grid(&self.diagram, span);
        }
        self.validate_group_cells()
    }

    fn validate_group_cells(&self) -> Result<()> {
        let grid = self.diagram.grid.as_ref().expect("called with a grid");
        for (id, group) in self.diagram.groups.iter().enumerate() {
            let members = grid.iter().enumerate().filter(|(node, _)| self.diagram.group_contains(id, *node));
            let Some(area) = members.map(|(_, cells)| *cells).reduce(Cells::union) else { continue };
            for (node, cells) in grid.iter().enumerate() {
                if !self.diagram.group_contains(id, node) && cells.intersects(area) {
                    let name = &self.diagram.nodes[node].name;
                    return Err(Diagnostic::at(
                        group.span,
                        format!("`{name}` sits inside the frame of `{}` in the grid", group.name),
                    )
                    .help("keep the elements of a group in a block of cells of their own"));
                }
            }
        }
        Ok(())
    }

    fn validate(&self) -> Result<()> {
        let diagram = &self.diagram;
        if diagram.nodes.is_empty() && diagram.kind == DiagramKind::Timeline {
            return Err(Diagnostic::new("the timeline has no entry").help(dated_example(Role::Event)));
        }
        self.close_section()?;
        if diagram.nodes.is_empty() && diagram.kind != DiagramKind::GitGraph {
            return Err(Diagnostic::new("the diagram has no element")
                .help(format!("add one: `{} api`", diagram.kind.roles()[0].name())));
        }
        for (id, group) in diagram.groups.iter().enumerate() {
            if !(0..diagram.nodes.len()).any(|node| diagram.group_contains(id, node)) {
                let word = diagram.kind.group_word();
                return Err(Diagnostic::at(group.span, format!("the {word} `{}` is empty", group.name))
                    .help("add an element to it, or remove it"));
            }
        }
        for &(entry, span) in &self.legends {
            let is_used = match entry {
                "dashed" => diagram.edges().any(|edge| edge.dashed),
                _ => diagram.nodes.iter().any(|node| node.highlighted) || diagram.history.has_highlight(),
            };
            if !is_used {
                return Err(Diagnostic::at(
                    span,
                    format!("the legend explains `{entry}`, which the diagram never uses"),
                )
                .help("remove this line"));
            }
        }
        for edge in diagram.edges() {
            self.validate_edge(edge)?;
        }
        if self.has_changes() { architecture_delta::check(diagram, self.header) } else { Ok(()) }
    }

    fn validate_edge(&self, edge: &Edge) -> Result<()> {
        let diagram = &self.diagram;
        if diagram.kind == DiagramKind::States {
            states::check_transition(diagram, edge)?;
        }
        if diagram.kind == DiagramKind::Swimlane {
            swimlane::check_link(diagram, edge)?;
        }
        if edge.from == edge.to {
            return match diagram.kind {
                DiagramKind::Sequence => Ok(()),
                _ => Err(Diagnostic::at(edge.span, "this link joins an element to itself")
                    .help("say it in the description of the element, or use a sequence diagram")),
            };
        }
        let (group, other) = match (edge.from, edge.to) {
            (Endpoint::Group(group), other) | (other, Endpoint::Group(group)) => (group, other),
            _ => return Ok(()),
        };
        let nested = |inner: Option<GroupId>, outer: GroupId| diagram.ancestors(inner).any(|g| g == outer);
        let inside = match other {
            Endpoint::Node(node) => diagram.group_contains(group, node),
            Endpoint::Group(other) => nested(Some(other), group) || nested(Some(group), other),
        };
        if inside {
            return Err(Diagnostic::at(edge.span, "this link joins a group and something it contains")
                .help("link the elements themselves"));
        }
        Ok(())
    }
}

fn no_link_in_a_timeline(span: Span) -> Diagnostic {
    Diagnostic::at(span, "a timeline has no links").help("the order of the dates is enough, or use a `flowchart`")
}

fn dated_example(role: Role) -> &'static str {
    if role == Role::Period {
        "for example `period design 2026-01 to 2026-03`"
    } else {
        "for example `event launch 2026-03-15`"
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

/// Fills a setting that can only be given once.
pub fn set<T>(slot: &mut Option<T>, value: T, what: &str, span: Span) -> Result<()> {
    if slot.is_some() {
        return Err(Diagnostic::at(span, format!("`{what}` is given twice")).help("keep one of them"));
    }
    *slot = Some(value);
    Ok(())
}

fn needless(span: Span) -> Diagnostic {
    Diagnostic::at(span, format!("`{UNCHANGED}` is never written")).help("remove it: what has no change stays the same")
}

fn unexpected(span: Span) -> Diagnostic {
    Diagnostic::at(span, "nothing is expected here").help("write one statement per line")
}

/// Words that a title made from a name writes in capitals.
const ACRONYMS: [&str; 24] = [
    "ai", "api", "cdn", "ci", "crm", "csv", "db", "dns", "erp", "etl", "gps", "http", "id", "iot", "ip", "json", "jwt",
    "pdf", "sdk", "sku", "sql", "sso", "ui", "url",
];

/// `order-events` becomes `Order events`.
fn title_from(name: &str) -> String {
    let write = |(position, word): (usize, &str)| {
        if ACRONYMS.contains(&word) {
            return word.to_ascii_uppercase();
        }
        let first = word.chars().next().filter(|_| position == 0).map(|c| c.to_ascii_uppercase());
        first.into_iter().chain(word.chars().skip(usize::from(position == 0))).collect()
    };
    name.split('-').enumerate().map(write).collect::<Vec<_>>().join(" ")
}

fn check_icon(name: &str, span: Span) -> Result<()> {
    if icons::find(name).is_some() {
        return Ok(());
    }
    let error = Diagnostic::at(span, format!("unknown icon `{name}`"));
    let word = name.strip_prefix("aws/").unwrap_or(name);
    if !name.starts_with("aws/")
        && let Some(close) = closest(name, icons::line_names())
    {
        return Err(error.help(format!("did you mean `icon {close}`?")));
    }
    let matches = icons::aws_matches(word);
    let suggestions: Vec<_> = matches.iter().take(5).map(|name| format!("`aws/{name}`")).collect();
    Err(if !suggestions.is_empty() {
        error.help(format!("the AWS set has {}", suggestions.join(", ")))
    } else if let Some(close) = closest(word, icons::aws_names()) {
        error.help(format!("did you mean `icon aws/{close}`?"))
    } else {
        error.help("`trame icons` lists them, `trame icons aws` lists the ones of AWS")
    })
}

/// A cursor over the tokens of one line.
pub struct Line {
    tokens: Vec<Spanned>,
    position: usize,
}

impl Line {
    fn new(tokens: Vec<Spanned>) -> Self {
        Self { tokens, position: 0 }
    }

    pub fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.position).map(|(token, _)| token)
    }

    /// Span of the next token, or of the end of the line.
    pub fn here(&self) -> Span {
        self.tokens.get(self.position).map(|(_, span)| *span).unwrap_or_else(|| {
            let last = self.tokens.last().map_or(Span { line: 1, column: 1, length: 0 }, |(_, span)| *span);
            Span { column: last.column + last.length, length: 1, ..last }
        })
    }

    fn previous(&self) -> Span {
        self.tokens[self.position - 1].1
    }

    fn take(&mut self, token: &Token) -> bool {
        let found = self.peek() == Some(token);
        self.position += usize::from(found);
        found
    }

    pub fn word(&mut self) -> Option<(String, Span)> {
        let Some((Token::Word(word), span)) = self.tokens.get(self.position) else { return None };
        self.position += 1;
        Some((word.clone(), *span))
    }

    pub fn text(&mut self) -> Option<String> {
        let Some(Token::Text(text)) = self.peek().cloned() else { return None };
        self.position += 1;
        Some(text)
    }

    fn arrow(&mut self) -> Option<(bool, bool)> {
        let Some(&Token::Arrow { dashed, both_ways }) = self.peek() else { return None };
        self.position += 1;
        Some((dashed, both_ways))
    }

    pub fn count(&mut self) -> Option<Count> {
        let Some(&Token::Count(count)) = self.peek() else { return None };
        self.position += 1;
        Some(count)
    }

    fn names_after(&mut self, first: (String, Span)) -> Result<Vec<(String, Span)>> {
        let mut names = vec![first];
        while self.take(&Token::Comma) {
            names.push(self.expect_word("another element after the comma")?);
        }
        Ok(names)
    }

    pub fn expect_word(&mut self, what: &str) -> Result<(String, Span)> {
        let here = self.here();
        self.word().ok_or_else(|| Diagnostic::at(here, format!("expected {what}")))
    }

    pub fn expect_text(&mut self, what: &str) -> Result<String> {
        let here = self.here();
        self.text().ok_or_else(|| {
            Diagnostic::at(here, format!("expected {what}")).help("texts are written between double quotes")
        })
    }

    fn expect_word_or_text(&mut self, what: &str) -> Result<String> {
        match self.text() {
            Some(text) => Ok(text),
            None => self.expect_word(what).map(|(word, _)| word),
        }
    }

    fn expect_open(&mut self) -> Result<()> {
        let here = self.here();
        if self.take(&Token::Open) { Ok(()) } else { Err(Diagnostic::at(here, "expected `{`")) }
    }

    fn end(&self) -> Result<()> {
        match self.peek() {
            None => Ok(()),
            Some(_) => Err(unexpected(self.here())),
        }
    }
}
