//! The form of the language, the same for every kind of diagram.
//!
//! A statement is made of words, then a text, options between brackets and other statements between braces:
//! `service api "Order API" [icon: gateway]`. What the words mean is read elsewhere.

use std::ops::Range;

use crate::diagnostic::{Diagnostic, Result, Span, closest};
use crate::kinds::Kind;
use crate::model::Count;
use crate::text::Fonts;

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
    /// How many take part in a relation, as it is written.
    Count(&'static str),
    /// A line of a class, up to its options: `+ area(): Float`.
    Member(String),
    /// `..`, between two dates.
    Range,
    Comma,
    Colon,
    OpenBracket,
    CloseBracket,
    OpenBrace,
    CloseBrace,
    NewLine,
}

pub type Spanned = (Token, Span);
/// A word, and where it is written.
pub type Word = (String, Span);

/// How each link is written: symbol, dashed, both ways.
const ARROWS: [(&str, bool, bool); 4] =
    [("<..>", true, true), ("<->", false, true), ("..>", true, false), ("->", false, false)];
/// Mermaid draws `-->` as a solid line, so accepting it as a dashed one would mislead.
const REFUSED_ARROWS: [(&str, &str); 3] = [("<-->", "<..>"), ("-->", "..>"), ("<--", "..>")];

/// The arrows of UML and of data models in other tools, and how to say the same here. `a --* b` would otherwise be read as
/// "many", when everyone who writes it means a composition.
const NOTATIONS: [(&[&str], &str); 5] = [
    (&["<|--", "--|>"], "a class names its parent in its options: `class Circle [extends: Shape]`"),
    (&["<|..", "..|>"], "a class names its interface in its options: `class Circle [implements: Shape]`"),
    (&["*--", "--*"], "a composition is an option, and the whole comes first: `Order 1 -- * Line [composition]`"),
    (&["o--", "--o"], "an aggregation is an option, and the whole comes first: `Drawing -- Shape [aggregation]`"),
    (
        &["||--", "|o--", "}o--", "}|--", "||..", "|o..", "}o..", "}|.."],
        "how many there are is a count: `customer 1 -- * order`",
    ),
];

/// Blocks inside each other. Every level is read by a call inside another one.
pub const DEEPEST: usize = 32;

/// Separates the cases of a block: `alt "…" { … } else "…" { … }`.
pub const ELSE: &str = "else";
/// Opens a part of a diagram that is read in order.
pub const SECTION: &str = "section";

#[derive(Debug, Clone)]
pub struct Statement {
    pub words: Words,
    pub text: Option<Word>,
    pub options: Options,
    pub block: Option<Vec<Statement>>,
    /// The `else` that follow the block.
    pub others: Vec<Statement>,
    pub span: Span,
}

/// The options of a statement. Their names are checked by [`Options::check`], before anything reads them.
#[derive(Debug, Clone, Default)]
pub struct Options(Vec<Setting>);

#[derive(Debug, Clone)]
struct Setting {
    name: String,
    span: Span,
    value: Option<Spanned>,
}

/// An option that a statement accepts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Choice<'a> {
    pub name: &'a str,
    pub value: Value,
    /// What it changes, for an editor.
    pub help: &'static str,
}

/// What follows the name of an option. Words come with an example.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Value {
    None,
    Text,
    Word(&'static str),
    /// The name of an element, declared elsewhere.
    Name(&'static str),
    /// One or several of them: `implements: Drawable, Printable`.
    Names(&'static str),
    WordOrText(&'static str),
    /// One of these words.
    OneOf(&'static [&'static str]),
    /// A positive number, with or without decimals.
    Number(&'static str),
}

impl<'a> Choice<'a> {
    pub const fn flag(name: &'a str, help: &'static str) -> Self {
        Self { name, value: Value::None, help }
    }

    pub const fn text(name: &'a str, help: &'static str) -> Self {
        Self { name, value: Value::Text, help }
    }

    pub const fn word(name: &'a str, example: &'static str, help: &'static str) -> Self {
        Self { name, value: Value::Word(example), help }
    }

    pub const fn name(name: &'a str, example: &'static str, help: &'static str) -> Self {
        Self { name, value: Value::Name(example), help }
    }

    pub const fn one_of(name: &'a str, words: &'static [&'static str], help: &'static str) -> Self {
        Self { name, value: Value::OneOf(words), help }
    }

    pub const fn number(name: &'a str, example: &'static str, help: &'static str) -> Self {
        Self { name, value: Value::Number(example), help }
    }

    pub const fn names(name: &'a str, example: &'static str, help: &'static str) -> Self {
        Self { name, value: Value::Names(example), help }
    }

    /// How it is written, with its example.
    pub fn example(&self) -> String {
        match self.value {
            Value::None => self.name.to_owned(),
            Value::Text => format!("{}: \"…\"", self.name),
            Value::Word(example)
            | Value::Name(example)
            | Value::Names(example)
            | Value::WordOrText(example)
            | Value::Number(example) => {
                format!("{}: {example}", self.name)
            }
            Value::OneOf(words) => format!("{}: {}", self.name, words[0]),
        }
    }
}

/// Reads the statements of a source.
pub fn read(source: &str) -> Result<Vec<Statement>> {
    let mut tokens = Vec::new();
    for (index, line) in source.lines().enumerate() {
        tokenize(line, index + 1, &mut tokens)?;
    }
    let fonts = Fonts::new();
    for (token, span) in &tokens {
        // A name counts too: it is the title of what has no other.
        if let Token::Text(text) | Token::Word(text) | Token::Member(text) = token {
            fonts.check(text).map_err(|error| Diagnostic { span: Some(*span), ..error })?;
        }
    }
    let mut reader = Reader { tokens, position: 0, depth: 0 };
    let statements = reader.statements()?;
    match reader.next() {
        Some((_, span)) => Err(Diagnostic::at(span, "there is nothing to close here").help("remove this `}`")),
        None => Ok(statements),
    }
}

/// Adds the tokens of a line. Those that come before a mistake are added too.
pub fn tokenize(line: &str, number: usize, tokens: &mut Vec<Spanned>) -> Result<()> {
    let chars: Vec<char> = line.chars().collect();
    let first = tokens.len();
    let span = |start: usize, length: usize| Span { line: number, column: start + 1, length };
    let mut i = 0;
    let mut in_members = holds_members(tokens);
    while i < chars.len() {
        let start = i;
        let rest = &chars[i..];
        let is_first = matches!(tokens[first..].last(), None | Some((Token::OpenBrace, _)));
        if in_members && is_first && starts_member(rest) {
            let length = member_length(rest);
            i += length;
            tokens.push((Token::Member(rest[..length].iter().collect()), span(start, length)));
            continue;
        }
        if let Some((symbol, help)) = notation(rest) {
            return Err(Diagnostic::at(span(start, symbol.len()), format!("`{symbol}` is not a link")).help(help));
        }
        // `1` is a count on its own, and the start of a word in `1st`.
        let count = Count::ALL.into_iter().find(|(symbol, _)| {
            let next = rest.get(symbol.len());
            starts_with(rest, symbol) && next.is_none_or(|c| c.is_whitespace() || *c == ']')
        });
        if let Some((symbol, _)) = count {
            i += symbol.len();
            tokens.push((Token::Count(symbol), span(start, symbol.len())));
            continue;
        }
        let (token, length) = match chars[i] {
            c if c.is_whitespace() => {
                i += 1;
                continue;
            }
            '#' => break,
            '{' => (Token::OpenBrace, 1),
            '}' => (Token::CloseBrace, 1),
            '[' => (Token::OpenBracket, 1),
            ']' => (Token::CloseBracket, 1),
            ',' => (Token::Comma, 1),
            ':' => (Token::Colon, 1),
            '"' => text(rest, |start, length| span(i + start, length))?,
            '-' if rest.get(1).is_some_and(char::is_ascii_digit) && !follows_a_date(&tokens[first..]) => {
                let is_value = matches!(tokens[first..].last(), Some((Token::Colon, _)));
                return Err(Diagnostic::at(span(start, 1), "a number has no sign").help(match is_value {
                    true => "a value is never negative: write `0` or more",
                    false => "what goes the other way is written the other way: `b -> a 12`",
                }));
            }
            '-' | '<' | '.' => symbol(rest, follows_a_date(&tokens[first..]), |length| span(start, length))?,
            c if is_word(c) && !starts_with(rest, "//") => {
                let length = word_length(rest);
                (Token::Word(rest[..length].iter().collect()), length)
            }
            c => {
                let error = Diagnostic::at(span(start, 1), format!("unexpected character `{c}`"));
                return Err(habit(rest).map_or(error.clone(), |help| error.help(help)));
            }
        };
        i += length;
        let is_brace = matches!(token, Token::OpenBrace | Token::CloseBrace);
        tokens.push((token, span(start, length)));
        in_members = if is_brace { holds_members(tokens) } else { in_members };
    }
    if tokens.len() > first {
        let line = tokens.split_off(first);
        tokens.extend(separated(line));
        tokens.push((Token::NewLine, span(chars.len(), 1)));
    }
    Ok(())
}

/// A block that stands on one line.
#[derive(Default)]
struct OneLineBlock {
    /// The word that opens its first statement.
    opener: Option<Token>,
    /// Where its last statement starts.
    start: usize,
}

/// Ends each statement of a block that stands on one line: `{ component api  component worker }`. The word that opens the
/// first one opens the others. After a `}`, any word does.
fn separated(line: Vec<Spanned>) -> Vec<Spanned> {
    let mut tokens: Vec<Spanned> = Vec::with_capacity(line.len());
    let mut blocks: Vec<OneLineBlock> = Vec::new();
    let mut is_bracket = false;
    for (token, span) in line {
        let last = tokens.last().map(|(token, _)| token);
        match &token {
            Token::OpenBracket => is_bracket = true,
            Token::CloseBracket => is_bracket = false,
            Token::OpenBrace => blocks.push(OneLineBlock::default()),
            Token::CloseBrace => drop(blocks.pop()),
            Token::Word(word) if !is_bracket => {
                let end = tokens.len();
                if let Some(block) = blocks.last_mut() {
                    let is_over = match last {
                        Some(Token::CloseBrace) => word != ELSE,
                        // The word that follows the first one is a name, whatever it is.
                        Some(Token::Word(_) | Token::Text(_) | Token::CloseBracket) => {
                            block.opener.as_ref() == Some(&token) && end > block.start + 1
                        }
                        _ => false,
                    };
                    if last == Some(&Token::OpenBrace) {
                        *block = OneLineBlock { opener: Some(token.clone()), start: end };
                    } else if is_over {
                        tokens.push((Token::NewLine, span));
                        block.start = end + 1;
                    }
                }
            }
            _ => {}
        }
        tokens.push((token, span));
    }
    tokens
}

fn follows_a_date(line: &[Spanned]) -> bool {
    matches!(line.last(), Some((Token::Word(word), _)) if is_number(word))
}

/// Whether the block that is open holds the members of a class, which have their own form.
fn holds_members(tokens: &[Spanned]) -> bool {
    let Some((Token::Word(kind), _)) = tokens.first() else { return false };
    let Some(grammar) = Kind::named(kind).map(|kind| &kind.grammar).filter(|grammar| grammar.has_members) else {
        return false;
    };
    let mut closed = 0;
    let open = tokens.iter().rposition(|(token, _)| {
        closed += usize::from(*token == Token::CloseBrace);
        let is_open = *token == Token::OpenBrace && closed == 0;
        closed -= usize::from(*token == Token::OpenBrace && closed > 0);
        is_open
    });
    let Some(before) = open.map(|open| &tokens[..open]) else { return false };
    // The options of the statement can take several lines.
    let mut is_bracket = false;
    let start = before.iter().rposition(|(token, _)| {
        is_bracket = (is_bracket || *token == Token::CloseBracket) && *token != Token::OpenBracket;
        !is_bracket && matches!(token, Token::NewLine | Token::OpenBrace | Token::CloseBrace)
    });
    let opener = before.get(start.map_or(0, |start| start + 1));
    matches!(opener, Some((Token::Word(word), _)) if grammar.holds_fields(word))
}

/// Whether a member starts here. A `#` opens a comment, unless it is followed by a space and by what can only be a
/// member: a name alone, or its parentheses, or a type in one word.
fn starts_member(chars: &[char]) -> bool {
    match chars[0] {
        '#' => {
            let rest: String = chars[1..].iter().collect();
            let Some(member) = rest.strip_prefix(' ') else { return false };
            let member = member.split(" #").next().unwrap_or_default();
            let end = member.find(|c: char| !(c.is_alphanumeric() || c == '_')).unwrap_or(member.len());
            let (name, after) = (&member[..end], member[end..].trim_start());
            let is_type = |text: &str| {
                let text = text.split(" [").next().unwrap_or_default().trim_end_matches([' ', '}']);
                let words: Vec<&str> = text.split_whitespace().collect();
                let goes_on =
                    |word: &str| word.ends_with([',', '|', '&', '=', '<']) || word.starts_with(['|', '&', '=']);
                words.windows(2).all(|pair| goes_on(pair[0]) || goes_on(pair[1]))
            };
            !name.is_empty()
                && match after.chars().next() {
                    None | Some('(' | '[' | '}') => true,
                    Some(':') => is_type(&after[1..]),
                    _ => false,
                }
        }
        c => !c.is_whitespace() && c != '}',
    }
}

/// A member goes on until its options, the end of the block or a comment.
fn member_length(chars: &[char]) -> usize {
    let is_end = |&at: &usize| match chars[at] {
        '}' => true,
        '[' | '#' => chars[at - 1].is_whitespace(),
        _ => false,
    };
    let end = (1..chars.len()).find(is_end).unwrap_or(chars.len());
    let spaces = chars[..end].iter().rev().take_while(|c| c.is_whitespace()).count();
    end - spaces
}

/// Reads a text between double quotes, and tells how many characters it takes in the source.
fn text(chars: &[char], span: impl Fn(usize, usize) -> Span) -> Result<(Token, usize)> {
    let mut text = String::new();
    let mut i = 1;
    loop {
        match chars.get(i) {
            None => {
                return Err(Diagnostic::at(span(0, i), "this text is never closed")
                    .help("end it with a double quote on the same line"));
            }
            Some('"') => return Ok((Token::Text(text), i + 1)),
            Some('\\') => {
                let Some(&escaped @ ('"' | '\\')) = chars.get(i + 1) else {
                    return Err(Diagnostic::at(span(i, 1), "this backslash escapes nothing")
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
}

/// Reads what joins two names or two dates.
fn symbol(chars: &[char], follows_a_date: bool, span: impl Fn(usize) -> Span) -> Result<(Token, usize)> {
    if starts_with(chars, "->>") {
        return Ok((Token::Send, 3));
    }
    if let Some((symbol, dashed, both_ways)) = ARROWS.into_iter().find(|(symbol, ..)| starts_with(chars, symbol)) {
        return Ok((Token::Arrow { dashed, both_ways }, symbol.len()));
    }
    if let Some((symbol, right)) = REFUSED_ARROWS.into_iter().find(|(symbol, _)| starts_with(chars, symbol)) {
        return Err(Diagnostic::at(span(symbol.len()), format!("`{symbol}` is not a link"))
            .help(format!("a link is written `->`, or `{right}` when it is dashed")));
    }
    if starts_with(chars, "--") {
        return Ok((Token::Relation, 2));
    }
    if starts_with(chars, "..") {
        return Ok((Token::Range, 2));
    }
    if chars[0] == '.' {
        return Ok((Token::Word(".".to_owned()), 1));
    }
    Err(if follows_a_date {
        Diagnostic::at(span(1), "this does not join two dates").help("write `2026-01..2026-03`")
    } else {
        Diagnostic::at(span(1), "this is not a link").help("links are written `->`, `..>` (dashed), `<->` or `<..>`")
    })
}

/// What the author means by a character that the language does not have, from the habits of other tools.
fn habit(chars: &[char]) -> Option<&'static str> {
    Some(match chars[0] {
        '\'' | '`' | '“' | '”' | '„' | '«' | '»' | '‘' | '’' => {
            "texts are written between straight double quotes: `\"…\"`"
        }
        '/' | '%' => "a comment starts with `#`",
        ';' => "nothing ends a statement but the end of its line",
        '→' => "a link is written `->`",
        '=' if chars.get(1) == Some(&'>') => "a link is written `->`",
        '=' => "a value follows a colon: `[icon: lock]`",
        '|' => "a label follows the link between double quotes: `a -> b \"…\"`",
        _ => return None,
    })
}

/// The arrow of another tool that stands here. One that ends with a letter or a star has nothing glued to it.
fn notation(chars: &[char]) -> Option<(&'static str, &'static str)> {
    let is_whole = |symbol: &str| {
        let ends_alone = !symbol.ends_with(['o', '*']) || chars.get(symbol.len()).is_none_or(|c| c.is_whitespace());
        starts_with(chars, symbol) && ends_alone
    };
    NOTATIONS.iter().find_map(|(symbols, help)| Some((*symbols.iter().find(|symbol| is_whole(symbol))?, *help)))
}

fn starts_with(chars: &[char], prefix: &str) -> bool {
    prefix.chars().enumerate().all(|(i, c)| chars.get(i) == Some(&c))
}

fn word_length(chars: &[char]) -> usize {
    let goes_on = |at: usize| {
        (is_word(chars[at]) || is_time(chars, at))
            && !starts_with(&chars[at..], "->")
            && !starts_with(&chars[at..], "-->")
    };
    let length = (0..chars.len()).find(|&at| !goes_on(at)).unwrap_or(chars.len());
    length + parameters(&chars[length..])
}

/// Length of what completes the name of a type: `(12, 2)` in `numeric(12, 2)`, `[]` in `text[]`.
fn parameters(chars: &[char]) -> usize {
    let (close, holds): (char, fn(char) -> bool) = match chars.first() {
        Some('(') => (')', |_| true),
        // Anything but a size opens the options: `customer[highlight]`.
        Some('[') => (']', |c| c.is_ascii_digit()),
        _ => return 0,
    };
    let end = chars.iter().skip(1).position(|&c| !holds(c) || c == close);
    end.map(|end| end + 1).filter(|&end| chars[end] == close).map_or(0, |end| end + 1)
}

pub fn is_word(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | '-' | '/')
}

/// Whether this is `30` or `2.5`, and none of the other forms that Rust reads as a number.
fn is_decimal(word: &str) -> bool {
    word.bytes().all(|c| c.is_ascii_digit() || c == b'.') && word.parse::<f64>().is_ok()
}

pub fn is_number(word: &str) -> bool {
    word.starts_with(|c: char| c.is_ascii_digit())
}

/// Whether this is the colon of `14:30`.
fn is_time(chars: &[char], at: usize) -> bool {
    let is_digit = |at: usize| chars.get(at).is_some_and(char::is_ascii_digit);
    chars[at] == ':' && at > 0 && is_digit(at - 1) && is_digit(at + 1)
}

struct Reader {
    tokens: Vec<Spanned>,
    position: usize,
    /// Blocks that are open.
    depth: usize,
}

impl Reader {
    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.position).map(|(token, _)| token)
    }

    fn here(&self) -> Span {
        let at = self.position.min(self.tokens.len().saturating_sub(1));
        self.tokens.get(at).map_or(Span { line: 1, column: 1, length: 1 }, |(_, span)| *span)
    }

    fn next(&mut self) -> Option<Spanned> {
        self.position += 1;
        self.tokens.get(self.position - 1).cloned()
    }

    fn take(&mut self, token: &Token) -> bool {
        let found = self.peek() == Some(token);
        self.position += usize::from(found);
        found
    }

    fn skip_lines(&mut self) {
        while self.take(&Token::NewLine) {}
    }

    /// Reads up to a `}`, or to the end of the source.
    fn statements(&mut self) -> Result<Vec<Statement>> {
        let mut statements = Vec::new();
        loop {
            self.skip_lines();
            if matches!(self.peek(), None | Some(Token::CloseBrace)) {
                return Ok(statements);
            }
            statements.extend(self.statement()?.unchained()?);
        }
    }

    fn statement(&mut self) -> Result<Statement> {
        let span = self.here();
        let words = self.words()?;
        let here = self.here();
        let text = match self.peek().cloned() {
            Some(Token::Text(text)) => {
                self.position += 1;
                Some((text, here))
            }
            _ => None,
        };
        let options = if self.peek() == Some(&Token::OpenBracket) { self.options()? } else { Options::default() };
        let block = if self.take(&Token::OpenBrace) { Some(self.block(span)?) } else { None };
        let mut others = Vec::new();
        while block.is_some() && self.reaches_else() {
            others.push(self.other()?);
        }
        match self.peek() {
            None | Some(Token::NewLine | Token::CloseBrace) => {}
            Some(token) => return Err(misplaced(token, text.is_some(), self.here())),
        }
        Ok(Statement { words, text, options, block, others, span })
    }

    fn block(&mut self, opened: Span) -> Result<Vec<Statement>> {
        if self.depth == DEEPEST {
            return Err(Diagnostic::at(opened, format!("this is inside {DEEPEST} other blocks"))
                .help("no drawing shows so many levels: split it into several diagrams"));
        }
        self.depth += 1;
        let block = self.statements()?;
        self.depth -= 1;
        if self.take(&Token::CloseBrace) {
            return Ok(block);
        }
        Err(Diagnostic::at(opened, "this block is never closed")
            .help("add a `}` on its own line after its last statement"))
    }

    /// Goes to the `else` that follows a block, on the same line or on the next one.
    fn reaches_else(&mut self) -> bool {
        let lines = self.tokens[self.position..].iter().take_while(|(token, _)| *token == Token::NewLine).count();
        let token = |at: usize| self.tokens.get(self.position + lines + at).map(|(token, _)| token);
        let is_else = matches!(token(0), Some(Token::Word(word)) if word == ELSE)
            && matches!(token(1), Some(Token::Text(_) | Token::OpenBrace));
        self.position += if is_else { lines } else { 0 };
        is_else
    }

    fn other(&mut self) -> Result<Statement> {
        let span = self.here();
        self.position += 1;
        let here = self.here();
        let text = match self.peek().cloned() {
            Some(Token::Text(text)) => {
                self.position += 1;
                Some((text, here))
            }
            _ => None,
        };
        if !self.take(&Token::OpenBrace) {
            return Err(Diagnostic::at(self.here(), "expected `{`").help("such as `} else \"…\" {`"));
        }
        let block = Some(self.block(span)?);
        let words = Words { tokens: Vec::new(), position: 0, end: here };
        Ok(Statement { words, text, options: Options::default(), block, others: Vec::new(), span })
    }

    /// Reads everything that comes before the text, the options and the block.
    fn words(&mut self) -> Result<Words> {
        let start = self.position;
        loop {
            match self.peek() {
                Some(Token::Colon | Token::CloseBracket) => {
                    let is_link = self.tokens[start..self.position].iter().any(|(token, _)| token.is_link());
                    let is_colon = self.peek() == Some(&Token::Colon);
                    let character = if is_colon { ':' } else { ']' };
                    let error = Diagnostic::at(self.here(), format!("unexpected character `{character}`"));
                    return Err(match (is_colon, is_link) {
                        (true, true) => error.help("a label follows the link between double quotes: `a -> b \"…\"`"),
                        (true, false) => error.help("options are written between brackets: `[icon: browser]`"),
                        _ => error.help("options start with a `[`"),
                    });
                }
                None
                | Some(Token::NewLine | Token::Text(_) | Token::OpenBracket | Token::OpenBrace | Token::CloseBrace) => {
                    break;
                }
                Some(_) => self.position += 1,
            }
        }
        Ok(Words { tokens: self.tokens[start..self.position].to_vec(), position: 0, end: self.here() })
    }

    fn options(&mut self) -> Result<Options> {
        let open = self.here();
        self.position += 1;
        let mut settings = Vec::new();
        loop {
            self.skip_lines();
            let here = self.here();
            match self.next() {
                Some((Token::CloseBracket, _)) if settings.is_empty() => {
                    return Err(Diagnostic::at(open, "there is nothing between these brackets").help("remove them"));
                }
                Some((Token::CloseBracket, _)) => return Ok(Options(settings)),
                Some((Token::Word(name), span)) => {
                    let value = if self.take(&Token::Colon) { Some(self.value(&name)?) } else { None };
                    settings.push(Setting { name, span, value });
                }
                Some((Token::Text(_), _)) => {
                    return Err(Diagnostic::at(here, "this text has no name").help("write `[description: \"…\"]`"));
                }
                Some((Token::Count(_), _)) => {
                    return Err(Diagnostic::at(here, "this is not an option")
                        .help("in a `states` diagram, `[*]` is written `start` or `end`"));
                }
                None | Some((Token::OpenBrace | Token::CloseBrace, _)) => return Err(unclosed(open)),
                Some(_) => return Err(Diagnostic::at(here, "expected the name of an option")),
            }
            match self.peek() {
                Some(Token::Comma) => self.position += 1,
                Some(Token::NewLine | Token::CloseBracket) => {}
                None | Some(Token::OpenBrace | Token::CloseBrace) => return Err(unclosed(open)),
                Some(_) => {
                    let line = self.here().line;
                    let is_closed = (self.tokens[self.position..].iter().take_while(|(_, span)| span.line == line))
                        .any(|(token, _)| *token == Token::CloseBracket);
                    // Without its `]`, a line of options runs into the next statement.
                    return Err(if is_closed || line == open.line {
                        Diagnostic::at(self.here(), "expected a comma between two options")
                            .help("such as `[highlight, icon: browser]`")
                    } else {
                        unclosed(open)
                    });
                }
            }
        }
    }

    /// The value of an option. Words that touch each other are a single one: `1.0`.
    fn value(&mut self, name: &str) -> Result<Spanned> {
        let here = self.here();
        match self.peek().cloned() {
            Some(Token::Text(text)) => {
                self.position += 1;
                Ok((Token::Text(text), here))
            }
            Some(Token::Word(_) | Token::Count(_)) => {
                let (mut word, mut span) = (String::new(), Span { length: 0, ..here });
                while let Some((part, at)) = self.tokens.get(self.position).and_then(|(t, at)| Some((t.written()?, at)))
                    && (at.line, at.column) == (span.line, span.column + span.length)
                {
                    word.push_str(part);
                    span.length += at.length;
                    self.position += 1;
                }
                Ok((Token::Word(word), span))
            }
            _ => Err(Diagnostic::at(here, format!("expected the value of `{name}`"))),
        }
    }
}

fn unclosed(open: Span) -> Diagnostic {
    Diagnostic::at(open, "this bracket is never closed").help("add a `]` after the last option")
}

/// What stands after the part of the statement where it belongs.
fn misplaced(token: &Token, has_text: bool, span: Span) -> Diagnostic {
    match token {
        Token::Text(_) if has_text => {
            Diagnostic::at(span, "a statement has a single text").help("the others are options, such as `[tag: \"…\"]`")
        }
        Token::Text(_) => Diagnostic::at(span, "the text comes before the options"),
        Token::OpenBracket => {
            Diagnostic::at(span, "the options are already written").help("keep them in the same brackets")
        }
        _ => unexpected(span),
    }
}

/// The names that a link leads to and that the next one starts from: `b` in `a 1 -- * b 1 -- * c`.
fn joint(tokens: &[Spanned], link: usize, next: usize) -> Option<Range<usize>> {
    let is_name = |at: usize| matches!(&tokens[at].0, Token::Word(word) if !is_number(word));
    let start = (link + 1..next).find(|&at| is_name(at))?;
    let mut end = start + 1;
    while end + 1 < next && tokens[end].0 == Token::Comma && is_name(end + 1) {
        end += 2;
    }
    Some(start..end)
}

fn unexpected(span: Span) -> Diagnostic {
    Diagnostic::at(span, "nothing is expected here").help(
        "options go between brackets: `api \"Order API\" [icon: browser]`, and another statement goes on its own line",
    )
}

impl Token {
    pub fn is_link(&self) -> bool {
        matches!(self, Token::Arrow { .. } | Token::Send | Token::Relation)
    }

    /// How the token is written in a source.
    fn source(&self) -> String {
        match self {
            Token::Text(text) => quoted(text),
            &Token::Arrow { dashed, both_ways } => {
                let symbol = ARROWS.iter().find(|(_, dash, both)| (*dash, *both) == (dashed, both_ways));
                symbol.map_or("->", |(symbol, ..)| symbol).to_owned()
            }
            // `*` rather than `0..*`.
            Token::Count(symbol) => {
                let symbols = Count::ALL.into_iter().filter(|(_, other)| *other == count(symbol));
                symbols.map(|(symbol, _)| symbol).min_by_key(|symbol| symbol.len()).unwrap_or_default().to_owned()
            }
            Token::Send => "->>".to_owned(),
            Token::Relation => "--".to_owned(),
            other => other.written().unwrap_or_default().to_owned(),
        }
    }

    /// The characters of a word or of a count.
    fn written(&self) -> Option<&str> {
        match self {
            Token::Word(word) | Token::Member(word) => Some(word),
            Token::Count(symbol) => Some(symbol),
            _ => None,
        }
    }
}

fn count(symbol: &str) -> Count {
    Count::ALL.into_iter().find(|(known, _)| *known == symbol).map(|(_, count)| count).expect("a known symbol")
}

/// A text between its double quotes.
pub fn quoted(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

impl Statement {
    /// `a -> b -> c` is a way to write `a -> b` and `b -> c`: what reads the statements only knows single links.
    fn unchained(self) -> Result<Vec<Self>> {
        let tokens = &self.words.tokens;
        let links: Vec<usize> = (0..tokens.len()).filter(|&at| tokens[at].0.is_link()).collect();
        let joints: Option<Vec<Range<usize>>> = links.windows(2).map(|pair| joint(tokens, pair[0], pair[1])).collect();
        // A link that leads nowhere is explained by what reads it.
        let Some(joints) = joints.filter(|joints| !joints.is_empty()) else { return Ok(vec![self]) };
        if let Some((_, span)) = self.text {
            return Err(Diagnostic::at(span, "a chain of links has no label")
                .help("write the link that has one on its own line: `a -> b \"…\"`"));
        }
        let starts = std::iter::once(0).chain(joints.iter().map(|joint| joint.start));
        let ends = joints.iter().map(|joint| joint.end).chain([tokens.len()]);
        let link = |(start, end): (usize, usize)| {
            let after = tokens.get(end).map_or(self.words.end, |(_, span)| *span);
            let words = Words { tokens: tokens[start..end].to_vec(), position: 0, end: after };
            Self { words, span: tokens[start].1, ..self.clone() }
        };
        Ok(starts.zip(ends).map(link).collect())
    }

    /// The text of the statement, whose place is taken by nothing else.
    pub fn text(&mut self) -> Option<String> {
        self.text.take().map(|(text, _)| text)
    }

    pub fn expect_text(&mut self, what: &str) -> Result<Word> {
        let end = self.words.end;
        self.text.take().ok_or_else(|| {
            Diagnostic::at(end, format!("expected {what}")).help("texts are written between double quotes")
        })
    }

    /// Refuses what comes after the last expected word, and a block that nothing reads.
    pub fn end(&self) -> Result<()> {
        if self.words.peek().is_some() {
            return Err(unexpected(self.words.here()));
        }
        if let Some(other) = self.others.first() {
            return Err(Diagnostic::at(other.span, "`else` separates the cases of an `alt`"));
        }
        match self.block {
            Some(_) => Err(Diagnostic::at(self.span, "this statement cannot hold anything").help("remove its braces")),
            None => Ok(()),
        }
    }
}

/// Words of other tools, and the option that says the same here.
const OPTIONS: [(&str, &str); 13] = [
    ("begin", "start"),
    ("fk", "ref"),
    ("foreign", "ref"),
    ("important", "highlight"),
    ("length", "duration"),
    ("new", "added"),
    ("nullable", "null"),
    ("optional", "null"),
    ("pk", "key"),
    ("primary", "key"),
    ("references", "ref"),
    ("text", "description"),
    ("time", "duration"),
];

impl Options {
    /// Checks the name and the form of each option.
    pub fn check(&self, owner: &str, choices: &[Choice]) -> Result<()> {
        for (index, setting) in self.0.iter().enumerate() {
            let Setting { name, span, value } = setting;
            if self.is_listed(index, choices) {
                continue;
            }
            let Some(choice) = choices.iter().find(|choice| choice.name == name) else {
                let error = Diagnostic::at(*span, format!("`{name}` is not an option of {owner}"));
                let usual = OPTIONS.iter().find(|(known, _)| known == name).map(|(_, option)| *option);
                let usual = usual.filter(|option| choices.iter().any(|choice| choice.name == *option));
                return Err(match usual.or_else(|| closest(name, choices.iter().map(|choice| choice.name))) {
                    Some(close) => error.help(format!("did you mean `{close}`?")),
                    None if choices.is_empty() => error.help(format!("{owner} takes no option")),
                    None => {
                        let names: Vec<_> = choices.iter().map(|choice| format!("`{}`", choice.name)).collect();
                        error.help(format!("its options are {}", names.join(", ")))
                    }
                });
            };
            if self.0[..index].iter().any(|other| other.name == *name) {
                return Err(Diagnostic::at(*span, format!("`{name}` is given twice")).help("keep one of them"));
            }
            let example = || format!("write `[{}]`", choice.example());
            match (choice.value, value) {
                (Value::None, None)
                | (Value::Text, Some((Token::Text(_), _)))
                | (Value::Word(_) | Value::Name(_) | Value::Names(_), Some((Token::Word(_), _)))
                | (Value::WordOrText(_), Some(_)) => {}
                (Value::None, Some((_, at))) => {
                    return Err(Diagnostic::at(*at, format!("`{name}` has no value")).help(example()));
                }
                (_, None) => {
                    return Err(Diagnostic::at(*span, format!("`{name}` has no value")).help(example()));
                }
                (Value::Text, Some((_, at))) => {
                    return Err(Diagnostic::at(*at, format!("the value of `{name}` is a text"))
                        .help("texts are written between double quotes"));
                }
                (Value::OneOf(words), Some((Token::Word(word), at))) => {
                    if !words.contains(&word.as_str()) {
                        let words: Vec<_> = words.iter().map(|word| format!("`{word}`")).collect();
                        return Err(Diagnostic::at(*at, format!("`{name}` cannot be `{word}`"))
                            .help(format!("use {}", words.join(", "))));
                    }
                }
                (Value::Number(_), Some((value, at))) => {
                    if !matches!(value, Token::Word(word) if is_decimal(word)) {
                        return Err(Diagnostic::at(*at, format!("the value of `{name}` is a number")).help(example()));
                    }
                }
                (_, Some((_, at))) => {
                    return Err(Diagnostic::at(*at, format!("the value of `{name}` is a word"))
                        .help(format!("without quotes: `[{}]`", choice.example())));
                }
            }
        }
        Ok(())
    }

    /// Whether the option at `index` is one more name of the list that comes before it.
    fn is_listed(&self, index: usize, choices: &[Choice]) -> bool {
        let choice = |setting: &Setting| choices.iter().find(|choice| choice.name == setting.name);
        let is_name = |setting: &Setting| setting.value.is_none() && choice(setting).is_none();
        let opener = self.0[..index].iter().rfind(|setting| !is_name(setting));
        is_name(&self.0[index]) && opener.and_then(choice).is_some_and(|choice| matches!(choice.value, Value::Names(_)))
    }

    /// The names that an option lists.
    pub fn names(&self, name: &str, choices: &[Choice]) -> Vec<Word> {
        let Some(index) = self.0.iter().position(|setting| setting.name == name) else { return Vec::new() };
        let others = (index + 1..self.0.len()).take_while(|&other| self.is_listed(other, choices));
        let others = others.map(|other| (self.0[other].name.clone(), self.0[other].span));
        self.value(name).into_iter().chain(others).collect()
    }

    /// Each option as it is written, with its name.
    pub fn sources(&self) -> impl Iterator<Item = (&str, String)> {
        self.0.iter().map(|Setting { name, value, .. }| match value {
            Some((value, _)) => (name.as_str(), format!("{name}: {}", value.source())),
            None => (name.as_str(), name.clone()),
        })
    }

    fn find(&self, name: &str) -> Option<&Setting> {
        self.0.iter().find(|setting| setting.name == name)
    }

    /// Where the option is written.
    pub fn span(&self, name: &str) -> Option<Span> {
        self.find(name).map(|setting| setting.span)
    }

    pub fn has(&self, name: &str) -> bool {
        self.find(name).is_some()
    }

    /// The value of an option, without the difference between a word and a text.
    pub fn value(&self, name: &str) -> Option<Word> {
        match &self.find(name)?.value {
            Some((Token::Text(value) | Token::Word(value), span)) => Some((value.clone(), *span)),
            _ => None,
        }
    }

    pub fn text(&self, name: &str) -> Option<String> {
        self.value(name).map(|(text, _)| text)
    }

    pub fn number(&self, name: &str) -> Option<(f64, Span)> {
        let (value, span) = self.value(name)?;
        Some((value.parse().ok()?, span))
    }
}

/// A cursor over the words of a statement, and what joins them.
#[derive(Debug, Clone)]
pub struct Words {
    tokens: Vec<Spanned>,
    position: usize,
    /// Where the next word would be.
    end: Span,
}

impl Words {
    pub fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.position).map(|(token, _)| token)
    }

    /// Span of the next word, or of what follows the last one.
    pub fn here(&self) -> Span {
        self.tokens.get(self.position).map_or(self.end, |(_, span)| *span)
    }

    pub fn take(&mut self, token: &Token) -> bool {
        let found = self.peek() == Some(token);
        self.position += usize::from(found);
        found
    }

    /// Goes past what [`Words::peek`] shows.
    pub fn skip(&mut self) {
        self.position += 1;
    }

    pub fn word(&mut self) -> Option<Word> {
        let Some((Token::Word(word), span)) = self.tokens.get(self.position) else { return None };
        self.position += 1;
        Some((word.clone(), *span))
    }

    /// A name with everything that touches it: `release/1.2` is a single mistake, not three.
    pub fn whole_word(&mut self) -> Option<Word> {
        matches!(self.peek(), Some(Token::Word(_))).then(|| self.number())?
    }

    /// A number with its decimals: `12.5`, or `1`, that is a count on its own.
    pub fn number(&mut self) -> Option<Word> {
        let (mut word, mut span) = (String::new(), Span { length: 0, ..self.here() });
        while let Some((part, at)) = self.tokens.get(self.position).and_then(|(t, at)| Some((t.written()?, at)))
            && at.column == span.column + span.length
        {
            word.push_str(part);
            span.length += at.length;
            self.position += 1;
        }
        (!word.is_empty()).then_some((word, span))
    }

    pub fn arrow(&mut self) -> Option<(bool, bool)> {
        let Some(&Token::Arrow { dashed, both_ways }) = self.peek() else { return None };
        self.position += 1;
        Some((dashed, both_ways))
    }

    pub fn count(&mut self) -> Option<Count> {
        let Some(&Token::Count(symbol)) = self.peek() else { return None };
        self.position += 1;
        Some(count(symbol))
    }

    /// How many take part in a relation, as it is written: `1`, `0..*`, `2..5`.
    pub fn bounds(&mut self) -> Option<String> {
        let is_bound = |token: &Token| match token {
            Token::Word(word) => word.bytes().all(|b| b.is_ascii_digit()),
            token => matches!(token, Token::Count(_)),
        };
        let token = |at: usize| self.tokens.get(self.position + at).map(|(token, _)| token);
        let first = token(0).filter(|token| is_bound(token))?.written()?.to_owned();
        let last = token(2).filter(|last| token(1) == Some(&Token::Range) && is_bound(last)).and_then(Token::written);
        let (bounds, length) = last.map_or((first.clone(), 1), |last| (format!("{first}..{last}"), 3));
        self.position += length;
        Some(bounds)
    }

    pub fn member(&mut self) -> Option<Word> {
        let Some((Token::Member(member), span)) = self.tokens.get(self.position) else { return None };
        self.position += 1;
        Some((member.clone(), *span))
    }

    /// `a, b, c`.
    pub fn names(&mut self, what: &str) -> Result<Vec<Word>> {
        let mut names = vec![self.expect(what)?];
        while self.take(&Token::Comma) {
            names.push(self.expect("another element after the comma")?);
        }
        Ok(names)
    }

    /// Everything between two names, as it is written: `->`, `1 -- *`.
    pub fn symbol(&mut self) -> String {
        let rest = self.tokens[self.position..].iter().map(|(token, _)| token);
        let symbol: Vec<String> =
            rest.take_while(|token| !matches!(token, Token::Word(_))).map(Token::source).collect();
        self.position += symbol.len();
        symbol.join(" ")
    }

    pub fn expect(&mut self, what: &str) -> Result<Word> {
        let here = self.here();
        self.word().ok_or_else(|| Diagnostic::at(here, format!("expected {what}")))
    }

    /// Whether the statement joins names instead of declaring one.
    pub fn is_link(&self) -> bool {
        self.tokens.iter().any(|(token, _)| token.is_link())
            || matches!(self.tokens.get(1), Some((Token::Comma | Token::Count(_), _)))
    }
}
