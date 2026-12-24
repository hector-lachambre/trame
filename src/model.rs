//! The resolved diagram: what the author wrote, with every reference checked.

use crate::aws::Frame;
use crate::diagnostic::Span;
use crate::git_graph::History;
use crate::timeline::calendar::Dates;

pub type NodeId = usize;
pub type GroupId = usize;

/// What a diagram is about. Each kind has its vocabulary, its look and its idea of a good composition.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiagramKind {
    Architecture,
    /// What changes between two versions of an architecture.
    ArchitectureDelta,
    Flowchart,
    Aws,
    Sequence,
    Entities,
    Timeline,
    GitGraph,
    States,
    Swimlane,
}

impl DiagramKind {
    pub const ALL: [(&'static str, DiagramKind); 10] = [
        ("architecture", DiagramKind::Architecture),
        ("architecture-delta", DiagramKind::ArchitectureDelta),
        ("flowchart", DiagramKind::Flowchart),
        ("aws", DiagramKind::Aws),
        ("sequence", DiagramKind::Sequence),
        ("entities", DiagramKind::Entities),
        ("timeline", DiagramKind::Timeline),
        ("git-graph", DiagramKind::GitGraph),
        ("states", DiagramKind::States),
        ("swimlane", DiagramKind::Swimlane),
    ];

    pub fn parse(word: &str) -> Option<Self> {
        Self::ALL.iter().find(|(name, _)| *name == word).map(|(_, kind)| *kind)
    }

    pub fn name(self) -> &'static str {
        Self::ALL.iter().find(|(_, kind)| *kind == self).map_or("", |(name, _)| name)
    }

    /// The roles an element can have.
    pub fn roles(self) -> &'static [Role] {
        use Role::*;
        match self {
            Self::Architecture | Self::ArchitectureDelta | Self::Sequence => &[Service, Store, Queue, Person, External],
            Self::Flowchart => &[Step, Decision, Event, Store, Person, External],
            Self::Aws => &[Service, Person, External],
            Self::Entities => &[Entity],
            Self::Timeline => &[Event, Period],
            Self::GitGraph => &[],
            Self::States => &[State],
            Self::Swimlane => &[Step, Decision, Event, Store],
        }
    }

    /// What gathers elements.
    pub fn group_word(self) -> &'static str {
        if self == Self::Swimlane { "lane" } else { "group" }
    }
}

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
    /// What lasts, in a timeline.
    Period,
    /// A step in the life of an object.
    State,
    /// Where this life starts and ends. Links name them, nothing declares them.
    Start,
    End,
}

impl Role {
    pub const ALL: [(&'static str, Role); 11] = [
        ("service", Role::Service),
        ("step", Role::Step),
        ("store", Role::Store),
        ("queue", Role::Queue),
        ("person", Role::Person),
        ("external", Role::External),
        ("decision", Role::Decision),
        ("event", Role::Event),
        ("entity", Role::Entity),
        ("period", Role::Period),
        ("state", Role::State),
    ];

    pub fn parse(word: &str) -> Option<Role> {
        Self::ALL.iter().find(|(name, _)| *name == word).map(|(_, role)| *role)
    }

    pub fn name(self) -> &'static str {
        Self::ALL.iter().find(|(_, role)| *role == self).map_or("", |(name, _)| name)
    }

    /// The icon a role carries when the author names none.
    pub fn default_icon(self) -> Option<&'static str> {
        match self {
            Role::Service => Some("service"),
            Role::Store => Some("store"),
            Role::Queue => Some("queue"),
            Role::Person => Some("person"),
            Role::External => Some("external"),
            Role::Step | Role::Decision | Role::Event | Role::Icon | Role::Entity | Role::Period | Role::State => None,
            Role::Start | Role::End => None,
        }
    }

    /// Whether it is a small disc, that a link can only touch in the middle of a side.
    pub fn is_disc(self) -> bool {
        matches!(self, Role::Start | Role::End)
    }
}

/// What happens to an element, a group or a link from one version of an architecture to the next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    Added,
    Removed,
    Changed,
}

impl Change {
    pub const ALL: [(&'static str, Change); 3] =
        [("added", Change::Added), ("removed", Change::Removed), ("changed", Change::Changed)];

    pub fn parse(word: &str) -> Option<Self> {
        Self::ALL.iter().find(|(name, _)| *name == word).map(|(_, change)| *change)
    }

    pub fn name(self) -> &'static str {
        Self::ALL.iter().find(|(_, change)| *change == self).map_or("", |(name, _)| name)
    }

    /// What the legend calls it.
    pub fn meaning(self) -> &'static str {
        match self {
            Self::Added => "Added",
            Self::Removed => "Removed",
            Self::Changed => "Changed",
        }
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
    /// The relation of an entity with itself.
    pub own_relation: Option<Relation>,
    /// The transitions of a state to itself.
    pub loops: Vec<Edge>,
    pub parent: Option<GroupId>,
    pub span: Span,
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
    pub change: Option<Change>,
    pub span: Span,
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
    /// Missing for what comes before the first `section`.
    pub title: Option<String>,
    pub entries: Vec<(NodeId, Dates)>,
    pub span: Span,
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
    pub kind: DiagramKind,
    pub title: String,
    pub subtitle: Option<String>,
    pub theme: Option<String>,
    pub links: LinkStyle,
    pub nodes: Vec<Node>,
    pub groups: Vec<Group>,
    pub steps: Vec<Step>,
    /// What a timeline is made of.
    pub sections: Vec<Section>,
    pub legend: Legend,
    /// Cells of each node, when the author wrote a `grid`.
    pub grid: Option<Vec<Cells>>,
    /// The branches and the commits of a git graph.
    pub history: History,
}

impl Diagram {
    /// How scarce the room is: 0 up to 10 elements, 1 from 22 on.
    pub fn crowding(&self) -> f64 {
        ((self.nodes.len() as f64 - 10.0) / 12.0).clamp(0.0, 1.0)
    }

    pub fn edges(&self) -> impl Iterator<Item = &Edge> {
        self.steps.iter().filter_map(|step| match step {
            Step::Message(edge) => Some(edge),
            Step::Section(_) | Step::Open(..) | Step::Else(_) | Step::Close => None,
        })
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
