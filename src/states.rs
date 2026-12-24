//! States: the life of an object, in the notation of UML state machines. Its start and its end are discs, and a
//! transition can lead from a state to itself.

use crate::diagnostic::{Diagnostic, Result, Span};
use crate::geometry::{Point, Rect, Side, Size};
use crate::graph::outline;
use crate::model::{Diagram, DiagramKind, Edge, Endpoint, GroupId, Node, NodeId, Role};
use crate::shapes::{Content, on_side};
use crate::svg::{Canvas, LINK_WIDTH, Link};
use crate::text::{self, Fonts, LABEL};

/// The words that name both ends of a life, in the links.
const DISCS: [(&str, Role); 2] = [("start", Role::Start), ("end", Role::End)];
/// Box of each disc.
const START: f64 = 28.0;
const END: f64 = 36.0;
const RING: f64 = 7.0;
/// A disc has four sides. With more ways to end than this, each one gets its own disc.
const SHARED_END: usize = 3;

/// A longer label takes several lines.
const LABEL_LIMIT: f64 = 192.0;
/// Share of its width that a label can keep once it is broken in two.
const NARROWED: f64 = 0.7;

/// Nearly every transition has a label, and two close ones would read as a single text.
pub const BETWEEN_LABELS: Size = Size { width: 48.0, height: 20.0 };

/// How far a transition goes from its state before it comes back, and the space between both runs.
const REACH: f64 = 40.0;
const WIDTH: f64 = 36.0;
const RADIUS: f64 = 16.0;
/// Straight part of a side, past its rounded corner.
const CORNER: f64 = 18.0;
/// Space between this transition and any other link, and between its label and its line.
const APART: f64 = 18.0;
/// Space that tells this transition apart from the other links, and the cost of a place that has less.
const DISTINCT: f64 = 32.0;
const TOO_CLOSE: f64 = 8.0;
const SHARED_SIDE: f64 = 10.0;
const BETWEEN: f64 = 40.0;
const LABEL_GAP: f64 = 12.0;
/// Space between a label and an element, a title or a frame.
const CLEARANCE: f64 = 9.0;
/// What a side gains when nothing fits there.
const GROWTH: f64 = 24.0;

/// The disc that a word of a link stands for.
pub fn disc(kind: DiagramKind, word: &str) -> Option<Role> {
    DISCS.iter().find(|(name, _)| kind == DiagramKind::States && *name == word).map(|(_, role)| *role)
}

/// `start`, or `payment/start` inside a group: a name that no element can have.
pub fn disc_name(diagram: &Diagram, group: Option<GroupId>, word: &str) -> String {
    group.map_or_else(|| word.to_owned(), |group| format!("{}/{word}", diagram.groups[group].name))
}

pub fn disc_node(name: String, role: Role, parent: Option<GroupId>, span: Span) -> Node {
    Node {
        name,
        role,
        title: String::new(),
        description: None,
        icon: None,
        highlighted: false,
        fields: Vec::new(),
        own_relation: None,
        loops: Vec::new(),
        change: None,
        parent,
        span,
    }
}

/// `start` and `end` have no statement of their own.
pub fn misplaced_disc(role: Role, span: Span) -> Diagnostic {
    let (word, example) = if role == Role::Start { ("start", "start -> draft") } else { ("end", "paid -> end") };
    Diagnostic::at(span, format!("`{word}` is only written in a transition")).help(format!("for example `{example}`"))
}

pub fn reserved_name(role: Role, span: Span) -> Diagnostic {
    let (word, meaning) = if role == Role::Start { ("start", "initial") } else { ("end", "final") };
    Diagnostic::at(span, format!("`{word}` is already the {meaning} state"))
        .help("use it in a transition without declaring it, or give this one another name")
}

/// A transition goes one way, and has a single look.
pub fn check_arrow(dashed: bool, both_ways: bool, span: Span) -> Result<()> {
    if both_ways {
        return Err(Diagnostic::at(span, "a transition goes one way").help("write one `->` line for each way"));
    }
    if dashed {
        return Err(Diagnostic::at(span, "a dashed link means nothing between states").help("write `->`"));
    }
    Ok(())
}

/// Checks what a transition joins.
pub fn check_transition(diagram: &Diagram, edge: &Edge) -> Result<()> {
    let disc = |end: Endpoint| match end {
        Endpoint::Node(node) => Some(&diagram.nodes[node]).filter(|node| node.role.is_disc()),
        Endpoint::Group(_) => None,
    };
    let wrong = |message: &str, help: &str| Err(Diagnostic::at(edge.span, message).help(help));
    let (from, to) = (disc(edge.from), disc(edge.to));
    if to.is_some_and(|node| node.role == Role::Start) {
        return wrong("nothing leads back to `start`", "name the state this transition leads to");
    }
    if from.is_some_and(|node| node.role == Role::End) {
        return wrong("nothing comes after `end`", "name the state this transition leaves");
    }
    if from.is_some() && to.is_some() {
        return wrong("there is no state between `start` and `end`", "write `start -> draft`, then `draft -> end`");
    }
    if from.is_some() && !std::ptr::eq(edge, diagram.edges().find(|other| other.from == edge.from).unwrap_or(edge)) {
        return wrong("`start` already leads to a state", "a life starts once: keep one of these transitions");
    }
    if edge.from == edge.to {
        return wrong("this transition joins a group to itself", "write it on one of the states of the group");
    }
    // The discs of a group belong to the states it holds.
    for (disc, other) in [(from, edge.to), (to, edge.from)] {
        let Some(group) = disc.and_then(|node| node.parent) else { continue };
        let is_inside = match other {
            Endpoint::Node(node) => diagram.group_contains(group, node),
            Endpoint::Group(other) => diagram.ancestors(diagram.groups[other].parent).any(|outer| outer == group),
        };
        if !is_inside {
            let group = &diagram.groups[group].name;
            return Err(Diagnostic::at(edge.span, format!("this transition leaves `{group}`, where it is written"))
                .help(format!("move this line after the `}}` of `{group}`")));
        }
    }
    Ok(())
}

/// A transition of a state to itself.
pub fn check_loop(edge: &Edge) -> Result<()> {
    match edge.label {
        Some(_) => Ok(()),
        None => Err(Diagnostic::at(edge.span, "a transition to itself says nothing without its event")
            .help("name what triggers it: `draft -> draft \"add an item\"`")),
    }
}

/// The discs that the transitions to `end` lead to. A few of them share one, more would crowd it.
pub fn end_name(name: &str, position: usize, count: usize) -> String {
    if position == 0 || count <= SHARED_END { name.to_owned() } else { format!("{name}/{}", position + 1) }
}

/// The initial state comes first, since everything is read from there.
pub fn reading_order(node: &Node) -> u8 {
    match (node.role, node.parent) {
        (Role::Start, None) => 0,
        (Role::Start, Some(_)) => 1,
        _ => 2,
    }
}

/// Breaks a long label, rather before its guard or its action than in the middle of a sentence.
pub fn label_lines(kind: DiagramKind, label: &str, fonts: &Fonts) -> Vec<String> {
    if kind != DiagramKind::States || fonts.width(label, LABEL) <= LABEL_LIMIT {
        return vec![label.to_owned()];
    }
    broken(label, LABEL_LIMIT, fonts)
}

/// The same label on one more line, for a narrow place beside an upright link.
pub fn narrow_label(kind: DiagramKind, label: &str, fonts: &Fonts) -> Option<Vec<String>> {
    let lines = broken(label, NARROWED * fonts.width(label, LABEL), fonts);
    (kind == DiagramKind::States && label_lines(kind, label, fonts).len() == 1 && lines.len() == 2).then_some(lines)
}

/// Lines of at most `limit`, unless a single word is longer.
fn broken(label: &str, limit: f64, fonts: &Fonts) -> Vec<String> {
    let mut breaks: Vec<usize> = [" [", " / "].iter().flat_map(|mark| label.match_indices(mark)).map(|m| m.0).collect();
    breaks.extend([0, label.len()]);
    breaks.sort_unstable();
    let mut lines: Vec<String> = Vec::new();
    for part in breaks.windows(2).flat_map(|ends| fonts.wrap(&label[ends[0]..ends[1]], LABEL, limit)) {
        match lines.last_mut() {
            Some(line) if fonts.width(&format!("{line} {part}"), LABEL) <= limit => {
                line.push(' ');
                line.push_str(&part);
            }
            _ => lines.push(part),
        }
    }
    lines
}

pub fn measure_disc(role: Role) -> Content {
    let side = if role == Role::Start { START } else { END };
    let size = Size { width: side, height: side };
    Content { name: Vec::new(), description: Vec::new(), description_style: text::DESCRIPTION, size }
}

/// Distance between the bounding box of a disc and its edge.
pub fn disc_inset(rect: Rect, side: Side, point: Point) -> f64 {
    let (center, radius) = (rect.center(), rect.width / 2.0);
    let off = if side.is_horizontal() { point.y - center.y } else { point.x - center.x };
    radius - (radius * radius - off * off).max(0.0).sqrt()
}

pub fn draw_disc(canvas: &mut Canvas, role: Role, rect: Rect) {
    let ink = &canvas.theme.link;
    if role == Role::Start {
        return canvas.rect(rect, rect.width / 2.0, ink, None);
    }
    let edge = rect.inflate(-LINK_WIDTH / 2.0);
    canvas.rect(edge, edge.width / 2.0, "none", Some((ink, LINK_WIDTH)));
    let inner = rect.inflate(-RING);
    canvas.rect(inner, inner.width / 2.0, ink, None);
}

/// The transitions of a state to itself, with the size of their label.
pub fn loops(diagram: &Diagram, fonts: &Fonts) -> Vec<(NodeId, Size)> {
    let own =
        |(id, node): (NodeId, &Node)| node.loops.iter().map(move |edge| (id, edge.label.clone())).collect::<Vec<_>>();
    let size = |(id, label): (NodeId, Option<String>)| {
        let lines = label_lines(diagram.kind, &label.unwrap_or_default(), fonts);
        (id, Size { width: fonts.widest(&lines, LABEL), height: text::label_height(lines.len()) })
    };
    diagram.nodes.iter().enumerate().flat_map(own).map(size).collect()
}

/// A transition of a state to itself, drawn on one of its sides.
#[derive(Debug, Clone)]
pub struct Loop {
    /// Its corners, from the state and back to it.
    pub line: Vec<Point>,
    pub label: Rect,
    /// How far its place is from the best one.
    pub cost: f64,
}

impl Loop {
    /// Its line and its label.
    pub fn areas(&self) -> [Rect; 2] {
        let (a, b) = (self.line[1], self.line[3]);
        let (low, high) = (Point::new(a.x.min(b.x), a.y.min(b.y)), Point::new(a.x.max(b.x), a.y.max(b.y)));
        [Rect::new(low.x, low.y, high.x - low.x, high.y - low.y), self.label]
    }

    pub fn draw(&self, canvas: &mut Canvas) {
        canvas.link(&Link::angular(&self.line, RADIUS, false, false));
    }
}

/// What a loop has to avoid.
pub struct Surroundings<'a> {
    pub nodes: &'a [Rect],
    pub titles: &'a [Rect],
    pub frames: &'a [Rect],
    pub links: &'a [Vec<Point>],
    /// The drawing without its labels.
    pub bounds: Rect,
}

/// Finds a place for each loop next to its state, or returns the sides that need more room.
///
/// When `strict`, a loop is never between two links of the same side, and a label stays away from the links it could be
/// taken for.
pub fn place_loops(
    loops: &[(NodeId, Size)],
    around: &Surroundings,
    strict: bool,
) -> std::result::Result<Vec<Loop>, Vec<(NodeId, Side)>> {
    let mut placed: Vec<Loop> = Vec::new();
    let mut stuck = Vec::new();
    for &(node, label) in loops {
        let state = around.nodes[node];
        if let Some((_, found)) = best_place(state, label, around, &placed, strict) {
            placed.push(found);
            continue;
        }
        // Only the links of the state itself cannot be pushed away.
        let own = |link: &&Vec<Point>| Side::ALL.iter().any(|&side| touches(state, side, link));
        let links: Vec<Vec<Point>> = around.links.iter().filter(own).cloned().collect();
        let alone = Surroundings { nodes: &[], titles: &[], frames: &[], links: &links, ..*around };
        stuck.push((node, best_place(state, label, &alone, &placed, false).map_or(Side::Right, |(side, _)| side)));
    }
    if stuck.is_empty() { Ok(placed) } else { Err(stuck) }
}

/// Whether a link starts or ends on this side of a state.
fn touches(state: Rect, side: Side, link: &[Point]) -> bool {
    [link[0], link[link.len() - 1]].iter().any(|&end| is_on(state, side, end))
}

fn is_on(state: Rect, side: Side, end: Point) -> bool {
    let (beside, away) = if side.is_horizontal() {
        ((state.y..=state.bottom()).contains(&end.y), end.x - on_side(state, side, end.y).x)
    } else {
        ((state.x..=state.right()).contains(&end.x), end.y - on_side(state, side, end.x).y)
    };
    beside && away.abs() < 2.0
}

/// Whether a loop stands between two links that touch the same side of its state.
fn is_between(state: Rect, side: Side, area: Rect, links: &[&Vec<Point>]) -> bool {
    let along = |point: Point| if side.is_horizontal() { point.y } else { point.x };
    let middle = along(area.center());
    let ends = links.iter().flat_map(|link| [link[0], link[link.len() - 1]]);
    let own: Vec<f64> = ends.filter(|&end| is_on(state, side, end)).map(along).collect();
    own.iter().any(|&end| end < middle) && own.iter().any(|&end| end > middle)
}

/// The best free place of a loop around its state.
fn best_place(state: Rect, label: Size, around: &Surroundings, placed: &[Loop], strict: bool) -> Option<(Side, Loop)> {
    const STEP: f64 = 8.0;
    let reach = REACH + LABEL_GAP + label.width.max(label.height) + APART;
    let near: Vec<&Vec<Point>> = around.links.iter().filter(|link| state.inflate(reach).hit_by_line(link)).collect();
    let is_far = |area: Rect| near.iter().all(|link| !area.hit_by_line(link));
    let is_free = |area: Rect, space: f64| {
        let (near, apart) = (area.inflate(CLEARANCE), area.inflate(APART));
        is_far(area.inflate(space))
            && !around.frames.iter().any(|frame| near.hit_by_line(&outline(*frame)))
            && !around.titles.iter().any(|title| apart.overlaps(*title))
            && !around.nodes.iter().any(|node| *node != state && near.overlaps(*node))
            && !placed.iter().flat_map(Loop::areas).any(|other| apart.overlaps(other))
    };
    let price = |is_true: bool, price: f64| if is_true { price } else { 0.0 };
    let mut best: Option<(Side, Loop)> = None;
    for (preference, side) in [Side::Right, Side::Top, Side::Left, Side::Bottom].into_iter().enumerate() {
        let length = if side.is_horizontal() { state.height } else { state.width };
        let is_shared = near.iter().any(|link| touches(state, side, link));
        let steps = ((length / 2.0 - CORNER - WIDTH / 2.0) / STEP).floor().max(0.0) as i32;
        for shift in (-steps..=steps).map(|step| f64::from(step) * STEP) {
            let line = corners(state, side, shift);
            let own = Loop { line, label: Rect::default(), cost: 0.0 };
            let [area, _] = own.areas();
            let is_between = is_shared && is_between(state, side, area, &near);
            // Rather on a side without any other link, and never against one when there is room.
            let cost = 4.0 * preference as f64
                + shift.abs() / 8.0
                + price(is_shared, SHARED_SIDE)
                + price(is_between, BETWEEN)
                + price(!is_far(area.inflate(DISTINCT)), TOO_CLOSE);
            if best.as_ref().is_some_and(|(_, best)| best.cost <= cost)
                || (strict && is_between)
                || !is_free(area, APART)
            {
                continue;
            }
            for (order, label) in labels(state, side, shift, label).into_iter().enumerate() {
                let bounds = around.bounds;
                let before = (bounds.x - label.x).max(0.0) + (bounds.y - label.y).max(0.0);
                let after = (label.right() - bounds.right()).max(0.0) + (label.bottom() - bounds.bottom()).max(0.0);
                let cost = cost + 3.0 * order as f64 + (before + after) / 32.0;
                let is_better = best.as_ref().is_none_or(|(_, best)| cost < best.cost);
                if is_better && is_free(label, if strict { APART } else { CLEARANCE }) {
                    best = Some((side, Loop { line: own.line.clone(), label, cost }));
                }
            }
        }
    }
    best
}

/// Clockwise, at `shift` from the middle of a side of the state.
fn corners(state: Rect, side: Side, shift: f64) -> Vec<Point> {
    let half = if matches!(side, Side::Top | Side::Right) { WIDTH / 2.0 } else { -WIDTH / 2.0 };
    let (dx, dy) = side.step();
    let at = |across: f64, out: f64| {
        let center = state.center();
        let middle = if side.is_horizontal() { center.y } else { center.x };
        let point = on_side(state, side, middle + shift + across);
        Point::new(point.x + dx as f64 * out, point.y + dy as f64 * out)
    };
    vec![at(-half, 1.0), at(-half, REACH), at(half, REACH), at(half, 1.0)]
}

/// Where the label of a loop can stand: past it, then on both sides of a loop that goes up or down.
fn labels(state: Rect, side: Side, shift: f64, Size { width, height }: Size) -> Vec<Rect> {
    let far = REACH + LABEL_GAP;
    let middle = shift + if side.is_horizontal() { state.center().y } else { state.center().x };
    let beside = |y: f64| {
        let gap = WIDTH / 2.0 + LABEL_GAP;
        [Rect::new(middle + gap, y, width, height), Rect::new(middle - gap - width, y, width, height)]
    };
    match side {
        Side::Right => vec![Rect::new(state.right() + far, middle - height / 2.0, width, height)],
        Side::Left => vec![Rect::new(state.x - far - width, middle - height / 2.0, width, height)],
        Side::Top => {
            let [right, left] = beside(state.y - CLEARANCE - 1.0 - height);
            vec![right, left, Rect::new(middle - width / 2.0, state.y - far - height, width, height)]
        }
        Side::Bottom => {
            let [right, left] = beside(state.bottom() + CLEARANCE + 1.0);
            vec![right, left, Rect::new(middle - width / 2.0, state.bottom() + far, width, height)]
        }
    }
}

/// Room added next to a state for a loop.
pub fn make_room(slack: &mut [[f64; 2]], (first, last): (usize, usize), side: Side) {
    match side {
        Side::Right | Side::Bottom => slack[last + 1][0] += GROWTH,
        Side::Left | Side::Top => slack[first - 1][1] += GROWTH,
    }
}
