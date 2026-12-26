//! What each kind of diagram says about its language: its statements, their options and what its links mean.

use crate::diagnostic::{Result, Span};
use crate::model::{Diagram, Edge, Frame, Group, Role};
use crate::parser::{self, Builder};
use crate::source::{Choice, Statement, Value};
use crate::words::Language;

pub const DESCRIPTION: Choice = Choice::text("description", "A second line under the title, smaller");
pub const ICON: Choice = Choice::word(
    "icon",
    "browser",
    "An icon of the built-in set, or one of AWS as in `aws/lambda`. `none` removes the usual one",
);
pub const HIGHLIGHT: Choice = Choice::flag("highlight", "The one thing the reader should see first");
/// The element that a field points to, which draws a link.
pub const REF: Choice =
    Choice::name("ref", "customer", "Makes the field a foreign key to this entity, and draws the relation");

pub const SUBTITLE: Choice = Choice::text("subtitle", "A line under the title of the diagram");
/// The language of the words that the drawing adds: dates, headers and legends.
pub const LANGUAGE: Choice = Choice::one_of(
    "language",
    Language::CODES,
    "The language of the words that the drawing adds: dates, headers and legends. `en` by default",
);
pub const THEME: Choice = Choice {
    name: "theme",
    value: Value::WordOrText("dark"),
    help: "The colours: `light` by default, `dark`, or the path of a TOML file between quotes",
};
/// The first day of what the diagram shows.
pub const START: Choice =
    Choice::word("start", "2027-03-01", "The first day of the schedule. Without it, the days are only counted");
/// What the quantities of the links count.
pub const UNIT: Choice = Choice::text("unit", "The unit of the quantities");
pub const LINKS: Choice =
    Choice::one_of("links", &["curved", "orthogonal"], "The shape of the links: curves, or right angles by default");
/// The way the diagram is read, for a kind that can choose.
pub const DIRECTION: Choice = Choice::one_of(
    "direction",
    &["down", "right"],
    "The way the diagram is read. The compiler chooses it without this option",
);
pub const LEGEND_DASHED: Choice = Choice::text("legend-dashed", "What the dashed links mean");
pub const LEGEND_HIGHLIGHT: Choice = Choice::text("legend-highlight", "What the highlight means");
/// Shows two versions of the same diagram: `added`, `removed` and `changed` become options of everything it holds.
pub const DELTA: Choice = Choice::flag(
    "delta",
    "Shows two versions in one drawing: what the diagram holds can be `added`, `removed` or `changed`",
);

/// Numbers the steps or the links, whichever the kind has.
pub const NUMBERED: Choice =
    Choice::flag("numbered", "Writes a number on each step, link or layer, that a page can refer to");

/// Words of other tools, and the statement that says the same here.
const SYNONYMS: [(&str, &str); 30] = [
    ("action", "step"),
    ("activity", "step"),
    ("actor", "person"),
    ("api", "service"),
    ("bucket", "store"),
    ("cache", "store"),
    ("child", "node"),
    ("cluster", "group"),
    ("component", "service"),
    ("condition", "decision"),
    ("database", "store"),
    ("datastore", "store"),
    ("db", "store"),
    ("end", "event"),
    ("final", "end"),
    ("initial", "start"),
    ("leaf", "node"),
    ("node", "service"),
    ("participant", "service"),
    ("process", "step"),
    ("root", "node"),
    ("server", "service"),
    ("start", "event"),
    ("subgraph", "group"),
    ("system", "service"),
    ("table", "entity"),
    ("task", "step"),
    ("terminator", "event"),
    ("topic", "queue"),
    ("user", "person"),
];

/// The statement that people may look for under `word`.
pub fn synonym(word: &str) -> Option<&'static str> {
    SYNONYMS.iter().find(|(known, _)| *known == word).map(|(_, statement)| *statement)
}

/// The language of a kind.
#[derive(Debug)]
pub struct Grammar {
    /// Other names of the kind, in lower case and without hyphens, that lead to it in a message.
    pub aliases: &'static [&'static str],
    /// The options of the diagram itself, on its first line.
    pub options: &'static [Choice<'static>],
    pub keywords: &'static [&'static [Keyword]],
    /// What reads a link, and its options. Nothing when the kind has no links.
    pub link: Option<(Read, &'static [Choice<'static>])>,
    /// Whether an element holds others between its braces.
    pub is_nested: bool,
    /// The options of a field, for a kind whose elements hold some between their braces.
    pub fields: &'static [Choice<'static>],
    /// Whether these fields are the members of a class, written as in UML: `+ total(): Money`.
    pub has_members: bool,
    /// Whether the names are those of a program, drawn as they are written: `OrderLine`.
    pub has_identifiers: bool,
    /// What to write instead of a statement that this kind does not have.
    pub hints: &'static [(&'static str, &'static str)],
    /// The words that stand for the start and the end in the links. Nothing declares them.
    pub discs: &'static [(&'static str, Role)],
    /// What a link from an element to itself becomes.
    pub own_link: OwnLink,
    /// Whether the same link can come back, since each one has its place in the source.
    pub is_ordered: bool,
    /// Whether its groups stand on each other: their order says something, and one can hold nothing.
    pub is_stacked: bool,
    /// Checks that an element or a group can stand in the group that is open: its keyword, its name, this group.
    pub check_place: fn(&str, &str, Option<&Group>, Span) -> Result<()>,
    pub check_link: fn(&Diagram, &Edge) -> Result<()>,
    pub check_grid: fn(&Diagram, Span) -> Result<()>,
    /// Checks the whole diagram, once each of its links is right.
    pub check: fn(&Diagram) -> Result<()>,
    /// Completes the diagram at the end of the source, before its links are looked up.
    pub finish: fn(&mut Builder) -> Result<()>,
}

pub type Read = fn(&mut Builder, Statement) -> Result<()>;

/// A statement, and the word that opens it.
#[derive(Debug, Clone, Copy)]
pub struct Keyword {
    pub word: &'static str,
    /// What it adds to the diagram, for an editor.
    pub help: &'static str,
    /// How it is written, for a statement that the kind reads itself.
    pub example: &'static str,
    pub options: &'static [Choice<'static>],
    pub meaning: Meaning,
    pub names: Names,
    /// The statement whose names are options too, each with a number: `axis effort` gives `[effort: 30]`.
    pub measures: Option<&'static str>,
}

impl Keyword {
    /// How the statement is written.
    pub fn usage(&self) -> String {
        match self.meaning {
            Meaning::Element(..) => format!("{} name \"Title\"", self.word),
            Meaning::Group(_) => format!("{} name \"Title\" {{ … }}", self.word),
            Meaning::Grid => format!("{} {{ … }}", self.word),
            Meaning::Own(_) => self.example.to_owned(),
        }
    }

    /// Its options, with those that take the names of its `measures`.
    pub fn choices<'a>(&self, measures: impl IntoIterator<Item = &'a str>) -> Vec<Choice<'a>> {
        let measures = measures.into_iter().filter(|_| self.measures.is_some());
        self.options
            .iter()
            .copied()
            .chain(measures.map(|name| Choice::number(name, "50", "The place on this axis, from 0 to 100")))
            .collect()
    }
}

/// What an editor has to know about the names of a statement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Names {
    /// There is none: something else follows the keyword, as the date of an event.
    None,
    /// The word after the keyword is a new name, if there is one.
    Declares,
    /// The word after the keyword is a name that another statement declares, as the branch of a commit.
    Refers,
    /// The block holds names, as a grid does.
    Lists,
}

#[derive(Debug, Clone, Copy)]
pub enum Meaning {
    Element(Role, Icon),
    /// What gathers elements, with its preset look.
    Group(Option<&'static Frame>),
    Grid,
    /// Anything else, that the kind reads itself.
    Own(Read),
}

/// The icon of an element that names none.
#[derive(Debug, Clone, Copy)]
pub enum Icon {
    None,
    Default(&'static str),
    /// It has to name one: how to find it.
    Required(&'static str),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OwnLink {
    Refused,
    /// A link like the others.
    Kept,
    /// A loop beside the element.
    Loop,
}

const ELEMENT: &[Choice] = &[DESCRIPTION, ICON, HIGHLIGHT];

pub const fn element(word: &'static str, role: Role, icon: Icon, help: &'static str) -> Keyword {
    let meaning = Meaning::Element(role, icon);
    Keyword { word, help, example: "", options: ELEMENT, meaning, names: Names::Declares, measures: None }
}

/// A statement that the kind reads itself, with the way to write it.
pub const fn own(
    word: &'static str,
    example: &'static str,
    help: &'static str,
    options: &'static [Choice<'static>],
    read: Read,
) -> Keyword {
    Keyword { word, help, example, options, meaning: Meaning::Own(read), names: Names::Declares, measures: None }
}

/// A statement about an element that another one declares.
pub const fn about(
    word: &'static str,
    example: &'static str,
    help: &'static str,
    options: &'static [Choice<'static>],
    read: Read,
) -> Keyword {
    Keyword { names: Names::Refers, ..own(word, example, help, options, read) }
}

pub const SERVICE: Keyword = element(
    "service",
    Role::Service,
    Icon::Default("service"),
    "Something that runs: an application, an API, a worker",
);
/// Its shape already says what it is.
pub const STORE: Keyword =
    element("store", Role::Store, Icon::None, "Where data is kept: a database, a bucket, a cache");
pub const QUEUE: Keyword =
    element("queue", Role::Queue, Icon::Default("queue"), "Messages that wait: a queue, a topic, a stream");
pub const PERSON: Keyword =
    element("person", Role::Person, Icon::Default("person"), "Someone who takes part, or a group of people");
pub const EXTERNAL: Keyword =
    element("external", Role::External, Icon::Default("external"), "A system of someone else");
pub const STEP: Keyword = element("step", Role::Step, Icon::None, "Something that is done");
pub const DECISION: Keyword =
    element("decision", Role::Decision, Icon::None, "A question. The label of each link that leaves it is an answer");
pub const EVENT: Keyword = element("event", Role::Event, Icon::None, "What starts or ends the process");

pub const GROUP: Keyword = Keyword {
    word: "group",
    help: "A frame around the elements between its braces. It can hold other groups",
    example: "",
    options: &[],
    meaning: Meaning::Group(None),
    names: Names::Declares,
    measures: None,
};
pub const GRID: Keyword = Keyword {
    word: "grid",
    help: "The cell of each element, instead of the composition of the compiler. `.` is an empty cell, and a repeated name stretches the element",
    example: "",
    options: &[],
    meaning: Meaning::Grid,
    names: Names::Lists,
    measures: None,
};
/// For the kinds whose elements stand in lanes.
pub const PHASE: Keyword = Keyword {
    names: Names::Lists,
    ..own(
        "phase",
        "phase \"Title\" { step-one step-two }",
        "A part of the process, with the elements it goes through",
        &[],
        parser::phase,
    )
};

impl Grammar {
    /// Elements in groups and links between them, on which a kind builds its own.
    pub const GRAPH: Grammar = Grammar {
        aliases: &[],
        options: &[SUBTITLE, LANGUAGE, THEME, LINKS, LEGEND_DASHED, LEGEND_HIGHLIGHT],
        keywords: &[],
        link: Some((parser::link, &[])),
        is_nested: false,
        fields: &[],
        has_members: false,
        has_identifiers: false,
        hints: &[],
        discs: &[],
        own_link: OwnLink::Refused,
        is_ordered: false,
        is_stacked: false,
        check_place: |_, _, _, _| Ok(()),
        check_link: |_, _| Ok(()),
        check_grid: |_, _| Ok(()),
        check: |_| Ok(()),
        finish: |_| Ok(()),
    };

    pub fn keywords(&self) -> impl Iterator<Item = &'static Keyword> {
        self.keywords.iter().copied().flatten()
    }

    pub fn keyword(&self, word: &str) -> Option<&'static Keyword> {
        self.keywords().find(|keyword| keyword.word == word)
    }

    /// The statement that gives options to others.
    pub fn measures(&self) -> Option<&'static str> {
        self.keywords().find_map(|keyword| keyword.measures)
    }

    /// Whether the block that this word opens holds fields.
    pub fn holds_fields(&self, word: &str) -> bool {
        !self.fields.is_empty() && self.keyword(word).is_some_and(|keyword| matches!(keyword.meaning, Meaning::Own(_)))
    }

    /// The words that declare an element.
    pub fn elements(&self) -> impl Iterator<Item = &'static str> {
        self.keywords()
            .filter(|keyword| matches!(keyword.meaning, Meaning::Element(..) | Meaning::Own(_)))
            .map(|keyword| keyword.word)
    }

    /// What gathers elements.
    pub fn group_word(&self) -> &'static str {
        self.keywords().find(|keyword| matches!(keyword.meaning, Meaning::Group(_))).map_or("group", |k| k.word)
    }

    pub fn has_grid(&self) -> bool {
        self.keywords().any(|keyword| matches!(keyword.meaning, Meaning::Grid))
    }

    pub fn disc(&self, word: &str) -> Option<Role> {
        self.discs.iter().find(|(name, _)| *name == word).map(|(_, role)| *role)
    }
}
