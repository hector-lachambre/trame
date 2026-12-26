//! What an editor asks about a source: what can be written here, where a name comes from, what the diagram holds.
//!
//! The answers come from the words of the source and not from the diagram, since it rarely compiles while someone is
//! writing it.

use crate::diagnostic::Span;
use crate::grammar::{self, Grammar, Keyword, Meaning, Names};
use crate::icons;
use crate::kinds::{self, Kind};
use crate::parser::CHANGES;
use crate::source::{self, Choice, Spanned, Token, Value};

/// A place between two characters. Lines and columns start at 1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Position {
    pub line: usize,
    pub column: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Completion {
    pub label: String,
    pub detail: String,
    /// What it does. Nothing for a name or a value.
    pub help: &'static str,
    pub category: Category,
    /// What to write, with the tab stops of an LSP snippet.
    pub snippet: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Category {
    Kind,
    Statement,
    Name,
    Option,
    Value,
}

/// What stands under the cursor: how it is written, and what it does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Description {
    pub span: Span,
    pub code: String,
    /// Nothing for a name, whose declaration says enough.
    pub help: &'static str,
    /// The options it accepts, for a statement or a kind.
    pub options: Vec<&'static str>,
}

/// Something the diagram holds, for an outline.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Symbol {
    pub title: String,
    /// The word that opens its statement.
    pub word: String,
    pub span: Span,
    pub last_line: usize,
    pub children: Vec<Symbol>,
}

/// A name, where it is declared or used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Occurrence {
    pub span: Span,
    pub is_declaration: bool,
}

/// What can be written at a place, whatever the letters already there. They start at the returned column.
pub fn complete(source: &str, at: Position) -> (usize, Vec<Completion>) {
    let nothing = (at.column, Vec::new());
    let mut lines: Vec<&str> = source.lines().take(at.line).collect();
    let line: Vec<char> =
        if lines.len() == at.line { lines.pop().unwrap_or_default().chars().collect() } else { vec![] };
    let before = &line[..line.len().min(at.column - 1)];
    let start = before.iter().rposition(|&c| !source::is_word(c)).map_or(0, |last| last + 1);
    let before: String = before[..start].iter().collect();
    lines.push(&before);
    let tokens = tokens(&lines);
    // The `#` of a member does not open a comment.
    let is_member = |(token, span): &&Spanned| span.line == at.line && matches!(token, Token::Member(_));
    let member = tokens.iter().find(is_member).map_or(0, |(_, span)| span.column - 1 + span.length);
    if is_in_text_or_comment(&before.chars().skip(member).collect::<String>()) {
        return nothing;
    }
    let Some(kind) = kind(&tokens) else {
        // The kind is the first word: nothing can be before it.
        return if tokens.is_empty() { (start + 1, kinds::ALL.map(kind_completion).to_vec()) } else { nothing };
    };
    // The line of the cursor is not over.
    let context = Context::at_the_end_of(tokens.strip_suffix(&[newline(&tokens, at.line)]).unwrap_or(&tokens));
    (start + 1, context.completions(&kind.grammar, source))
}

/// Every place where the name under the cursor is written, the first one first.
pub fn occurrences(source: &str, at: Position) -> Vec<Occurrence> {
    let names = names(source);
    let is_under = |span: Span| span.line == at.line && (span.column..=span.column + span.length).contains(&at.column);
    let Some((name, _)) = names.iter().find(|(_, occurrence)| is_under(occurrence.span)) else { return Vec::new() };
    names.iter().filter(|(other, _)| other == name).map(|(_, occurrence)| *occurrence).collect()
}

/// The kind, the statement, the option or the name under the cursor.
pub fn describe(source: &str, at: Position) -> Option<Description> {
    let lines: Vec<&str> = source.lines().collect();
    let tokens = tokens(&lines);
    let kind = kind(&tokens)?;
    let grammar = &kind.grammar;
    let is_under = |span: Span| span.line == at.line && (span.column..span.column + span.length).contains(&at.column);
    let pieces = pieces(&tokens);
    let piece = pieces.iter().find(|piece| piece.tokens.iter().any(|(_, span)| is_under(*span)))?;
    let index = piece.tokens.iter().position(|(_, span)| is_under(*span))?;
    let (_, span) = piece.word(index)?;
    let names = |options: &[Choice<'static>]| options.iter().map(|choice| choice.name).collect();
    if let Some(open) = piece.tokens[..index].iter().position(|(token, _)| *token == Token::OpenBracket) {
        let mut choices = piece.choices(grammar, &measures(&pieces, grammar));
        if !piece.is_header && is_delta(&pieces[0]) {
            choices.extend(CHANGES);
        }
        let settings = settings(&piece.tokens[open + 1..]);
        let setting = settings.into_iter().find(|setting| setting.iter().any(|(_, span)| is_under(*span)))?;
        let choice = choices.iter().find(|choice| setting[0].0 == Token::Word(choice.name.to_owned()));
        let is_name = is_under(setting[0].1);
        if let Some(choice) = choice
            && (is_name || !matches!(choice.value, Value::Name(_) | Value::Names(_)))
        {
            return Some(Description { span, code: choice.example(), help: choice.help, options: Vec::new() });
        }
    } else if piece.is_header && index == 0 {
        let code = format!("{} \"Title\"", kind.name);
        return Some(Description { span, code, help: kind.help, options: names(grammar.options) });
    } else if index == 0
        && !(piece.is_row(grammar) || piece.is_field(grammar) || piece.is_link())
        && let Some(keyword) = piece.word(0).and_then(|(word, _)| grammar.keyword(word))
    {
        return Some(Description { span, code: keyword.usage(), help: keyword.help, options: names(keyword.options) });
    }
    let declared = occurrences(source, at).into_iter().find(|occurrence| occurrence.is_declaration)?;
    let piece = pieces.iter().find(|piece| piece.tokens.iter().any(|(_, span)| *span == declared.span))?;
    Some(Description { span, code: piece.declaration(&lines), help: "", options: Vec::new() })
}

/// The elements, the groups and the sections, as they hold each other.
pub fn symbols(source: &str) -> Vec<Symbol> {
    let lines: Vec<&str> = source.lines().collect();
    let tokens = tokens(&lines);
    let Some(kind) = kind(&tokens) else { return Vec::new() };
    let mut roots = Vec::new();
    // The statements that are still open, and whether they are worth showing.
    let mut open: Vec<Option<Symbol>> = Vec::new();
    let place = |open: &mut Vec<Option<Symbol>>, roots: &mut Vec<Symbol>, symbol: Symbol| {
        open.iter_mut().rev().flatten().next().map_or(roots, |parent| &mut parent.children).push(symbol);
    };
    for piece in pieces(&tokens) {
        let symbol = symbol(&piece, &kind.grammar).filter(|_| !piece.is_header);
        match piece.end {
            Some(Token::OpenBrace) => open.push(symbol.filter(|_| open.len() < source::DEEPEST)),
            end => {
                if let Some(symbol) = symbol {
                    place(&mut open, &mut roots, symbol);
                }
                if end == Some(&Token::CloseBrace)
                    && let Some(Some(mut symbol)) = open.pop()
                {
                    symbol.last_line = piece.end_line;
                    place(&mut open, &mut roots, symbol);
                }
            }
        }
    }
    while let Some(symbol) = open.pop() {
        if let Some(symbol) = symbol {
            place(&mut open, &mut roots, symbol);
        }
    }
    roots
}

fn symbol(piece: &Piece, grammar: &Grammar) -> Option<Symbol> {
    let (word, _) = piece.word(0)?;
    let keyword = grammar.keyword(word)?;
    if matches!(keyword.meaning, Meaning::Grid) || keyword.names == Names::Refers || piece.is_link() {
        return None;
    }
    let text = piece.tokens.iter().take_while(|(token, _)| *token != Token::OpenBracket).find_map(|(token, span)| {
        let Token::Text(text) = token else { return None };
        Some((text.as_str(), *span))
    });
    let (title, span) = text.or_else(|| piece.word(1))?;
    let span = piece.word(1).map_or(span, |(_, span)| span);
    Some(Symbol { title: title.to_owned(), word: word.to_owned(), span, last_line: span.line, children: Vec::new() })
}

fn kind_completion(kind: &Kind) -> Completion {
    Completion {
        label: kind.name.to_owned(),
        detail: "kind of diagram".to_owned(),
        help: kind.help,
        category: Category::Kind,
        snippet: format!("{} \"${{1:Title}}\"", kind.name),
    }
}

/// Reads what can be read: a line with a mistake counts up to it.
fn tokens(lines: &[&str]) -> Vec<Spanned> {
    let mut tokens = Vec::new();
    for (index, line) in lines.iter().enumerate() {
        let known = tokens.len();
        if source::tokenize(line, index + 1, &mut tokens).is_err() && tokens.len() > known {
            tokens.push(newline(&tokens, index + 1));
        }
    }
    tokens
}

/// The end of a line, as it is after its last token.
fn newline(tokens: &[Spanned], line: usize) -> Spanned {
    let last = tokens.iter().rev().find(|(token, span)| span.line == line && *token == Token::NewLine);
    last.cloned().unwrap_or((Token::NewLine, Span { line, column: 1, length: 1 }))
}

fn kind(tokens: &[Spanned]) -> Option<&'static Kind> {
    match tokens.first() {
        Some((Token::Word(word), _)) => Kind::named(word),
        _ => None,
    }
}

fn is_in_text_or_comment(line: &str) -> bool {
    let (mut is_text, mut is_escaped) = (false, false);
    for c in line.chars() {
        match c {
            _ if is_escaped => is_escaped = false,
            '\\' if is_text => is_escaped = true,
            '"' => is_text = !is_text,
            '#' if !is_text => return true,
            _ => {}
        }
    }
    is_text
}

/// A statement up to its block, or what follows a block on its line.
struct Piece<'a> {
    tokens: &'a [Spanned],
    is_header: bool,
    /// The word that opens the block it is in.
    opener: Option<&'a str>,
    end: Option<&'a Token>,
    end_line: usize,
}

impl<'a> Piece<'a> {
    fn word(&self, at: usize) -> Option<(&'a str, Span)> {
        match self.tokens.get(at) {
            Some((Token::Word(word), span)) => Some((word, *span)),
            _ => None,
        }
    }

    /// The names and what joins them, before the text and the options.
    fn words(&self) -> &'a [Spanned] {
        let is_after = |(token, _): &Spanned| matches!(token, Token::Text(_) | Token::OpenBracket);
        let end = self.tokens.iter().position(is_after).unwrap_or(self.tokens.len());
        &self.tokens[..end]
    }

    /// What it declares, as it is written, without its options and its block.
    fn declaration(&self, lines: &[&str]) -> String {
        let is_bracket = |(token, _): &Spanned| *token == Token::OpenBracket;
        let end = self.tokens.iter().position(is_bracket).unwrap_or(self.tokens.len());
        let (first, last) = (self.tokens[0].1, self.tokens[end - 1].1);
        let length = last.column + last.length - first.column;
        lines[first.line - 1].chars().skip(first.column - 1).take(length).collect()
    }

    fn is_link(&self) -> bool {
        self.words().iter().any(|(token, _)| token.is_link()) || matches!(self.tokens.get(1), Some((Token::Comma, _)))
    }

    /// Whether it is a row of names, as in a grid.
    fn is_row(&self, grammar: &Grammar) -> bool {
        let opener = self.opener.and_then(|word| grammar.keyword(word));
        opener.is_some_and(|keyword| keyword.names == Names::Lists)
    }

    /// Whether it is a field of an element, whose words are free.
    fn is_field(&self, grammar: &Grammar) -> bool {
        self.opener.is_some_and(|word| grammar.holds_fields(word))
    }

    /// The options it accepts, without those of a delta.
    fn choices(&self, grammar: &Grammar, measures: &[&'a str]) -> Vec<Choice<'a>> {
        if self.is_header {
            grammar.options.to_vec()
        } else if self.is_field(grammar) {
            grammar.fields.to_vec()
        } else if self.is_link() {
            grammar.link.map_or(Vec::new(), |(_, options)| options.to_vec())
        } else {
            let keyword = self.word(0).and_then(|(word, _)| grammar.keyword(word));
            keyword.map_or(Vec::new(), |keyword| keyword.choices(measures.iter().copied()))
        }
    }
}

fn pieces(tokens: &[Spanned]) -> Vec<Piece<'_>> {
    let mut pieces = Vec::new();
    let mut openers = Vec::new();
    let (mut start, mut is_bracket) = (0, false);
    for (at, (token, span)) in tokens.iter().enumerate() {
        match token {
            Token::OpenBracket => is_bracket = true,
            Token::CloseBracket => is_bracket = false,
            Token::NewLine if is_bracket => {}
            Token::NewLine | Token::OpenBrace | Token::CloseBrace => {
                is_bracket = false;
                let piece = Piece {
                    tokens: &tokens[start..at],
                    is_header: start == 0,
                    opener: openers.last().copied(),
                    end: Some(token),
                    end_line: span.line,
                };
                match token {
                    Token::OpenBrace => openers.push(piece.word(0).map_or("", |(word, _)| word)),
                    Token::CloseBrace => drop(openers.pop()),
                    _ => {}
                }
                pieces.push(piece);
                start = at + 1;
            }
            _ => {}
        }
    }
    let end_line = tokens.last().map_or(1, |(_, span)| span.line);
    pieces.push(Piece {
        tokens: &tokens[start..],
        is_header: start == 0,
        opener: openers.last().copied(),
        end: None,
        end_line,
    });
    pieces
}

/// Whether the first line announces two versions of the diagram.
fn is_delta(header: &Piece) -> bool {
    header.tokens.iter().any(|(token, _)| *token == Token::Word(grammar::DELTA.name.to_owned()))
}

/// The names that are options of other statements.
fn measures<'a>(pieces: &[Piece<'a>], grammar: &Grammar) -> Vec<&'a str> {
    let is_measure = |piece: &&Piece<'a>| piece.word(0).is_some_and(|(word, _)| grammar.measures() == Some(word));
    pieces.iter().filter(is_measure).filter_map(|piece| Some(piece.word(1)?.0)).collect()
}

/// The names of the elements and of the groups, everywhere they are written.
fn names(source: &str) -> Vec<(String, Occurrence)> {
    let lines: Vec<&str> = source.lines().collect();
    let tokens = tokens(&lines);
    let Some(kind) = kind(&tokens) else { return Vec::new() };
    let grammar = &kind.grammar;
    let mut names = Vec::new();
    let mut add = |(name, span): (&str, Span), is_declaration: bool| {
        names.push((name.to_owned(), Occurrence { span, is_declaration }));
    };
    let words = |tokens: &[Spanned]| -> Vec<(String, Span)> {
        let word = |(token, span): &Spanned| match token {
            // Neither an empty cell of a grid, nor a quantity.
            Token::Word(word) if word != "." && !source::is_number(word) => Some((word.clone(), *span)),
            _ => None,
        };
        tokens.iter().filter_map(word).collect()
    };
    let pieces = pieces(&tokens);
    let measures = measures(&pieces, grammar);
    for piece in pieces.iter().filter(|piece| !piece.is_header) {
        if piece.is_row(grammar) || piece.is_link() {
            let known = |word: &str| grammar.disc(word).is_none();
            words(piece.words()).iter().filter(|(word, _)| known(word)).for_each(|(word, at)| add((word, *at), false));
        } else if !piece.is_field(grammar)
            && let Some(keyword) = piece.word(0).and_then(|(word, _)| grammar.keyword(word))
            && let Some(name) = piece.word(1).filter(|_| keyword.names != Names::None)
        {
            add(name, keyword.names != Names::Refers);
        }
        // `[ref: customer]`, `[implements: Drawable, Printable]`, or `[effort: 30]` where `effort` is an axis.
        let choices = piece.choices(grammar, &measures);
        let choice = |name: &str| choices.iter().copied().find(|choice| choice.name == name);
        let Some(open) = piece.tokens.iter().position(|(token, _)| *token == Token::OpenBracket) else { continue };
        let settings = settings(&piece.tokens[open + 1..]);
        for (index, setting) in settings.iter().enumerate() {
            match setting {
                [(Token::Word(option), at), (Token::Colon, _), (value, span), ..] => {
                    match (choice(option).map(|choice| choice.value), value) {
                        (Some(Value::Name(_) | Value::Names(_)), Token::Word(name)) => add((name, *span), false),
                        (Some(Value::Number(_)), _) if measures.contains(&option.as_str()) => {
                            add((option, *at), false);
                        }
                        _ => {}
                    }
                }
                [(Token::Word(name), span)] if choice(name).is_none() && lists(&settings[..index], choice) => {
                    add((name, *span), false);
                }
                _ => {}
            }
        }
    }
    names
}

/// What stands between brackets, one option at a time.
fn settings(tokens: &[Spanned]) -> Vec<&[Spanned]> {
    let is_separator = |(token, _): &Spanned| matches!(token, Token::Comma | Token::NewLine | Token::CloseBracket);
    tokens.split(is_separator).filter(|setting| !setting.is_empty()).collect()
}

/// Whether the last of these options goes on with the names that follow it.
fn lists<'a>(settings: &[&[Spanned]], choice: impl Fn(&str) -> Option<Choice<'a>>) -> bool {
    let known = settings.iter().rev().find_map(|setting| match setting {
        [(Token::Word(name), _), ..] => choice(name),
        _ => None,
    });
    known.is_some_and(|choice| matches!(choice.value, Value::Names(_)))
}

/// Where the cursor is.
struct Context<'a> {
    piece: Piece<'a>,
    /// What is already between the brackets that are open.
    settings: Option<&'a [Spanned]>,
    is_delta: bool,
}

impl<'a> Context<'a> {
    fn at_the_end_of(tokens: &'a [Spanned]) -> Self {
        let mut pieces = pieces(tokens);
        let is_delta = is_delta(&pieces[0]);
        let piece = pieces.pop().unwrap();
        let bracket = |wanted: Token| piece.tokens.iter().rposition(|(token, _)| *token == wanted);
        let open =
            bracket(Token::OpenBracket).filter(|open| bracket(Token::CloseBracket).is_none_or(|close| close < *open));
        Self { settings: open.map(|open| &piece.tokens[open + 1..]), piece, is_delta }
    }

    fn completions(&self, grammar: &'static Grammar, source: &str) -> Vec<Completion> {
        if let Some(settings) = self.settings {
            return self.in_brackets(settings, grammar, source);
        }
        let words = self.piece.tokens;
        let names = || declared(source).into_iter().map(|name| completion(&name, "name", Category::Name, name.clone()));
        let discs = || grammar.discs.iter().map(|(word, _)| completion(word, "", Category::Name, (*word).to_owned()));
        if self.piece.is_header || self.piece.is_field(grammar) {
            return Vec::new();
        }
        if self.piece.is_row(grammar) {
            return names().collect();
        }
        let keyword = self.piece.word(0).and_then(|(word, _)| grammar.keyword(word));
        match words.last() {
            None => {
                let ends = grammar.link.is_some().then(|| names().chain(discs()));
                grammar.keywords().map(statement).chain(ends.into_iter().flatten()).collect()
            }
            Some(_) if words.len() == 1 && keyword.is_some_and(|keyword| keyword.names == Names::Refers) => {
                names().collect()
            }
            Some((token, _)) if token.is_link() || matches!(token, Token::Comma | Token::Count(_)) => {
                names().chain(discs()).collect()
            }
            Some(_) => Vec::new(),
        }
    }

    fn in_brackets(&self, given: &[Spanned], grammar: &Grammar, source: &str) -> Vec<Completion> {
        let is_separator = |(token, _): &Spanned| matches!(token, Token::Comma | Token::NewLine);
        let start = given.iter().rposition(is_separator).map_or(0, |last| last + 1);
        let changes: &[Choice] = if self.is_delta && !self.piece.is_header { &CHANGES } else { &[] };
        let lines: Vec<&str> = source.lines().collect();
        let tokens = tokens(&lines);
        let measures = measures(&pieces(&tokens), grammar);
        let choices = self.piece.choices(grammar, &measures);
        let choice = |name: &str| choices.iter().chain(changes).copied().find(|choice| choice.name == name);
        match &given[start..] {
            [] => {
                let is_given = |choice: &&Choice| {
                    given.iter().any(|(token, _)| matches!(token, Token::Word(word) if word == choice.name))
                };
                let others = if lists(&settings(given), choice) { declared(source) } else { Vec::new() };
                let names = others.into_iter().map(|name| completion(&name, "name", Category::Name, name.clone()));
                let left = choices.iter().chain(changes).filter(|choice| !is_given(choice));
                left.map(option).chain(names).collect()
            }
            [(Token::Word(name), _), (Token::Colon, _)] => {
                choice(name).map_or(Vec::new(), |choice| values(&choice, source))
            }
            _ => Vec::new(),
        }
    }
}

/// The names that a link can use.
fn declared(source: &str) -> Vec<String> {
    names(source).into_iter().filter(|(_, occurrence)| occurrence.is_declaration).map(|(name, _)| name).collect()
}

fn completion(label: &str, detail: &str, category: Category, snippet: String) -> Completion {
    Completion { label: label.to_owned(), detail: detail.to_owned(), help: "", category, snippet }
}

fn statement(keyword: &Keyword) -> Completion {
    let word = keyword.word;
    let (detail, snippet) = match keyword.meaning {
        Meaning::Element(..) => ("element", format!("{word} ${{1:name}} \"${{2:Title}}\"")),
        Meaning::Group(_) => ("group", format!("{word} ${{1:name}} \"${{2:Title}}\" {{\n  $0\n}}")),
        Meaning::Grid => ("imposed composition", format!("{word} {{\n  $0\n}}")),
        Meaning::Own(_) => ("statement", format!("{word} ")),
    };
    Completion { help: keyword.help, ..completion(word, detail, Category::Statement, snippet) }
}

fn option(choice: &Choice) -> Completion {
    let name = choice.name;
    let snippet = match choice.value {
        Value::None => name.to_owned(),
        Value::Text => format!("{name}: \"$1\""),
        _ => format!("{name}: "),
    };
    Completion { help: choice.help, ..completion(name, "option", Category::Option, snippet) }
}

fn values(choice: &Choice, source: &str) -> Vec<Completion> {
    let values: Vec<String> = match choice.value {
        Value::Name(_) | Value::Names(_) => declared(source),
        _ if *choice == grammar::ICON => {
            let aws = icons::aws_matches("").into_iter().map(|name| format!("aws/{name}"));
            icons::line_names().map(str::to_owned).chain(["none".to_owned()]).chain(aws).collect()
        }
        _ if *choice == grammar::THEME => ["light", "dark"].map(str::to_owned).to_vec(),
        Value::OneOf(words) => words.iter().map(|&word| word.to_owned()).collect(),
        _ => Vec::new(),
    };
    values.into_iter().map(|value| completion(&value, choice.name, Category::Value, value.clone())).collect()
}
