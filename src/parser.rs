//! Builds a [`Diagram`] from the statements of a source, with the grammar of its kind.
//!
//! What is written here is true for every kind. What a kind adds or refuses is in its own module.

use std::collections::HashMap;

use crate::delta;
use crate::diagnostic::{Diagnostic, Result, Span, closest};
use crate::grammar::{self, Grammar, Icon, Keyword, Meaning, OwnLink};
use crate::graph::{Flow, Numbered};
use crate::icons;
use crate::kinds::{self, Kind};
use crate::model::*;
use crate::source::{self, Choice, Options, Statement, Token, Word};
use crate::words::Language;

/// The options of what changes between two versions.
pub const CHANGES: [Choice; 3] = [
    Choice::flag("added", "Only the new version has it"),
    Choice::flag("removed", "Only the old version has it"),
    Choice::flag("changed", "Both versions have it, and something about it is new"),
];

/// A link whose ends are still names.
struct PendingEdge {
    from: Word,
    to: Word,
    edge: Edge,
}

enum PendingStep {
    Message(Box<PendingEdge>),
    /// What needs no name to be looked up.
    Ready(Step),
}

type GridRow = Vec<Word>;

/// A phase whose elements are still names.
struct PendingPhase {
    title: String,
    names: Vec<Word>,
}

/// Where a statement stands among the sections of the source.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Place {
    BeforeSections,
    /// In a section, or in another block that cannot hold one.
    Inside,
    AfterSection,
}

pub struct Builder {
    /// The kind of the diagram, on its first line.
    pub header: Span,
    pub diagram: Diagram,
    pub grammar: &'static Grammar,
    names: HashMap<String, Endpoint>,
    /// The names that are options of other statements, whatever their place in the source.
    pub measures: Vec<String>,
    pending: Vec<PendingStep>,
    phases: Vec<PendingPhase>,
    /// Where `numbered` is written.
    numbered: Option<Span>,
    /// The elements in the order the links name them, which is the one of their numbers.
    linked: Vec<Word>,
    grid: Option<(Vec<GridRow>, Span)>,
    open_groups: Vec<GroupId>,
    /// The element whose block is being read.
    holder: Option<NodeId>,
    place: Place,
    /// Where the only highlight of the diagram is written.
    highlight: Option<Span>,
    /// Where each legend entry was written, to point at the ones that explain nothing.
    legends: Vec<(&'static str, Span)>,
}

pub fn parse(source: &str) -> Result<Diagram> {
    let mut statements = source::read(source)?.into_iter();
    let mut builder = Builder::new(statements.next())?;
    let measures = statements.as_slice().iter().filter_map(|statement| {
        let mut words = statement.words.clone();
        words.word().filter(|(word, _)| builder.grammar.measures() == Some(word))?;
        words.word().map(|(name, _)| name)
    });
    builder.measures = measures.collect();
    builder.read(statements)?;
    builder.finish()
}

impl Builder {
    fn new(header: Option<Statement>) -> Result<Self> {
        let nowhere = Span { line: 1, column: 1, length: 1 };
        let span = header.as_ref().map_or(nowhere, |header| header.span);
        let word = header.and_then(|mut header| Some((header.words.word()?.0, header)));
        let Some((word, mut header)) = word else {
            return Err(Diagnostic::at(span, "a diagram starts with its kind and its title")
                .help(format!("for example `architecture \"Order processing\"`. The kinds are {}", Kind::names())));
        };
        let kind = Kind::find(&word).map_err(|error| Diagnostic { span: Some(span), ..error })?;
        if header.words.peek().is_none() && header.block.is_some() {
            return Err(
                Diagnostic::at(span, "the diagram has no braces").help("write its statements on the lines that follow")
            );
        }
        let (title, _) = header.expect_text("the title of the diagram")?;
        header.end()?;
        let (grammar, options) = (&kind.grammar, &header.options);
        options.check(&format!("`{word}`"), grammar.options)?;
        let mut legends = Vec::new();
        let mut legend = |choice: Choice<'static>| {
            legends.extend(options.span(choice.name).map(|span| (choice.name, span)));
            options.text(choice.name)
        };
        let legend = Legend { highlight: legend(grammar::LEGEND_HIGHLIGHT), dashed: legend(grammar::LEGEND_DASHED) };
        let diagram = Diagram {
            kind,
            delta: options.has(grammar::DELTA.name),
            title,
            subtitle: options.text(grammar::SUBTITLE.name),
            theme: options.text(grammar::THEME.name),
            language: Language::of(options.text(grammar::LANGUAGE.name).as_deref()),
            unit: options.text(grammar::UNIT.name),
            start: options.value(grammar::START.name),
            links: match options.text(grammar::LINKS.name).as_deref() {
                Some("curved") => LinkStyle::Curved,
                _ => LinkStyle::Orthogonal,
            },
            flow: options.text(grammar::DIRECTION.name).map(|direction| match direction.as_str() {
                "right" => Flow::Rightward,
                _ => Flow::Downward,
            }),
            nodes: Vec::new(),
            groups: Vec::new(),
            steps: Vec::new(),
            sections: Vec::new(),
            phases: Vec::new(),
            legend,
            grid: None,
            history: Default::default(),
            quadrant: Default::default(),
            plan: Default::default(),
        };
        let numbered = options.span(grammar::NUMBERED.name);
        Ok(Self {
            header: span,
            diagram,
            grammar,
            names: HashMap::new(),
            measures: Vec::new(),
            pending: Vec::new(),
            phases: Vec::new(),
            numbered,
            linked: Vec::new(),
            grid: None,
            open_groups: Vec::new(),
            holder: None,
            place: Place::BeforeSections,
            highlight: None,
            legends,
        })
    }

    /// Reads the statements of the source, or of a block.
    pub fn read(&mut self, statements: impl IntoIterator<Item = Statement>) -> Result<()> {
        statements.into_iter().try_for_each(|statement| self.statement(statement))
    }

    fn statement(&mut self, mut statement: Statement) -> Result<()> {
        if statement.words.is_link() {
            let Some((read, options)) = self.grammar.link else { return Err(self.unknown_link(&statement)) };
            self.check_options(&statement.options, "a link", options)?;
            return read(self, statement);
        }
        let Some((word, span)) = statement.words.word() else {
            return Err(Diagnostic::at(span_of(&statement), "a statement starts with a word")
                .help(format!("such as `{} name \"Title\"`", self.first_element())));
        };
        let Some(keyword) = self.grammar.keyword(&word) else { return Err(self.unknown_word(&word, span)) };
        let choices = keyword.choices(self.measures.iter().map(String::as_str));
        self.check_options(&statement.options, &format!("`{word}`"), &choices).map_err(|error| {
            let Some(measure) = keyword.measures.filter(|_| self.measures.is_empty()) else { return error };
            error.help(format!("declare its {measure} first, such as `{measure} effort`"))
        })?;
        match keyword.meaning {
            Meaning::Element(role, icon) => {
                let block = if self.grammar.is_nested { statement.block.take() } else { None };
                let node = self.element(keyword.word, role, icon, &mut statement)?;
                statement.end()?;
                block.map_or(Ok(()), |block| self.held(node, block))
            }
            Meaning::Group(frame) => self.group(keyword, frame, statement),
            Meaning::Grid => self.read_grid(statement),
            Meaning::Own(read) => read(self, statement),
        }
    }

    pub fn check_options(&self, options: &Options, owner: &str, choices: &[Choice]) -> Result<()> {
        if self.diagram.delta {
            return options.check(owner, &[choices, &CHANGES].concat());
        }
        let change = Change::ALL.iter().find_map(|(name, _)| Some((name, options.span(name)?)));
        if let Some((name, span)) = change.filter(|_| self.grammar.options.contains(&grammar::DELTA)) {
            return Err(Diagnostic::at(span, format!("`{name}` only exists between two versions of a diagram"))
                .help(format!("add `delta` to its first line: `{} \"…\" [delta]`", self.diagram.kind.name)));
        }
        options.check(owner, choices)
    }

    fn unknown_link(&self, statement: &Statement) -> Diagnostic {
        let kind = self.diagram.kind.name;
        let error = Diagnostic::at(statement.span, format!("there are no links in `{kind}`"));
        self.hint("->").map_or(error.clone(), |hint| error.help(hint))
    }

    fn hint(&self, word: &str) -> Option<&'static str> {
        self.grammar.hints.iter().find(|(known, _)| *known == word).map(|(_, hint)| *hint)
    }

    /// Explains a word that opens no statement of this kind.
    fn unknown_word(&self, word: &str, span: Span) -> Diagnostic {
        let kind = self.diagram.kind.name;
        let error = Diagnostic::at(span, format!("`{word}` is not a statement of `{kind}`"));
        if let Some(hint) = self.hint(word) {
            return error.help(hint);
        }
        let known = grammar::synonym(word);
        let example = |role| if role == Role::Start { "start -> draft" } else { "paid -> end" };
        if let Some(role) = self.grammar.disc(word) {
            return Diagnostic::at(span, format!("`{word}` is only written in a link"))
                .help(format!("for example `{}`", example(role)));
        }
        if let Some(role) = known.and_then(|word| self.grammar.disc(word)) {
            return error.help(format!("it is only written in a link: `{}`", example(role)));
        }
        if let Some(statement) = known {
            if self.grammar.keyword(statement).is_some() {
                return error.help(format!("write `{statement}`"));
            }
            if let Some(hint) = self.hint(statement) {
                return error.help(hint);
            }
        }
        let mut others: Vec<_> = kinds::ALL.iter().filter(|kind| kind.grammar.keyword(word).is_some()).collect();
        let own: Vec<_> = self.grammar.elements().map(|word| format!("`{word}`")).collect();
        let own = own.join(", ");
        if !others.is_empty() {
            others.truncate(3);
            let others: Vec<_> = others.iter().map(|kind| format!("`{}`", kind.name)).collect();
            return error.help(format!("it belongs to {}. Here, use {own}", others.join(", ")));
        }
        if self.grammar.options.iter().any(|choice| choice.name == word) || word == "legend" {
            return error.help(format!("the options of the diagram go on its first line: `{kind} \"…\" [{word}: …]`"));
        }
        if word == "title" {
            return error.help(format!("the title goes on the first line: `{kind} \"…\"`"));
        }
        if word == grammar::HIGHLIGHT.name {
            return error.help("it is an option of the element: `[highlight]`");
        }
        match closest(word, self.grammar.keywords().map(|keyword| keyword.word)) {
            Some(keyword) => error.help(format!("did you mean `{keyword}`?")),
            None => error.help(format!("a statement starts with what it declares: {own}")),
        }
    }

    fn first_element(&self) -> &'static str {
        self.grammar.elements().next().unwrap_or("group")
    }

    /// Reads the name of an element, its text and its options, then adds it. The caller reads its block.
    pub fn element(&mut self, word: &str, role: Role, icon: Icon, statement: &mut Statement) -> Result<NodeId> {
        let (name, span) = statement.words.expect("the name of the element")?;
        self.check_name(&name, span)?;
        (self.grammar.check_place)(word, &name, self.open_group(), span)?;
        let icon = match icon {
            _ if statement.options.has("icon") => self::icon(&statement.options)?,
            Icon::None => None,
            Icon::Default(icon) => Some(icon.to_owned()),
            Icon::Required(help) => {
                return Err(Diagnostic::at(span, format!("`{name}` has no icon")).help(help));
            }
        };
        self.declare(&name, span, Endpoint::Node(self.diagram.nodes.len()))?;
        let title = statement.text().unwrap_or_else(|| self.title_from(&name));
        let node = Node {
            icon,
            description: statement.options.text("description"),
            highlighted: self.highlight(&statement.options)?,
            change: change(&statement.options)?,
            parent: self.open_groups.last().copied(),
            holder: self.holder,
            ..Node::new(name, role, title, span)
        };
        self.diagram.nodes.push(node);
        Ok(self.diagram.nodes.len() - 1)
    }

    /// Reads the elements that another one holds.
    fn held(&mut self, holder: NodeId, block: Vec<Statement>) -> Result<()> {
        if block.is_empty() {
            let Node { name, span, .. } = &self.diagram.nodes[holder];
            return Err(Diagnostic::at(*span, format!("`{name}` holds nothing between its braces"))
                .help("write an element there, or remove the braces"));
        }
        let around = self.holder.replace(holder);
        self.read(block)?;
        self.holder = around;
        Ok(())
    }

    /// Whether the statement is the one that the reader should see first.
    pub fn highlight(&mut self, options: &Options) -> Result<bool> {
        let Some(span) = options.span("highlight") else { return Ok(false) };
        if let Some(first) = self.highlight.replace(span) {
            return Err(Diagnostic::at(span, format!("line {} is already highlighted", first.line))
                .help("keep the one the diagram is about"));
        }
        Ok(true)
    }

    fn open_group(&self) -> Option<&Group> {
        self.open_groups.last().map(|&group| &self.diagram.groups[group])
    }

    fn group(&mut self, keyword: &Keyword, frame: Option<&'static Frame>, mut statement: Statement) -> Result<()> {
        let word = keyword.word;
        let example = |error: Diagnostic| error.help(format!("such as `{word} finance \"Finance team\" {{`"));
        let (name, span) = statement.words.expect(&format!("the name of the {word}")).map_err(example)?;
        self.check_name(&name, span)?;
        (self.grammar.check_place)(word, &name, self.open_group(), statement.span)?;
        let icon = icon(&statement.options)?;
        let title = statement.text();
        let end = statement.words.here();
        let block = statement.block.take();
        statement.end()?;
        let Some(block) = block.or_else(|| self.grammar.is_stacked.then(Vec::new)) else {
            return Err(example(Diagnostic::at(end, format!("expected `{{` and what the {word} holds"))));
        };
        let id = self.diagram.groups.len();
        self.declare(&name, span, Endpoint::Group(id))?;
        let highlighted = self.highlight(&statement.options)?;
        self.diagram.groups.push(Group {
            title: title.unwrap_or_else(|| {
                frame
                    .map(|frame| frame.title)
                    .filter(|title| !title.is_empty())
                    .map_or_else(|| self.title_from(&name), str::to_owned)
            }),
            name,
            frame,
            icon,
            description: statement.options.text("description"),
            highlighted,
            number: None,
            change: change(&statement.options)?,
            parent: self.open_groups.last().copied(),
            span,
        });
        self.open_groups.push(id);
        self.read(block)?;
        self.open_groups.pop();
        Ok(())
    }

    /// `section "Title" { … }`: `open` receives its title, then the statements it holds are read.
    pub fn section(&mut self, mut statement: Statement, open: impl FnOnce(&mut Self, String)) -> Result<()> {
        let span = statement.span;
        if self.place == Place::Inside {
            return Err(Diagnostic::at(span, "a section cannot start here").help("close the block around it first"));
        }
        let (title, at) = statement.expect_text("the title of the section")?;
        let block = statement.block.take();
        statement.end()?;
        match block {
            Some(block) if !block.is_empty() => {
                open(self, title);
                self.inside_block(|builder| builder.read(block))?;
                self.place = Place::AfterSection;
                Ok(())
            }
            Some(_) => {
                Err(Diagnostic::at(span, "this section is empty").help("write what it holds between its braces"))
            }
            None => Err(Diagnostic::at(at, "what a section holds goes between braces")
                .help(format!("write `section \"{title}\" {{`, then `}}` after its last line"))),
        }
    }

    /// Refuses what follows a section without being in one: the drawing would show it in the section.
    pub fn check_section(&self, span: Span) -> Result<()> {
        if self.place != Place::AfterSection {
            return Ok(());
        }
        Err(Diagnostic::at(span, "this comes after a section, and outside of it")
            .help("write it before the `}` of the section, or in a section of its own"))
    }

    /// Reads what no section can start in.
    pub fn inside_block(&mut self, read: impl FnOnce(&mut Self) -> Result<()>) -> Result<()> {
        let place = std::mem::replace(&mut self.place, Place::Inside);
        read(self)?;
        self.place = place;
        Ok(())
    }

    fn title_from(&self, name: &str) -> String {
        if self.grammar.has_identifiers { name.to_owned() } else { title_from(name) }
    }

    /// Names are lower case words joined by hyphens, unless they are those of a program.
    pub fn check_name(&self, name: &str, span: Span) -> Result<()> {
        if let Some(role) = self.grammar.disc(name) {
            let meaning = if role == Role::Start { "initial" } else { "final" };
            return Err(Diagnostic::at(span, format!("`{name}` is already the {meaning} state"))
                .help("use it in a transition without declaring it, or give this one another name"));
        }
        if self.grammar.has_identifiers {
            let is_valid = |c: char| c.is_alphanumeric() || c == '_';
            if name.starts_with(char::is_alphabetic) && name.chars().all(is_valid) {
                return Ok(());
            }
            return Err(Diagnostic::at(span, format!("`{name}` is not a valid name"))
                .help("names are made of letters, digits and `_`, and start with a letter: `OrderLine`"));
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
            error.help(format!(
                "names are lower case words joined by hyphens, and any text can follow: `{suggestion} \"{name}\"`"
            ))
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

    /// Adds a link, whose ends are looked up once everything is declared.
    pub fn join(&mut self, from: &Word, to: &Word, edge: Edge) -> Result<()> {
        let (from, to) = (self.end_of_link(from)?, self.end_of_link(to)?);
        self.pending.push(PendingStep::Message(Box::new(PendingEdge { from, to, edge })));
        Ok(())
    }

    /// Adds a row of a sequence that is not a message.
    pub fn step(&mut self, step: Step) {
        self.pending.push(PendingStep::Ready(step));
    }

    /// How many links the source has so far.
    pub fn link_count(&self) -> usize {
        self.pending.iter().filter(|step| matches!(step, PendingStep::Message(_))).count()
    }

    /// The name of an end of a link, where a disc belongs to the group it is written in.
    fn end_of_link(&mut self, (word, span): &Word) -> Result<Word> {
        let Some(role) = self.grammar.disc(word) else { return Ok((word.clone(), *span)) };
        // `start`, or `payment/start` inside a group: a name that no element can have.
        let name = self.open_group().map_or_else(|| word.clone(), |group| format!("{}/{word}", group.name));
        if !self.names.contains_key(&name) {
            self.declare(&name, *span, Endpoint::Node(self.diagram.nodes.len()))?;
            let parent = self.open_groups.last().copied();
            self.diagram.nodes.push(Node { parent, ..Node::new(name.clone(), role, String::new(), *span) });
        }
        Ok((name, *span))
    }

    /// The names that the links leading to an element are written with, for a kind that gives them another end.
    pub fn ends_of_links_to(&mut self, name: &str) -> Vec<&mut Word> {
        let links = self.pending.iter_mut().filter_map(|step| match step {
            PendingStep::Message(link) => Some(&mut link.to),
            PendingStep::Ready(_) => None,
        });
        links.filter(|(to, _)| to == name).collect()
    }

    /// Follows the elements after a kind has added or moved some of them.
    pub fn index_nodes(&mut self) {
        for (id, node) in self.diagram.nodes.iter().enumerate() {
            self.names.insert(node.name.clone(), Endpoint::Node(id));
        }
    }

    fn read_grid(&mut self, mut statement: Statement) -> Result<()> {
        let span = statement.span;
        let Some(block) = statement.block.take() else {
            return Err(Diagnostic::at(statement.words.here(), "expected `{` and the rows of the grid"));
        };
        statement.end()?;
        if self.grid.is_some() {
            return Err(Diagnostic::at(span, "the diagram already has a grid").help("keep one of them"));
        }
        let mut rows = Vec::new();
        for mut row in block {
            rows.push(std::iter::from_fn(|| row.words.word()).collect());
            row.end()?;
        }
        self.grid = Some((rows, span));
        Ok(())
    }

    fn finish(mut self) -> Result<Diagram> {
        (self.grammar.finish)(&mut self)?;
        self.resolve_steps()?;
        self.number()?;
        self.resolve_phases()?;
        self.resolve_grid()?;
        self.validate()?;
        Ok(self.diagram)
    }

    fn lookup(&self, (name, span): &Word) -> Result<Endpoint> {
        self.names.get(name).copied().ok_or_else(|| {
            let mut names: Vec<&str> = self.names.keys().map(String::as_str).collect();
            names.sort_unstable();
            let error = Diagnostic::at(*span, format!("`{name}` is not declared"));
            match closest(name, names) {
                Some(close) => error.help(format!("did you mean `{close}`?")),
                None => error.help(format!("declare it: `{} {name}`", self.first_element())),
            }
        })
    }

    fn resolve_steps(&mut self) -> Result<()> {
        for step in std::mem::take(&mut self.pending) {
            let pending = match step {
                PendingStep::Ready(step) => {
                    self.diagram.steps.push(step);
                    continue;
                }
                PendingStep::Message(pending) => pending,
            };
            let (from, to) = (self.lookup(&pending.from)?, self.lookup(&pending.to)?);
            let edge = Edge { from, to, ..pending.edge };
            match from {
                Endpoint::Node(node) if from == to && edge.relation.is_some() => {
                    if edge.label.is_some() {
                        let error = Diagnostic::at(edge.span, "a relation of an entity with itself has no label");
                        return Err(error.help("name the field that holds it: `manager_id uuid [ref: employee]`"));
                    }
                    self.diagram.nodes[node].own_relation.get_or_insert(edge);
                }
                Endpoint::Node(node) if from == to && self.grammar.own_link == OwnLink::Loop => {
                    if edge.label.is_none() {
                        let name = &pending.from.0;
                        let error = Diagnostic::at(edge.span, "a transition to itself says nothing without its event");
                        return Err(error.help(format!("name what triggers it: `{name} -> {name} \"add an item\"`")));
                    }
                    self.diagram.nodes[node].loops.push(edge);
                }
                _ => self.diagram.steps.push(Step::Message(edge)),
            }
        }
        Ok(())
    }

    /// Gives a number to each step or to each link. What a new version removes has none: the numbers are the ones of what
    /// stays, so that a page about the new version can use them.
    fn number(&mut self) -> Result<()> {
        let Some(span) = self.numbered else { return Ok(()) };
        let mut numbers = 1..;
        let is_kept = |change: Option<Change>| change != Some(Change::Removed);
        let counted = match self.diagram.kind.traits.numbered {
            Numbered::Links => {
                let links = self.diagram.steps.iter_mut().filter_map(|step| match step {
                    Step::Message(edge) if is_kept(edge.change) => Some(edge),
                    _ => None,
                });
                links.for_each(|edge| edge.number = numbers.next());
                "link"
            }
            Numbered::Steps => {
                let named = self.linked.iter().filter_map(|(name, _)| match self.names.get(name) {
                    Some(&Endpoint::Node(node)) => Some(node),
                    _ => None,
                });
                let order: Vec<NodeId> = named.chain(0..self.diagram.nodes.len()).collect();
                for node in order {
                    let node = &mut self.diagram.nodes[node];
                    if node.role == Role::Step && node.number.is_none() && is_kept(node.change) {
                        node.number = numbers.next();
                    }
                }
                "step"
            }
            Numbered::Groups => {
                let groups = self.diagram.groups.iter_mut().rev();
                let counted = groups.filter(|group| group.frame.is_none() && is_kept(group.change));
                counted.for_each(|group| group.number = numbers.next());
                self.grammar.group_word()
            }
        };
        if numbers.start == 1 {
            return Err(
                Diagnostic::at(span, format!("this diagram has no {counted} to number")).help("remove this option")
            );
        }
        Ok(())
    }

    fn resolve_phases(&mut self) -> Result<()> {
        for PendingPhase { title, names } in std::mem::take(&mut self.phases) {
            let mut nodes = Vec::with_capacity(names.len());
            for name in names {
                let Endpoint::Node(node) = self.lookup(&name)? else {
                    let word = self.grammar.group_word();
                    return Err(Diagnostic::at(name.1, format!("`{}` is a {word}", name.0))
                        .help("a phase holds the elements themselves, whatever their lane"));
                };
                let phases = self.diagram.phases.iter().map(|phase| (&phase.title, &phase.nodes));
                let holder = phases.chain([(&title, &nodes)]).find(|(_, nodes)| nodes.contains(&node));
                if let Some((title, _)) = holder {
                    return Err(Diagnostic::at(name.1, format!("`{}` is already in the phase \"{title}\"", name.0))
                        .help("keep it in one of them: a step is done once"));
                }
                nodes.push(node);
            }
            self.diagram.phases.push(Phase { title, nodes });
        }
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
                    let word = self.grammar.group_word();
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
        self.validate_group_cells()?;
        (self.grammar.check_grid)(&self.diagram, span)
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
        let needs_elements = !self.grammar.is_stacked;
        if needs_elements
            && diagram.nodes.is_empty()
            && self.grammar.keywords().any(|k| matches!(k.meaning, Meaning::Element(..)))
        {
            return Err(
                Diagnostic::new("the diagram has no element").help(format!("add one: `{} api`", self.first_element()))
            );
        }
        for (id, group) in diagram.groups.iter().enumerate() {
            if needs_elements && !(0..diagram.nodes.len()).any(|node| diagram.group_contains(id, node)) {
                let word = self.grammar.group_word();
                return Err(Diagnostic::at(group.span, format!("the {word} `{}` is empty", group.name))
                    .help("add an element to it, or remove it"));
            }
        }
        for &(entry, span) in &self.legends {
            let is_highlight = entry == grammar::LEGEND_HIGHLIGHT.name;
            let is_used = if is_highlight { self.highlight.is_some() } else { diagram.edges().any(|edge| edge.dashed) };
            if !is_used {
                let sign = if is_highlight { "a highlight" } else { "a dashed link" };
                return Err(Diagnostic::at(span, format!("the legend explains {sign}, which the diagram never uses"))
                    .help("remove this option"));
            }
        }
        for edge in diagram.edges() {
            self.validate_edge(edge)?;
        }
        (self.grammar.check)(diagram)?;
        if diagram.delta { delta::check(diagram, self.header) } else { Ok(()) }
    }

    fn validate_edge(&self, edge: &Edge) -> Result<()> {
        let diagram = &self.diagram;
        (self.grammar.check_link)(diagram, edge)?;
        if edge.from == edge.to {
            return match self.grammar.own_link {
                OwnLink::Refused => Err(Diagnostic::at(edge.span, "this link joins an element to itself")
                    .help("say it in the description of the element, or use a sequence diagram")),
                OwnLink::Kept | OwnLink::Loop => Ok(()),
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

/// `a, b -> c, d "Label"`: one link from each source to each target.
pub fn link(builder: &mut Builder, statement: Statement) -> Result<()> {
    let here = statement.words.here();
    links(builder, statement, |words| {
        if words.peek() == Some(&Token::Send) {
            return Err(Diagnostic::at(words.here(), "`->>` only exists in a sequence").help("write `->`"));
        }
        let at = words.here();
        let arrow = words.arrow();
        let (dashed, both_ways) =
            arrow.ok_or_else(|| Diagnostic::at(at, "expected a link").help("for example `a, b -> c`"))?;
        Ok(Edge { dashed, both_ways, ..Edge::new(here) })
    })
}

/// `phase "Title" { a b c }`: a part of the process, with the names of what it holds.
pub fn phase(builder: &mut Builder, mut statement: Statement) -> Result<()> {
    let span = statement.span;
    let (title, at) = statement.expect_text("the title of the phase")?;
    let example = format!("such as `phase \"{title}\" {{ check approve }}`");
    if let Some(change) = CHANGES.iter().find_map(|choice| statement.options.span(choice.name)) {
        return Err(Diagnostic::at(change, "a phase does not change by itself").help("say it on the steps it holds"));
    }
    if builder.open_group().is_some() {
        return Err(Diagnostic::at(span, "a phase goes across the lanes").help("write it outside of them"));
    }
    let block = statement.block.take();
    statement.end()?;
    let Some(block) = block else {
        return Err(Diagnostic::at(at, "expected `{` and what the phase holds").help(example));
    };
    let mut names = Vec::new();
    for mut row in block {
        names.extend(std::iter::from_fn(|| row.words.word()));
        if row.words.peek() == Some(&Token::Comma) {
            return Err(Diagnostic::at(row.words.here(), "a space is enough between two names").help(example));
        }
        row.end()?;
    }
    if names.is_empty() {
        return Err(Diagnostic::at(span, "this phase is empty").help(example));
    }
    builder.phases.push(PendingPhase { title, names });
    Ok(())
}

/// Reads links whose symbol is read by `symbol`.
pub fn links(
    builder: &mut Builder,
    mut statement: Statement,
    symbol: impl Fn(&mut source::Words) -> Result<Edge>,
) -> Result<()> {
    let sources = statement.words.names("the element the link starts from")?;
    let edge = symbol(&mut statement.words)?;
    let targets = statement.words.names("the element the link points to")?;
    let label = statement.text().filter(|label| !label.is_empty());
    let change = change(&statement.options)?;
    if matches!(statement.words.peek(), Some(Token::Word(_))) && label.is_none() {
        return Err(Diagnostic::at(statement.words.here(), "a label is a text").help("write it between double quotes"));
    }
    statement.end()?;
    if change != Some(Change::Removed) {
        builder.linked.extend(sources.iter().chain(&targets).cloned());
    }
    for from in &sources {
        for to in &targets {
            builder.join(from, to, Edge { label: label.clone(), change, span: from.1, ..edge.clone() })?;
        }
    }
    Ok(())
}

/// The icon that the author names. `none` removes the usual one.
pub fn icon(options: &Options) -> Result<Option<String>> {
    let Some((icon, span)) = options.value("icon").filter(|(icon, _)| icon != "none") else { return Ok(None) };
    check_icon(&icon, span)?;
    Ok(Some(icon))
}

/// What happens to an element, a group, a link or a field between two versions.
pub fn change(options: &Options) -> Result<Option<Change>> {
    let mut changes = Change::ALL.iter().filter_map(|(name, change)| Some((options.span(name)?, name, *change)));
    let (first, second) = (changes.next(), changes.next());
    if let (Some((_, name, _)), Some((span, ..))) = (first, second) {
        return Err(Diagnostic::at(span, format!("this is already `{name}`")).help("keep one of them"));
    }
    Ok(first.map(|(.., change)| change))
}

fn span_of(statement: &Statement) -> Span {
    if statement.words.peek().is_some() { statement.words.here() } else { statement.span }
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
        && let Some(close) = icons::synonym(name).or_else(|| closest(name, icons::line_names()))
    {
        return Err(error.help(format!("did you mean `icon: {close}`?")));
    }
    let matches = icons::aws_matches(word);
    let suggestions: Vec<_> = matches.iter().take(5).map(|name| format!("`aws/{name}`")).collect();
    Err(if !suggestions.is_empty() {
        error.help(format!("the AWS set has {}", suggestions.join(", ")))
    } else if let Some(close) = closest(word, icons::aws_names()).or_else(|| icons::aws_renamed(word)) {
        error.help(format!("did you mean `icon: aws/{close}`?"))
    } else {
        error.help("`d6s icons` lists them, `d6s icons aws` lists the ones of AWS")
    })
}
