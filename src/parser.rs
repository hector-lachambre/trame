//! Reads a `.trame` source into a [`Diagram`].
//!
//! The language is line oriented: one statement per line, opened by a keyword or by the name of the
//! element a link starts from.

use std::collections::HashMap;

use crate::aws::{self, Frame};
use crate::diagnostic::{Diagnostic, Result, Span, closest};
use crate::icons;
use crate::model::*;

#[derive(Debug, Clone, PartialEq)]
enum Token {
    Word(String),
    Text(String),
    Arrow { dashed: bool, both_ways: bool },
    Comma,
    Open,
    Close,
}

type Spanned = (Token, Span);

const STATEMENTS: [&str; 8] = ["subtitle", "theme", "links", "highlight", "legend", "grid", "group", "section"];
const FIELDS: [&str; 3] = ["title", "description", "icon"];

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
        let token = match chars[i] {
            c if c.is_whitespace() => {
                i += 1;
                continue;
            }
            '#' => break,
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
                if let Some((symbol, dashed, both_ways)) = ARROWS.into_iter().find(|(s, ..)| starts_with(rest, s)) {
                    i += symbol.len() - 1;
                    Token::Arrow { dashed, both_ways }
                } else if let Some((symbol, right)) = REFUSED_ARROWS.into_iter().find(|(s, _)| starts_with(rest, s)) {
                    let span = Span { line: number, column: start + 1, length: symbol.len() };
                    return Err(Diagnostic::at(span, format!("`{symbol}` is not a link"))
                        .help(format!("a dashed link is written `{right}`")));
                } else if chars[i] == '.' {
                    Token::Word(".".to_owned())
                } else {
                    let span = Span { line: number, column: start + 1, length: 1 };
                    return Err(Diagnostic::at(span, "this is not a link")
                        .help("links are written `->`, `..>` (dashed), `<->` or `<..>`"));
                }
            }
            c if is_word(c) => {
                let length = rest
                    .iter()
                    .enumerate()
                    .take_while(|(k, c)| {
                        is_word(**c) && !starts_with(&rest[*k..], "->") && !starts_with(&rest[*k..], "-->")
                    })
                    .count();
                i += length - 1;
                Token::Word(rest[..length].iter().collect())
            }
            c => {
                let span = Span { line: number, column: start + 1, length: 1 };
                let error = Diagnostic::at(span, format!("unexpected character `{c}`"));
                return Err(if c == ':' {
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

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | '-' | '/')
}

/// A link whose ends are still names.
struct PendingEdge {
    from: (String, Span),
    to: (String, Span),
    edge: Edge,
}

enum PendingStep {
    Message(Box<PendingEdge>),
    Section(String),
}

type GridRow = Vec<(String, Span)>;

/// What an author can say about an element or a group, in any order.
#[derive(Default)]
struct Fields {
    title: Option<String>,
    description: Option<String>,
    icon: Option<(String, Span)>,
}

struct Parser {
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
                legend: Legend::default(),
                grid: None,
            },
            links: None,
            highlight: None,
            legends: Vec::new(),
            names: HashMap::new(),
            pending: Vec::new(),
            grid: None,
            open_groups: Vec::new(),
        })
    }

    fn run(mut self) -> Result<Diagram> {
        while let Some(line) = self.lines.next() {
            if !line.is_empty() {
                self.statement(Line::new(line))?;
            }
        }
        if let Some(&group) = self.open_groups.last() {
            let group = &self.diagram.groups[group];
            return Err(Diagnostic::at(group.span, format!("the group `{}` is never closed", group.name))
                .help("add a `}` on its own line after its last element"));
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
            line.end()?;
            return match self.open_groups.pop() {
                Some(_) => Ok(()),
                None => Err(Diagnostic::at(span, "there is no open group to close here")),
            };
        }
        let Some((word, span)) = line.word() else {
            return Err(Diagnostic::at(line.here(), "a line starts with a keyword or with the name of an element"));
        };
        if matches!(line.peek(), Some(Token::Arrow { .. } | Token::Comma)) {
            return self.link((word, span), line);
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
                    _ => {
                        return Err(Diagnostic::at(at, format!("`{entry}` has no legend entry"))
                            .help("only `highlight` and `dashed` carry a meaning the reader cannot guess"));
                    }
                };
                set(slot, meaning, &format!("legend {name}"), span)?;
                self.legends.push((name, at));
            }
            "section" => {
                if self.diagram.kind != DiagramKind::Sequence {
                    return Err(Diagnostic::at(span, "sections only exist in a sequence diagram")
                        .help("use `group` to gather elements"));
                }
                let title = line.expect_text("the title of the section")?;
                self.pending.push(PendingStep::Section(title));
            }
            "grid" => return self.read_grid(line, span),
            "group" => return self.group(None, line, span),
            _ => {
                let kind = self.diagram.kind;
                let roles = kind.roles().iter().map(|role| role.name());
                let frames = aws::FRAMES.iter().filter(|_| kind == DiagramKind::Aws).map(|frame| frame.keyword);
                let keywords = STATEMENTS.into_iter().chain(roles).chain(frames);
                let error = Diagnostic::at(span, format!("`{word}` is not a statement"));
                return Err(match closest(&word, keywords) {
                    Some(keyword) => error.help(format!("did you mean `{keyword}`?")),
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
                (_, Role::Decision | Role::Event | Role::Step) => {
                    error.help(format!("start the source with `flowchart`, or use {}", roles.join(", ")))
                }
                _ => error.help(format!("its elements are {}", roles.join(", "))),
            });
        }
        let (name, span) = line.expect_word("the name of the element")?;
        self.check_name(&name, span)?;
        let fields = self.fields(&mut line, &FIELDS)?;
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
        self.diagram.nodes.push(Node { name, role, title, description, icon, highlighted: false, parent, span });
        Ok(())
    }

    fn group(&mut self, frame: Option<&'static Frame>, mut line: Line, keyword: Span) -> Result<()> {
        let kind = self.diagram.kind;
        if kind == DiagramKind::Sequence {
            return Err(Diagnostic::at(keyword, "a sequence diagram has no groups")
                .help("use `section \"Title\"` to separate the steps"));
        }
        if let Some(frame) = frame.filter(|_| kind != DiagramKind::Aws) {
            return Err(Diagnostic::at(keyword, format!("`{}` only exists in an AWS diagram", frame.keyword))
                .help("start the source with `aws`, or use `group`"));
        }
        let (name, span) = line.expect_word("the name of the group")?;
        self.check_name(&name, span)?;
        let fields = self.fields(&mut line, &["title"])?;
        line.expect_open()?;
        line.end()?;
        let id = self.diagram.groups.len();
        self.declare(&name, span, Endpoint::Group(id))?;
        let parent = self.open_groups.last().copied();
        let title = fields.title.unwrap_or_else(|| frame.map_or_else(|| title_from(&name), |f| f.title.to_owned()));
        let frame = frame.or((kind == DiagramKind::Aws).then_some(&aws::GENERIC));
        self.diagram.groups.push(Group { name, title, frame, parent, span });
        self.open_groups.push(id);
        Ok(())
    }

    /// Reads `title "…"`, `description "…"` and `icon …`, up to the end of the line or to a `{`.
    fn fields(&self, line: &mut Line, allowed: &[&str]) -> Result<Fields> {
        let mut fields = Fields::default();
        let example = allowed.iter().take(2).map(|field| format!("`{field} \"…\"`")).collect::<Vec<_>>().join(" or ");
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
                _ => {
                    let error = Diagnostic::at(span, format!("unknown field `{field}`"));
                    return Err(match closest(&field, allowed.iter().copied()) {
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

    /// Names are lower case words joined by hyphens, different from the words of the language.
    fn check_name(&self, name: &str, span: Span) -> Result<()> {
        let is_reserved = STATEMENTS.contains(&name)
            || FIELDS.contains(&name)
            || Role::parse(name).is_some()
            || (self.diagram.kind == DiagramKind::Aws && aws::frame_of(name).is_some());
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
        let sources = line.names_after(first)?;
        let Some((dashed, both_ways)) = line.arrow() else {
            return Err(Diagnostic::at(line.here(), "expected a link").help("for example `a, b -> c`"));
        };
        let first = line.expect_word("the element the link points to")?;
        let targets = line.names_after(first)?;
        let label = line.text().filter(|label| !label.is_empty());
        line.end()?;
        for from in &sources {
            for to in &targets {
                let edge = Edge {
                    from: Endpoint::Node(0),
                    to: Endpoint::Node(0),
                    label: label.clone(),
                    dashed,
                    both_ways,
                    span: from.1,
                };
                let pending = PendingEdge { from: from.clone(), to: to.clone(), edge };
                self.pending.push(PendingStep::Message(Box::new(pending)));
            }
        }
        Ok(())
    }

    fn read_grid(&mut self, mut line: Line, span: Span) -> Result<()> {
        if self.diagram.kind == DiagramKind::Sequence {
            return Err(Diagnostic::at(span, "a sequence diagram has no grid")
                .help("participants appear in the order they are declared"));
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
                PendingStep::Section(title) => Step::Section(title),
                PendingStep::Message(pending) => {
                    let from = self.lookup(&pending.from)?;
                    let to = self.lookup(&pending.to)?;
                    Step::Message(Edge { from, to, ..pending.edge })
                }
            };
            self.diagram.steps.push(step);
        }
        Ok(())
    }

    fn resolve_highlight(&mut self) -> Result<()> {
        let Some(target) = self.highlight.take() else { return Ok(()) };
        let Endpoint::Node(node) = self.lookup(&target)? else {
            return Err(Diagnostic::at(target.1, format!("`{}` is a group", target.0))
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
                    return Err(Diagnostic::at(name.1, format!("`{}` is a group", name.0))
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
        if diagram.nodes.is_empty() {
            return Err(Diagnostic::new("the diagram has no element")
                .help(format!("add one: `{} api`", diagram.kind.roles()[0].name())));
        }
        for (id, group) in diagram.groups.iter().enumerate() {
            if !(0..diagram.nodes.len()).any(|node| diagram.group_contains(id, node)) {
                return Err(Diagnostic::at(group.span, format!("the group `{}` is empty", group.name)));
            }
        }
        for &(entry, span) in &self.legends {
            let is_used = match entry {
                "dashed" => diagram.edges().any(|edge| edge.dashed),
                _ => diagram.nodes.iter().any(|node| node.highlighted),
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
        Ok(())
    }

    fn validate_edge(&self, edge: &Edge) -> Result<()> {
        let diagram = &self.diagram;
        if edge.from == edge.to {
            return match diagram.kind {
                DiagramKind::Sequence if edge.both_ways => {
                    Err(Diagnostic::at(edge.span, "a message to itself goes one way").help("write `->`"))
                }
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

/// Fills a setting that can only be given once.
fn set<T>(slot: &mut Option<T>, value: T, what: &str, span: Span) -> Result<()> {
    if slot.is_some() {
        return Err(Diagnostic::at(span, format!("`{what}` is given twice")).help("keep one of them"));
    }
    *slot = Some(value);
    Ok(())
}

/// `order-events` becomes `Order events`.
fn title_from(name: &str) -> String {
    let words = name.replace('-', " ");
    let first = words.chars().next().map(|c| c.to_ascii_uppercase());
    first.into_iter().chain(words.chars().skip(1)).collect()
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
struct Line {
    tokens: Vec<Spanned>,
    position: usize,
}

impl Line {
    fn new(tokens: Vec<Spanned>) -> Self {
        Self { tokens, position: 0 }
    }

    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.position).map(|(token, _)| token)
    }

    /// Span of the next token, or of the end of the line.
    fn here(&self) -> Span {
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

    fn word(&mut self) -> Option<(String, Span)> {
        let Some((Token::Word(word), span)) = self.tokens.get(self.position) else { return None };
        self.position += 1;
        Some((word.clone(), *span))
    }

    fn text(&mut self) -> Option<String> {
        let Some(Token::Text(text)) = self.peek().cloned() else { return None };
        self.position += 1;
        Some(text)
    }

    fn arrow(&mut self) -> Option<(bool, bool)> {
        let Some(&Token::Arrow { dashed, both_ways }) = self.peek() else { return None };
        self.position += 1;
        Some((dashed, both_ways))
    }

    fn names_after(&mut self, first: (String, Span)) -> Result<Vec<(String, Span)>> {
        let mut names = vec![first];
        while self.take(&Token::Comma) {
            names.push(self.expect_word("another element after the comma")?);
        }
        Ok(names)
    }

    fn expect_word(&mut self, what: &str) -> Result<(String, Span)> {
        let here = self.here();
        self.word().ok_or_else(|| Diagnostic::at(here, format!("expected {what}")))
    }

    fn expect_text(&mut self, what: &str) -> Result<String> {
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
            Some(_) => {
                Err(Diagnostic::at(self.here(), "nothing is expected here").help("write one statement per line"))
            }
        }
    }
}
