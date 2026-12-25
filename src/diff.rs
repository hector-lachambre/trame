//! What changes between two sources, written as a third one that uses the `delta` option.
//!
//! Elements, groups and fields are the same when they have the same name, and links when they join the same ends. The
//! merged source follows the new version: what is gone is written where it stood, among what is still there.

use std::collections::HashMap;

use crate::diagnostic::{Diagnostic, Result, Span};
use crate::grammar::{DELTA, DESCRIPTION, Grammar, HIGHLIGHT, LEGEND_DASHED, Meaning, Names, REF};
use crate::kinds;
use crate::model::{Change, Diagram};
use crate::parser;
use crate::source::{self, ELSE, SECTION, Statement, quoted};

/// How many words a text can have for both of its versions to be written.
const LONGEST_CHANGE: usize = 3;

/// One of the two sources, for a diagnostic to point at the right one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Version {
    Before,
    After,
}

/// Two versions in one source.
#[derive(Debug, Clone)]
pub struct Difference {
    pub source: String,
    /// What the drawing cannot show, in the first version.
    pub warnings: Vec<Diagnostic>,
}

/// Merges two versions of a diagram. Nothing when a reader would see no difference.
pub fn diff(before: &str, after: &str) -> std::result::Result<Option<Difference>, (Version, Diagnostic)> {
    let before = Source::read(before).map_err(|error| (Version::Before, error))?;
    let after = Source::read(after).map_err(|error| (Version::After, error))?;
    after.check_against(&before).map_err(|error| (Version::After, error))?;
    Merge::new(&before, &after).write().map_err(|error| (Version::After, error))
}

struct Source {
    header: Statement,
    statements: Vec<Statement>,
    diagram: Diagram,
    declarations: HashMap<String, Declaration>,
    links: Vec<Link>,
}

/// An element or a group. Its parent is the group or the element that holds it.
struct Declaration {
    word: String,
    title: String,
    icon: Option<String>,
    is_group: bool,
    parent: Option<String>,
    statement: Statement,
}

/// A link between two elements: `a, b -> c` makes two of them.
struct Link {
    from: String,
    to: String,
    symbol: String,
    label: Option<String>,
    /// The group it is written in, when one of its ends is a disc: each group has its own.
    group: Option<String>,
    span: Span,
}

impl Link {
    fn joins_the_same(&self, other: &Link) -> bool {
        let ends = |link: &Link| (link.from.clone(), link.to.clone(), link.symbol.clone(), link.group.clone());
        ends(self) == ends(other)
    }

    fn is_same(&self, other: &Link) -> bool {
        self.joins_the_same(other) && self.label == other.label
    }

    fn line(&self, label: Option<String>, change: Option<Change>) -> Line {
        let words = format!("{} {} {}", self.from, self.symbol, self.to);
        let link = (change == Some(Change::Removed)).then_some(self.span);
        Line { words, text: label, change, link, ..Line::default() }
    }
}

impl Source {
    fn read(text: &str) -> Result<Self> {
        let diagram = parser::parse(text)?;
        let mut statements = source::read(text)?;
        let header = statements.remove(0);
        let name = diagram.kind.name;
        if !diagram.kind.grammar.options.contains(&DELTA) {
            let with_delta = kinds::ALL.iter().filter(|kind| kind.grammar.options.contains(&DELTA));
            let others: Vec<_> = with_delta.map(|kind| format!("`{}`", kind.name)).collect();
            let message = format!("`{name}` has no `delta`, so nothing can show what changes");
            return Err(
                Diagnostic::at(header.span, message).help(format!("these kinds have it: {}", others.join(", ")))
            );
        }
        if diagram.delta {
            let span = header.options.span(DELTA.name).unwrap_or(header.span);
            return Err(Diagnostic::at(span, "this source already shows two versions")
                .help("compare the sources of the versions themselves, or compile this one with `trame build`"));
        }
        let mut source =
            Self { header, statements: Vec::new(), diagram, declarations: HashMap::new(), links: Vec::new() };
        source.index(&statements, None);
        source.statements = statements;
        Ok(source)
    }

    fn grammar(&self) -> &'static Grammar {
        &self.diagram.kind.grammar
    }

    fn index(&mut self, statements: &[Statement], group: Option<&str>) {
        for statement in statements {
            if statement.words.is_link() {
                self.links.extend(links(statement, group, self.grammar()));
                continue;
            }
            let Some((word, name)) = declared(statement) else {
                // A fragment or a section, whose messages are read in order. A grid declares nothing.
                if self.grammar().is_ordered {
                    held(statement).for_each(|statement| self.index(std::slice::from_ref(statement), group));
                }
                continue;
            };
            let keyword = self.grammar().keyword(&word);
            let is_group = keyword.is_some_and(|keyword| matches!(keyword.meaning, Meaning::Group(_)));
            if let Some(block) = statement.block.as_ref().filter(|_| is_group || self.grammar().is_nested) {
                self.index(block, Some(&name));
            }
            let node = self.diagram.nodes.iter().find(|node| node.name == name);
            let drawn = self.diagram.groups.iter().find(|group| group.name == name);
            let title = node.map(|node| &node.title).or(drawn.map(|group| &group.title)).cloned().unwrap_or_default();
            let icon = node.and_then(|node| node.icon.clone());
            let (parent, statement) = (group.map(str::to_owned), statement.clone());
            self.declarations.insert(name, Declaration { word, title, icon, is_group, parent, statement });
        }
    }

    fn check_against(&self, before: &Source) -> Result<()> {
        let (old, new) = (before.diagram.kind.name, self.diagram.kind.name);
        if old != new {
            return Err(Diagnostic::at(self.header.span, format!("this is `{new}`, and the first version is `{old}`"))
                .help("only two versions of the same kind of diagram can be compared"));
        }
        let mut names: Vec<_> = self.declarations.iter().collect();
        names.sort_by_key(|(_, declaration)| declaration.statement.span.line);
        for (name, declaration) in names {
            if before.declarations.get(name).is_some_and(|old| old.is_group != declaration.is_group) {
                let (old, new) =
                    if declaration.is_group { ("an element", "a group") } else { ("a group", "an element") };
                return Err(Diagnostic::at(
                    declaration.statement.span,
                    format!("`{name}` was {old}, and is now {new}"),
                )
                .help("they are two different things: give the new one a name of its own"));
            }
        }
        Ok(())
    }
}

/// The word and the name of a statement that declares something, unlike `section "Title" {`.
fn declared(statement: &Statement) -> Option<(String, String)> {
    let mut words = statement.words.clone();
    Some((words.word()?.0, words.word()?.0))
}

fn links(statement: &Statement, group: Option<&str>, grammar: &Grammar) -> Vec<Link> {
    let mut words = statement.words.clone();
    let from = words.names("").unwrap_or_default();
    let symbol = words.symbol();
    let to = words.names("").unwrap_or_default();
    let label = statement.text.as_ref().map(|(label, _)| label.clone()).filter(|label| !label.is_empty());
    let link = |from: &str, to: &str| Link {
        from: from.to_owned(),
        to: to.to_owned(),
        symbol: symbol.clone(),
        label: label.clone(),
        group: group.filter(|_| [from, to].iter().any(|end| grammar.disc(end).is_some())).map(str::to_owned),
        span: statement.span,
    };
    from.iter().flat_map(|(from, _)| to.iter().map(|(to, _)| link(from, to))).collect()
}

/// A statement of the merged source.
#[derive(Default)]
struct Line {
    words: String,
    text: Option<String>,
    options: Vec<String>,
    change: Option<Change>,
    block: Option<Vec<Line>>,
    /// The `else` that follow the block.
    others: Vec<Line>,
    /// Where a removed link was written.
    link: Option<Span>,
}

/// What a line of the merged source says about the versions.
struct Written {
    text: String,
    changes: bool,
    link: Option<Span>,
}

impl Line {
    fn write(self, depth: usize, out: &mut Vec<Written>) {
        let mut text = "  ".repeat(depth) + &self.words;
        text += &self.text.map(|text| format!(" {}", quoted(&text))).unwrap_or_default();
        let options: Vec<String> =
            self.change.map(|change| change.name().to_owned()).into_iter().chain(self.options).collect();
        if !options.is_empty() {
            text += &format!(" [{}]", options.join(", "));
        }
        let is_open = self.block.is_some();
        text += if is_open { " {" } else { "" };
        out.push(Written { text, changes: self.change.is_some(), link: self.link });
        if let Some(block) = self.block {
            block.into_iter().for_each(|line| line.write(depth + 1, out));
            let close = |text: String| Written { text, changes: false, link: None };
            for other in self.others {
                let guard = other.text.map(|text| format!(" {}", quoted(&text))).unwrap_or_default();
                out.push(close(format!("{}}} {ELSE}{guard} {{", "  ".repeat(depth))));
                other.block.into_iter().flatten().for_each(|line| line.write(depth + 1, out));
            }
            out.push(close("  ".repeat(depth) + "}"));
        }
    }

    fn holds_an_element(&self) -> bool {
        // A link has its span, and a group its block.
        self.link.is_none() && self.block.as_ref().is_none_or(|block| block.iter().any(Line::holds_an_element))
    }
}

/// What a block of a graph holds: a declaration, or one link out of all those of the source.
#[derive(PartialEq)]
enum Item {
    Declaration(String),
    Link(usize),
}

struct Merge<'a> {
    before: &'a Source,
    after: &'a Source,
    /// The same link in the new version.
    links: Vec<Option<usize>>,
    /// The groups of both versions that stand elsewhere, in a kind where their order says something.
    displaced: Vec<String>,
}

impl<'a> Merge<'a> {
    fn new(before: &'a Source, after: &'a Source) -> Self {
        let find = |link: &Link| after.links.iter().position(|other| other.is_same(link));
        let mut links: Vec<Option<usize>> = before.links.iter().map(find).collect();
        // Between the same ends, another label is a change of the same link.
        for (old, link) in before.links.iter().enumerate() {
            if links[old].is_none() {
                let same = |&new: &usize| !links.contains(&Some(new)) && after.links[new].joins_the_same(link);
                links[old] = (0..after.links.len()).find(same);
            }
        }
        Self { before, after, links, displaced: displaced(before, after) }
    }

    fn write(self) -> Result<Option<Difference>> {
        let (before, after) = (&self.before.statements, &self.after.statements);
        let mut lines = Vec::new();
        self.header().write(0, &mut lines);
        lines.push(Written { text: String::new(), changes: false, link: None });
        let body = if self.after.grammar().is_ordered {
            let mut body = self.block(&participants(before), &participants(after));
            body.extend(self.flow(before, after));
            body
        } else {
            let mut body = self.block(before, after);
            body.extend(self.phases(before, after));
            body
        };
        let mut follows_a_block = false;
        for line in body {
            if follows_a_block || line.block.is_some() && lines.len() > 2 {
                lines.push(Written { text: String::new(), changes: false, link: None });
            }
            follows_a_block = line.block.is_some();
            line.write(0, &mut lines);
        }

        // Nothing marks an element whose group went away around it.
        let unseen = |drawn: &Diagram| {
            let is_drawn = |name: &str| drawn.groups.iter().any(|group| group.name == name);
            let gone = self.before.diagram.groups.iter().filter(move |group| !is_drawn(&group.name));
            let message = "this group is gone, and the drawing cannot show it: what it held is still there";
            gone.map(|group| Diagnostic::at(group.span, message).warning()).collect::<Vec<_>>()
        };
        let mut warnings = Vec::new();
        while lines.iter().any(|line| line.changes) {
            let source = lines.iter().map(|line| line.text.as_str()).collect::<Vec<_>>().join("\n") + "\n";
            let error = match parser::parse(&source) {
                Ok(drawn) => {
                    warnings.extend(unseen(&drawn));
                    return Ok(Some(Difference { source, warnings }));
                }
                Err(error) => error,
            };
            // A link of the old version may be impossible in the new arrangement, such as one from a group to an element
            // that has joined it since.
            let at = error.span.map(|span| span.line - 1).filter(|&line| lines[line].link.is_some());
            let Some((line, link)) = at.and_then(|line| Some((line, lines[line].link?))) else {
                return Err(Diagnostic::new(format!("these versions do not fit in one drawing: {}", error.message))
                    .help("write the difference by hand, with `delta`"));
            };
            lines.remove(line);
            let message = format!("this link is gone, and the drawing cannot show it: {}", error.message);
            warnings.push(Diagnostic::at(link, message).warning());
        }
        warnings.extend(unseen(&self.after.diagram));
        if warnings.is_empty() {
            return Ok(None);
        }
        Err(Diagnostic::new("the only thing that changes is a group that went away around its elements")
            .help("the drawing marks elements and links: compare two versions where one of them changes"))
    }

    /// The first line of the new version, with the legend of the dashed links when only the old one has them.
    fn header(&self) -> Line {
        let header = &self.after.header;
        let own = |name: &str| header.options.has(name);
        let legend = self.before.header.options.sources().filter(|(name, _)| *name == LEGEND_DASHED.name && !own(name));
        Line {
            words: self.after.diagram.kind.name.to_owned(),
            text: Some(self.after.diagram.title.clone()),
            options: std::iter::once(DELTA.name.to_owned())
                .chain(header.options.sources().chain(legend).map(|(_, option)| option))
                .collect(),
            ..Line::default()
        }
    }

    /// Merges two blocks of a graph, whose order only decides how the drawing is composed.
    fn block(&self, before: &[Statement], after: &[Statement]) -> Vec<Line> {
        let new = items(self.after, after);
        let old = items(self.before, before).into_iter().map(|item| match self.kept(&item) {
            // What has moved to another block is written there.
            Some(kept) => (new.iter().position(|item| *item == kept), Vec::new()),
            None => (None, self.removed(&item)),
        });
        let lines = new.iter().map(|item| match item {
            Item::Declaration(name) => self.declaration(name),
            Item::Link(link) => self.link(*link),
        });
        weave(old, lines)
    }

    /// The phases of the new version, with what each one has lost. They only name what the elements already show, so they
    /// are not a change by themselves.
    fn phases(&self, before: &'a [Statement], after: &'a [Statement]) -> Vec<Line> {
        let phases = |source: &Source, statements: &'a [Statement]| -> Vec<&'a Statement> {
            let is_phase = |statement: &&Statement| {
                let keyword = keyword(statement).and_then(|word| source.grammar().keyword(&word));
                keyword
                    .is_some_and(|keyword| keyword.names == Names::Lists && !matches!(keyword.meaning, Meaning::Grid))
            };
            statements.iter().filter(is_phase).collect()
        };
        let old = phases(self.before, before);
        let phase = |new: &Statement| {
            let same = old.iter().filter(|old| text(old) == text(new));
            let lost = same.flat_map(|old| names(old)).filter(|name| !self.after.declarations.contains_key(name));
            let held =
                Line { words: names(new).into_iter().chain(lost).collect::<Vec<_>>().join(" "), ..Line::default() };
            Line {
                words: keyword(new).unwrap_or_default(),
                text: text(new).map(str::to_owned),
                block: Some(vec![held]),
                ..Line::default()
            }
        };
        phases(self.after, after).into_iter().map(phase).collect()
    }

    /// The same thing in the new version.
    fn kept(&self, item: &Item) -> Option<Item> {
        match item {
            Item::Declaration(name) => {
                self.after.declarations.contains_key(name).then(|| Item::Declaration(name.clone()))
            }
            Item::Link(link) => self.links[*link].map(Item::Link),
        }
    }

    /// A group that only held what stays elsewhere leaves nothing but its links.
    fn removed(&self, item: &Item) -> Vec<Line> {
        let name = match item {
            Item::Declaration(name) => name,
            Item::Link(link) => {
                let link = &self.before.links[*link];
                return vec![link.line(link.label.clone(), Some(Change::Removed))];
            }
        };
        let Declaration { word, statement, is_group, .. } = &self.before.declarations[name];
        let text = text(statement).map(str::to_owned);
        let options = options(statement, &[HIGHLIGHT.name]);
        let change = Some(Change::Removed);
        let mut line = Line { words: format!("{word} {name}"), text, options, change, ..Line::default() };
        let Some(block) = &statement.block else { return vec![line] };
        let is_nested = self.before.grammar().is_nested;
        if !is_group && !is_nested {
            line.block = Some(block.iter().map(field).collect());
            return vec![line];
        }
        let items = items(self.before, block);
        let gone = items.iter().filter(|item| self.kept(item).is_none());
        let held: Vec<(&Item, Line)> =
            gone.flat_map(|item| self.removed(item).into_iter().map(move |line| (item, line))).collect();
        if self.before.grammar().is_stacked || held.iter().any(|(_, line)| line.holds_an_element()) {
            line.block = Some(held.into_iter().map(|(_, line)| line).collect());
            return vec![line];
        }
        if is_nested {
            return vec![line];
        }
        // The disc of a group goes away with it.
        let has_disc = |item: &Item| matches!(item, Item::Link(link) if self.before.links[*link].group.is_some());
        held.into_iter().filter(|(item, _)| !has_disc(item)).map(|(_, line)| line).collect()
    }

    /// An element or a group of the new version.
    fn declaration(&self, name: &str) -> Line {
        let new = &self.after.declarations[name];
        let old = self.before.declarations.get(name);
        let mut line = Line {
            words: format!("{} {name}", new.word),
            text: text(&new.statement).map(str::to_owned),
            options: options(&new.statement, &[]),
            ..Line::default()
        };
        let description = |declaration: &Declaration| declaration.statement.options.text(DESCRIPTION.name);
        let held = old.map_or(&[][..], |old| block(&old.statement));
        let is_nested = self.after.grammar().is_nested;
        line.block = match &new.statement.block {
            _ if is_nested => Some(self.block(held, block(&new.statement))).filter(|block| !block.is_empty()),
            None if new.is_group && held.is_empty() => None,
            _ if new.is_group => Some(self.block(held, block(&new.statement))),
            Some(block) if old.is_none() => Some(block.iter().map(field).collect()),
            // A table that keeps no field shows those it had, unless a description takes their place.
            None if held.is_empty() || description(new).is_some() => None,
            _ => Some(fields(held, block(&new.statement))),
        };
        let Some(old) = old else {
            line.change = Some(Change::Added);
            return line;
        };
        // In a tree, going up a level is a move too. Under a new element, the link already says it.
        let is_under_a_known = new.parent.as_ref().is_some_and(|holder| self.before.declarations.contains_key(holder));
        let has_moved = self.surroundings(self.before, old) != self.surroundings(self.after, new)
            || is_nested && is_under_a_known && old.parent != new.parent;
        let has_new_title = old.title != new.title;
        let has_new_icon = old.word == new.word && old.icon != new.icon;
        let has_new_description = description(old) != description(new);
        let is_displaced = self.displaced.iter().any(|displaced| displaced == name);
        if !(has_moved || is_displaced || has_new_title || has_new_icon || has_new_description || old.word != new.word)
        {
            return line;
        }
        line.change = Some(Change::Changed);
        // A table has no room for a description, nor have most groups.
        let is_table = !new.is_group && !is_nested && line.block.is_some();
        let keyword = self.after.grammar().keyword(&new.word);
        if is_table || !keyword.is_some_and(|keyword| keyword.options.contains(&DESCRIPTION)) {
            line.text = if has_new_title { blend(Some(&old.title), Some(&new.title)) } else { line.text };
            return line;
        }
        let mut notes = Vec::new();
        if has_new_title {
            notes.push(format!("was {}", old.title));
        }
        if old.word != new.word {
            notes.push(format!("{} to {}", old.word, new.word));
        }
        // Another title already says that it is something else.
        if has_new_icon && !has_new_title {
            let icon = |icon: &Option<String>| Some(icon.as_ref()?.rsplit('/').next()?.replace('-', " "));
            notes.extend(blend(icon(&old.icon).as_deref(), icon(&new.icon).as_deref()));
        }
        notes.extend(match has_new_description {
            true => blend(description(old).as_deref(), description(new).as_deref()),
            false => description(new),
        });
        if has_moved {
            notes.push(match (&old.parent, &new.parent) {
                (Some(group), _) => format!("moved from {}", self.before.declarations[group].title),
                (None, Some(group)) => format!("moved to {}", self.after.declarations[group].title),
                (None, None) => String::new(),
            });
        }
        if is_displaced {
            let layers = layers(self.before);
            let under = layers.iter().skip_while(|layer| *layer != name).nth(1);
            notes.push(under.map_or("was the lowest".to_owned(), |under| {
                format!("was above {}", self.before.declarations[under].title)
            }));
        }
        line.options = options(&new.statement, &[DESCRIPTION.name]);
        line.options.push(format!("{}: {}", DESCRIPTION.name, quoted(&notes.join(", "))));
        line
    }

    /// The closest group around a declaration that both versions have: a new frame moves nothing.
    fn surroundings<'b>(&self, source: &'b Source, declaration: &'b Declaration) -> Option<&'b str> {
        let mut group = declaration.parent.as_deref()?;
        while !(self.before.declarations.contains_key(group) && self.after.declarations.contains_key(group)) {
            group = source.declarations[group].parent.as_deref()?;
        }
        Some(group)
    }

    fn link(&self, new: usize) -> Line {
        let link = &self.after.links[new];
        match self.links.iter().position(|same| *same == Some(new)).map(|old| &self.before.links[old]) {
            // The old version had it already, once.
            None if self.before.links.iter().any(|old| old.is_same(link)) => link.line(link.label.clone(), None),
            None => link.line(link.label.clone(), Some(Change::Added)),
            Some(old) => compared(old, link),
        }
    }

    /// Merges two blocks of a diagram that is read in order. The sections come last, since nothing can follow them.
    fn flow(&self, before: &[Statement], after: &[Statement]) -> Vec<Line> {
        let split = |statements, source: &Source| -> (Vec<Row>, Vec<Row>) {
            rows(statements, source.grammar()).into_iter().partition(|row| !row.is_section())
        };
        let ((old, old_sections), (new, new_sections)) = (split(before, self.before), split(after, self.after));
        [(old, new), (old_sections, new_sections)].iter().flat_map(|(old, new)| self.merged_rows(old, new)).collect()
    }

    fn merged_rows(&self, old: &[Row], new: &[Row]) -> Vec<Line> {
        let line = |(before, after): (Option<usize>, Option<usize>)| {
            let (old, new) = (before.map(|at| &old[at]), after.map(|at| &new[at]));
            match (old, new) {
                (Some(Row::Message(old)), Some(Row::Message(new))) => compared(old, new),
                (Some(Row::Message(link)), _) => link.line(link.label.clone(), Some(Change::Removed)),
                (_, Some(Row::Message(link))) => link.line(link.label.clone(), Some(Change::Added)),
                (old, new) => self.fragment(old.and_then(Row::statement), new.and_then(Row::statement)),
            }
        };
        let lines = align(old, new, &[Row::is_same, Row::is_close]).into_iter().map(line);
        // A section can hold nothing but declarations, which are written above.
        lines.filter(|line| line.block.as_ref().is_none_or(|block| !block.is_empty())).collect()
    }

    /// A section or a fragment. Nothing marks them: the changes are those of the messages they hold.
    fn fragment(&self, old: Option<&Statement>, new: Option<&Statement>) -> Line {
        let others = |statement: Option<&Statement>| statement.map(|s| s.others.clone()).unwrap_or_default();
        let (before, after) = (others(old), others(new));
        let pairs = align(&before, &after, &[|old, new| text(old) == text(new), |_, _| true]);
        let others = pairs.into_iter().map(|(old, new)| self.case(old.map(|at| &before[at]), new.map(|at| &after[at])));
        let words = new.or(old).and_then(keyword).unwrap_or_default();
        Line { words, others: others.collect(), ..self.case(old, new) }
    }

    /// What a fragment holds under one condition.
    fn case(&self, old: Option<&Statement>, new: Option<&Statement>) -> Line {
        let text = match (old, new) {
            (Some(old), Some(new)) if text(old) != text(new) => blend(text(old), text(new)),
            _ => new.or(old).and_then(text).map(str::to_owned),
        };
        let (old, new) = (old.map_or(&[][..], block), new.map_or(&[][..], block));
        Line { text, block: Some(self.flow(old, new)), ..Line::default() }
    }
}

/// The groups that stand on each other, from the top.
fn layers(source: &Source) -> Vec<String> {
    let layers = source.diagram.groups.iter().filter(|group| group.frame.is_none());
    layers.filter(|_| source.grammar().is_stacked).map(|group| group.name.clone()).collect()
}

fn displaced(before: &Source, after: &Source) -> Vec<String> {
    let (mut old, mut new) = (layers(before), layers(after));
    old.retain(|name| new.contains(name));
    new.retain(|name| old.contains(name));
    let pairs = align(&old, &new, &[|old, new| old == new]);
    pairs.into_iter().filter(|(old, _)| old.is_none()).filter_map(|(_, at)| Some(new[at?].clone())).collect()
}

/// A row of a diagram that is read in order.
enum Row<'a> {
    Message(Link),
    /// A section or a fragment.
    Block(&'a Statement),
}

impl Row<'_> {
    fn statement(&self) -> Option<&Statement> {
        match self {
            Row::Message(_) => None,
            Row::Block(statement) => Some(statement),
        }
    }

    fn is_section(&self) -> bool {
        self.statement().and_then(keyword).is_some_and(|word| word == SECTION)
    }

    fn is_same(&self, other: &Self) -> bool {
        match (self, other) {
            (Row::Message(old), Row::Message(new)) => old.is_same(new),
            (Row::Block(old), Row::Block(new)) => keyword(old) == keyword(new) && text(old) == text(new),
            _ => false,
        }
    }

    /// Whether one is a new version of the other: a message with another label, a block with another title.
    fn is_close(&self, other: &Self) -> bool {
        match (self, other) {
            (Row::Message(old), Row::Message(new)) => old.joins_the_same(new),
            (Row::Block(old), Row::Block(new)) => {
                let (before, after) = (messages(old), messages(new));
                keyword(old) == keyword(new) && before.iter().any(|old| after.iter().any(|new| old.is_same(new)))
            }
            _ => false,
        }
    }
}

fn rows<'a>(statements: &'a [Statement], grammar: &Grammar) -> Vec<Row<'a>> {
    let rows = |statement: &'a Statement| match statement.words.is_link() {
        true => links(statement, None, grammar).into_iter().map(Row::Message).collect(),
        false if declared(statement).is_some() => Vec::new(),
        false => vec![Row::Block(statement)],
    };
    statements.iter().flat_map(rows).collect()
}

fn block(statement: &Statement) -> &[Statement] {
    statement.block.as_deref().unwrap_or_default()
}

/// The statements held by a block and by the `else` that follow it.
fn held(statement: &Statement) -> impl Iterator<Item = &Statement> {
    block(statement).iter().chain(statement.others.iter().flat_map(block))
}

fn messages(statement: &Statement) -> Vec<Link> {
    let messages = |statement: &Statement| match statement.words.is_link() {
        true => links(statement, None, &Grammar::GRAPH),
        false => messages(statement),
    };
    held(statement).flat_map(messages).collect()
}

/// What a diagram read in order declares, wherever it does.
fn participants(statements: &[Statement]) -> Vec<Statement> {
    let participants = |statement: &Statement| match declared(statement) {
        _ if statement.words.is_link() => Vec::new(),
        Some(_) => vec![statement.clone()],
        None => held(statement).flat_map(|statement| participants(std::slice::from_ref(statement))).collect(),
    };
    statements.iter().flat_map(participants).collect()
}

/// The names that a block lists.
fn names(statement: &Statement) -> Vec<String> {
    let row = |row: &Statement| {
        let mut words = row.words.clone();
        std::iter::from_fn(move || words.word()).map(|(name, _)| name)
    };
    block(statement).iter().flat_map(row).collect()
}

fn keyword(statement: &Statement) -> Option<String> {
    Some(statement.words.clone().word()?.0)
}

/// The title of a declaration, or the condition of a fragment.
fn text(statement: &Statement) -> Option<&str> {
    statement.text.as_ref().map(|(text, _)| text.as_str())
}

fn items(source: &Source, statements: &[Statement]) -> Vec<Item> {
    let items = |statement: &Statement| -> Vec<Item> {
        if statement.words.is_link() {
            let links = source.links.iter().enumerate().filter(|(_, link)| link.span == statement.span);
            return links.map(|(index, _)| Item::Link(index)).collect();
        }
        // A grid places the elements of one version only: the merged source has none.
        declared(statement).map(|(_, name)| Item::Declaration(name)).into_iter().collect()
    };
    statements.iter().flat_map(items).collect()
}

/// Puts what is gone back where it stood, after the closest thing before it that is still there. What comes from the
/// old version has its place in the new one, or the lines to add.
fn weave(old: impl Iterator<Item = (Option<usize>, Vec<Line>)>, new: impl Iterator<Item = Line>) -> Vec<Line> {
    let mut lines: Vec<Vec<Line>> = std::iter::once(Vec::new()).chain(new.map(|line| vec![line])).collect();
    let mut place = 0;
    for (at, gone) in old {
        place = at.map_or(place, |at| at + 1);
        lines[place].extend(gone);
    }
    lines.into_iter().flatten().collect()
}

/// Pairs what two lists share, in the order of both. Each criterion only looks between the pairs of the one before, and
/// what is left comes alone, the old before the new.
fn align<T>(old: &[T], new: &[T], criteria: &[fn(&T, &T) -> bool]) -> Vec<(Option<usize>, Option<usize>)> {
    let Some((is_pair, others)) = criteria.split_first() else {
        let old = (0..old.len()).map(|at| (Some(at), None));
        return old.chain((0..new.len()).map(|at| (None, Some(at)))).collect();
    };
    // The longest common subsequence of what remains from each place.
    let mut longest = vec![vec![0; new.len() + 1]; old.len() + 1];
    for i in (0..old.len()).rev() {
        for j in (0..new.len()).rev() {
            longest[i][j] = match is_pair(&old[i], &new[j]) {
                true => longest[i + 1][j + 1] + 1,
                false => longest[i + 1][j].max(longest[i][j + 1]),
            };
        }
    }
    let mut pairs = Vec::new();
    let (mut i, mut j) = (0, 0);
    let mut start = (0, 0);
    loop {
        let is_over = i == old.len() || j == new.len();
        if is_over || is_pair(&old[i], &new[j]) {
            let end = if is_over { (old.len(), new.len()) } else { (i, j) };
            let between = align(&old[start.0..end.0], &new[start.1..end.1], others);
            let shift = |(i, j): (Option<usize>, Option<usize>)| (i.map(|i| i + start.0), j.map(|j| j + start.1));
            pairs.extend(between.into_iter().map(shift));
            if is_over {
                return pairs;
            }
            pairs.push((Some(i), Some(j)));
            (i, j) = (i + 1, j + 1);
            start = (i, j);
        } else if longest[i + 1][j] >= longest[i][j + 1] {
            i += 1;
        } else {
            j += 1;
        }
    }
}

/// A link of both versions.
fn compared(old: &Link, new: &Link) -> Line {
    if old.label == new.label {
        return new.line(new.label.clone(), None);
    }
    new.line(blend(old.label.as_deref(), new.label.as_deref()), Some(Change::Changed))
}

/// Merges the fields of two versions of a table.
fn fields(old: &[Statement], new: &[Statement]) -> Vec<Line> {
    let find = |fields: &[Statement], wanted: &Statement| {
        let same = |field: &Statement| keyword(field) == keyword(wanted) && points_to(field) == points_to(wanted);
        fields.iter().position(same)
    };
    let gone = old.iter().map(|old| match find(new, old) {
        Some(at) => (Some(at), Vec::new()),
        None => (None, vec![Line { change: Some(Change::Removed), ..field(old) }]),
    });
    let lines = new.iter().map(|new| {
        let line = field(new);
        let Some(old) = find(old, new).map(|at| &old[at]) else {
            return Line { change: Some(Change::Added), ..line };
        };
        let ((name, before), (_, after)) = (name_and_type(old), name_and_type(new));
        if before != after {
            let text = blend(before.as_deref(), after.as_deref());
            return Line { words: name, text, change: Some(Change::Changed), ..line };
        }
        Line { change: (options(old, &[]) != line.options).then_some(Change::Changed), ..line }
    });
    weave(gone, lines)
}

/// A field as it is written.
fn field(statement: &Statement) -> Line {
    let mut words = statement.words.clone();
    let words: Vec<String> = std::iter::from_fn(|| words.word()).map(|word| word.0).collect();
    let text = text(statement).map(str::to_owned);
    Line { words: words.join(" "), text, options: options(statement, &[]), ..Line::default() }
}

/// The type of a field is a word, or a text when it takes several.
fn name_and_type(field: &Statement) -> (String, Option<String>) {
    let mut words = field.words.clone();
    let name = words.word().map(|word| word.0).unwrap_or_default();
    (name, words.word().or_else(|| field.text.clone()).map(|word| word.0))
}

/// The entity at the other end of the relation that a field holds.
fn points_to(field: &Statement) -> Option<String> {
    field.options.value(REF.name).map(|(name, _)| name)
}

/// The options of a statement as they are written, without some of them.
fn options(statement: &Statement, without: &[&str]) -> Vec<String> {
    let kept = statement.options.sources().filter(|(name, _)| !without.contains(name));
    kept.map(|(_, option)| option).collect()
}

/// Says how a text changes: `PostgreSQL 14 to 17`. Only the new version of a sentence is kept.
fn blend(old: Option<&str>, new: Option<&str>) -> Option<String> {
    let (old, new) = match (old, new) {
        (Some(old), Some(new)) => (old, new),
        (Some(old), None) => return Some(format!("no longer {old}")),
        (None, new) => return new.map(str::to_owned),
    };
    let words = |text: &str| text.split_whitespace().count();
    if words(old).max(words(new)) > LONGEST_CHANGE {
        return Some(new.to_owned());
    }
    // Only the last word differs.
    match (old.rsplit_once(' '), new.rsplit_once(' ')) {
        (Some((start, _)), Some((other, end))) if start == other => Some(format!("{old} to {end}")),
        _ => Some(format!("{old} to {new}")),
    }
}
