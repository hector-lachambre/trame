//! The resolved diagram: what the author wrote, with every reference checked.

use crate::diagnostic::Span;
use crate::graph::Flow;
use crate::kinds::Kind;
use crate::kinds::gantt::Plan;
use crate::kinds::git_graph::History;
use crate::kinds::quadrant::Quadrant;
use crate::quantity::Quantity;
use crate::source::Word;
use crate::time::calendar::Dates;
use crate::words::Language;

pub type NodeId = usize;
pub type GroupId = usize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LinkStyle {
    /// Rounded right angles.
    #[default]
    Orthogonal,
    /// Elastic curves relaxed between the obstacles.
    Curved,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stroke {
    Solid,
    Dashed,
    Dotted,
}

/// A preset group: its keyword, the title it takes when the author gives none, and its look.
#[derive(Debug, PartialEq, Eq)]
pub struct Frame {
    pub keyword: &'static str,
    pub title: &'static str,
    /// The colour of the text when there is none.
    pub color: Option<&'static str>,
    pub stroke: Stroke,
    pub icon: Option<&'static str>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Service,
    Step,
    Store,
    Queue,
    Person,
    External,
    Decision,
    Event,
    /// Anything in an AWS diagram: an icon, with its name underneath.
    Icon,
    /// A table of a data model, with its fields.
    Entity,
    /// A class, an interface or an enumeration, with its members.
    Class,
    /// What lasts, in a timeline.
    Period,
    /// A step in the life of an object.
    State,
    /// What a layer is made of.
    Component,
    /// What a quadrant holds: an item, an axis or a quarter.
    Item,
    /// What a schedule holds: what lasts, and what takes no time.
    Task,
    Milestone,
    /// Where this life starts and ends. Links name them, nothing declares them.
    Start,
    End,
}

impl Role {
    /// Whether it is a small disc, that a link can only touch in the middle of a side.
    pub fn is_disc(self) -> bool {
        matches!(self, Role::Start | Role::End)
    }

    /// Whether a path starts or ends there.
    pub fn is_terminal(self) -> bool {
        self == Role::Event || self.is_disc()
    }
}

/// What happens to an element, a group or a link from one version of a diagram to the next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    Added,
    Removed,
    Changed,
}

impl Change {
    pub const ALL: [(&'static str, Change); 3] =
        [("added", Change::Added), ("removed", Change::Removed), ("changed", Change::Changed)];

    pub fn name(self) -> &'static str {
        Self::ALL.iter().find(|(_, change)| *change == self).map_or("", |(name, _)| name)
    }
}

#[derive(Debug, Clone)]
pub struct Node {
    pub name: String,
    pub role: Role,
    pub title: String,
    pub description: Option<String>,
    pub icon: Option<String>,
    pub highlighted: bool,
    /// Nothing when it stays the same.
    pub change: Option<Change>,
    /// What an entity is made of.
    pub fields: Vec<Field>,
    /// What a class is made of.
    pub class: Option<Class>,
    /// The relation of an entity with itself.
    pub own_relation: Option<Edge>,
    /// The transitions of a state to itself.
    pub loops: Vec<Edge>,
    /// What the text around the diagram calls it by, in a kind that numbers its steps.
    pub number: Option<usize>,
    pub parent: Option<GroupId>,
    /// The element that holds this one between its braces, in a kind that nests them.
    pub holder: Option<NodeId>,
    pub span: Span,
}

impl Node {
    pub fn new(name: String, role: Role, title: String, span: Span) -> Self {
        Self {
            name,
            role,
            title,
            description: None,
            icon: None,
            highlighted: false,
            change: None,
            fields: Vec::new(),
            class: None,
            own_relation: None,
            loops: Vec::new(),
            number: None,
            parent: None,
            holder: None,
            span,
        }
    }
}

/// A line of an entity.
#[derive(Debug, Clone)]
pub struct Field {
    pub name: String,
    pub kind: Option<String>,
    pub key: bool,
    pub unique: bool,
    pub null: bool,
    /// Whether it holds the key of another entity.
    pub foreign: bool,
    pub change: Option<Change>,
    pub span: Span,
}

/// The content of a class, an interface or an enumeration.
#[derive(Debug, Clone, Default)]
pub struct Class {
    /// What it is when it is not a class: `interface`.
    pub stereotype: Option<&'static str>,
    pub is_abstract: bool,
    /// The values of an enumeration.
    pub literals: Vec<String>,
    pub attributes: Vec<Member>,
    pub operations: Vec<Member>,
}

/// An attribute or an operation of a class.
#[derive(Debug, Clone)]
pub struct Member {
    /// `+`, `-`, `#` or `~`.
    pub visibility: Option<char>,
    pub name: String,
    /// Only an operation has some, even when there are none of them.
    pub parameters: Option<Vec<Parameter>>,
    pub kind: Option<String>,
    pub is_abstract: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Parameter {
    pub name: String,
    pub kind: Option<String>,
}

/// The symbol at one end of a link.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tip {
    /// The parent of a class, or the interface it implements.
    Triangle,
    /// The whole in a composition, then in an aggregation.
    FilledDiamond,
    HollowDiamond,
    /// Two strokes.
    Open,
}

/// What stands at one end of a link: its symbol, how many take part, and what they are called.
#[derive(Debug, Clone, Default)]
pub struct End {
    pub tip: Option<Tip>,
    pub bounds: Option<String>,
    pub role: Option<String>,
}

impl End {
    pub fn with(tip: Tip) -> Self {
        Self { tip: Some(tip), ..Self::default() }
    }
}

/// How many instances of an entity take part in a relation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Count {
    One,
    ZeroOrOne,
    ZeroOrMany,
    OneOrMany,
}

impl Count {
    pub const ALL: [(&'static str, Count); 5] = [
        ("0..1", Count::ZeroOrOne),
        ("0..*", Count::ZeroOrMany),
        ("1..*", Count::OneOrMany),
        ("1", Count::One),
        ("*", Count::ZeroOrMany),
    ];
}

/// The counts at both ends of a link between entities.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Relation {
    pub from: Count,
    pub to: Count,
}

#[derive(Debug, Clone)]
pub struct Group {
    pub name: String,
    pub title: String,
    /// The preset it follows, in an AWS diagram.
    pub frame: Option<&'static Frame>,
    pub change: Option<Change>,
    /// Shown with the title of a lane.
    pub icon: Option<String>,
    /// Shown with the name of a layer.
    pub description: Option<String>,
    pub highlighted: bool,
    /// Its rank from the lowest one, in a kind that numbers its layers.
    pub number: Option<usize>,
    pub parent: Option<GroupId>,
    pub span: Span,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Endpoint {
    Node(NodeId),
    Group(GroupId),
}

#[derive(Debug, Clone)]
pub struct Edge {
    pub from: Endpoint,
    pub to: Endpoint,
    pub label: Option<String>,
    pub dashed: bool,
    pub both_ways: bool,
    /// A message whose sender does not wait for an answer.
    pub asynchronous: bool,
    pub relation: Option<Relation>,
    /// How much goes through it.
    pub quantity: Option<Quantity>,
    /// What stands at both ends, in a kind whose links do not all end the same way.
    pub ends: Option<Box<[End; 2]>>,
    pub change: Option<Change>,
    /// The same as for an element, in a kind that numbers its links.
    pub number: Option<usize>,
    pub span: Span,
}

impl Edge {
    /// Whether the link shows the sign of its change without a text.
    pub fn has_bare_sign(&self) -> bool {
        self.change.is_some() && self.label.is_none() && self.number.is_none()
    }

    /// A plain link, whose ends are not known yet.
    pub fn new(span: Span) -> Self {
        Self {
            from: Endpoint::Node(0),
            to: Endpoint::Node(0),
            label: None,
            dashed: false,
            both_ways: false,
            asynchronous: false,
            relation: None,
            quantity: None,
            ends: None,
            change: None,
            number: None,
            span,
        }
    }

    /// Whether this symbol is drawn at its second end.
    pub fn points_with(&self, tip: Tip) -> bool {
        self.ends.as_deref().is_some_and(|[_, end]| end.tip == Some(tip))
    }
}

/// One row of a sequence diagram.
#[derive(Debug, Clone)]
pub enum Step {
    Message(Edge),
    Section(String),
    /// The start of a fragment, and the condition its messages depend on.
    Open(Operator, String),
    /// The start of the other case of an `alt`.
    Else(String),
    Close,
}

/// What a combined fragment of a sequence does with its messages.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Operator {
    Alt,
    Opt,
    Loop,
}

impl Operator {
    pub const ALL: [(&'static str, Operator); 3] =
        [("alt", Operator::Alt), ("opt", Operator::Opt), ("loop", Operator::Loop)];

    pub fn name(self) -> &'static str {
        Self::ALL.iter().find(|(_, operator)| *operator == self).map_or("", |(name, _)| name)
    }
}

/// A part of a timeline: its events and its periods, in the order of the source.
#[derive(Debug, Clone)]
pub struct Section {
    /// Missing for what stands outside of the sections.
    pub title: Option<String>,
    pub entries: Vec<(NodeId, Dates)>,
}

/// A part of a process, across its lanes: the elements that go through it.
#[derive(Debug, Clone)]
pub struct Phase {
    pub title: String,
    pub nodes: Vec<NodeId>,
}

/// Cells covered by a node, both bounds included.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Cells {
    pub left: usize,
    pub right: usize,
    pub top: usize,
    pub bottom: usize,
}

impl Cells {
    pub fn single(column: usize, row: usize) -> Self {
        Self { left: column, right: column, top: row, bottom: row }
    }

    pub fn union(self, other: Cells) -> Cells {
        Cells {
            left: self.left.min(other.left),
            right: self.right.max(other.right),
            top: self.top.min(other.top),
            bottom: self.bottom.max(other.bottom),
        }
    }

    pub fn intersects(self, other: Cells) -> bool {
        self.left <= other.right && other.left <= self.right && self.top <= other.bottom && other.top <= self.bottom
    }
}

#[derive(Debug, Clone, Default)]
pub struct Legend {
    pub highlight: Option<String>,
    pub dashed: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Diagram {
    pub kind: &'static Kind,
    /// Whether it shows what changes between two versions.
    pub delta: bool,
    pub title: String,
    pub subtitle: Option<String>,
    pub theme: Option<String>,
    pub language: Language,
    /// The unit of its quantities, written after each of them.
    pub unit: Option<String>,
    pub links: LinkStyle,
    /// Its first day, as the author writes it.
    pub start: Option<Word>,
    /// The way it is read, when the author says so.
    pub flow: Option<Flow>,
    pub nodes: Vec<Node>,
    pub groups: Vec<Group>,
    pub steps: Vec<Step>,
    /// What a timeline is made of.
    pub sections: Vec<Section>,
    /// The phases of a process, in their order.
    pub phases: Vec<Phase>,
    pub legend: Legend,
    /// Cells of each node, when the author wrote a `grid`.
    pub grid: Option<Vec<Cells>>,
    /// The branches and the commits of a git graph.
    pub history: History,
    /// The axes, the quarters and the items of a quadrant.
    pub quadrant: Quadrant,
    /// The tasks and the milestones of a schedule.
    pub plan: Plan,
}

impl Diagram {
    /// How scarce the room is: 0 up to 10 elements, 1 from 22 on.
    pub fn crowding(&self) -> f64 {
        ((self.nodes.len() as f64 - 10.0) / 12.0).clamp(0.0, 1.0)
    }

    /// Whether its steps or its links have a number.
    pub fn is_numbered(&self) -> bool {
        self.nodes.iter().any(|node| node.number.is_some()) || self.edges().any(|edge| edge.number.is_some())
    }

    /// Whether something leads to an element, and nothing leaves it.
    pub fn is_final(&self, node: NodeId) -> bool {
        let own = Endpoint::Node(node);
        self.edges().any(|edge| edge.to == own) && self.edges().all(|edge| edge.from != own)
    }

    pub fn edges(&self) -> impl Iterator<Item = &Edge> {
        self.steps.iter().filter_map(|step| match step {
            Step::Message(edge) => Some(edge),
            Step::Section(_) | Step::Open(..) | Step::Else(_) | Step::Close => None,
        })
    }

    /// The links that lead from an element to itself, which the engine draws apart.
    pub fn own_links(&self) -> impl Iterator<Item = &Edge> {
        self.nodes.iter().flat_map(|node| node.own_relation.iter().chain(&node.loops))
    }

    /// Whether `group` holds the node, directly or through nested groups.
    /// Levels of groups nested in a group: 0 for a group that only holds elements.
    pub fn group_height(&self, group: GroupId) -> usize {
        let depth = |group: GroupId| self.ancestors(Some(group)).count();
        let nested = (0..self.groups.len()).filter(|&g| self.ancestors(Some(g)).any(|ancestor| ancestor == group));
        nested.map(|g| depth(g) - depth(group)).max().unwrap_or(0)
    }

    pub fn group_contains(&self, group: GroupId, node: NodeId) -> bool {
        self.ancestors(self.nodes[node].parent).any(|ancestor| ancestor == group)
    }

    /// The group itself, then each group around it.
    pub fn ancestors(&self, group: Option<GroupId>) -> impl Iterator<Item = GroupId> + '_ {
        std::iter::successors(group, |&g| self.groups[g].parent)
    }

    pub fn group_depth(&self, group: GroupId) -> usize {
        self.ancestors(Some(group)).count() - 1
    }
}
