//! Sequence diagrams: one lane per participant, one message per row.

mod language;

use std::collections::HashMap;

use super::Kind;
use crate::delta;
use crate::diagnostic::{Diagnostic, Result};
use crate::geometry::{Point, Rect, Size};
use crate::label;
use crate::model::{Change, Diagram, Edge, Endpoint, Node, NodeId, Operator, Step};
use crate::shapes::ceil8;
use crate::svg::{Anchor, Canvas, Link, MARGIN, OUTLINE_WIDTH, num};
use crate::text::{DESCRIPTION, Fonts, GROUP_TITLE, LABEL, NAME, Style, Weight};
use crate::theme::Theme;

use language::GRAMMAR;

pub static KIND: Kind = Kind {
    name: "sequence",
    help: "Messages between participants, with the fragments of UML",
    page: include_str!("../../docs/kinds/sequence.md"),
    grammar: GRAMMAR,
    render: Some(render),
    warnings: astray_replies,
    ..Kind::GRAPH
};

const NARROWEST_LANE: f64 = 220.0;
/// Wider than this, equal lanes would make the texts too small: each one takes the room it needs.
const WIDEST_EQUAL: f64 = 1440.0;
const NARROWEST_GAP: f64 = 150.0;
const NARROWEST_LOOP: f64 = 96.0;
const MESSAGE_STEP: f64 = 64.0;
/// Added between the messages of the old version and those of the new one.
const VERSION_GAP: f64 = 32.0;
const SELF_CALL_DEPTH: f64 = 40.0;
const SELF_CALL_RADIUS: f64 = 16.0;
const LIFELINE_DASH: f64 = 5.0;
const LIFELINE_PERIOD: f64 = 12.0;
/// Space between the last line of a label and its message.
const LABEL_LIFT: f64 = 14.0;
/// A longer label takes a second line.
const LONGEST_LABEL: f64 = 320.0;
/// The labels of a wide diagram are larger, since the page shrinks it, and take less room between two lanes.
const DENSE_LABEL: Style = Style { size: 20.0, line_height: 25.0, ..LABEL };
const LONGEST_DENSE_LABEL: f64 = 190.0;

/// The names of the participants, written again at a section that starts further than this under the previous ones.
const FAR_NAMES: f64 = 20.0 * LABEL.size;
const REPEATED_NAME: Style = Style { size: 20.0, ..NAME };
/// From a section to these names, then to the lifelines under them.
const NAMES_DROP: f64 = 54.0;
const NAMES_AIR: f64 = 22.0;

const OPERATOR: Style = Style { size: 18.0, weight: Weight::SemiBold, line_height: 24.0 };
/// Height of the row that names a fragment and gives its condition.
const FRAGMENT_HEADER: f64 = 36.0;
const FRAGMENT_RADIUS: f64 = 12.0;
/// From the lifelines of a fragment to its sides, and from the sides of a nested fragment.
const FRAGMENT_REACH: f64 = 28.0;
const FRAGMENT_NESTING: f64 = 14.0;
const FRAGMENT_WIDTH: f64 = 1.5;
/// Room for the label of the first message under the header of a fragment, or after a fragment.
const FIRST_MESSAGE: f64 = 52.0;

/// A placed row of the diagram.
enum Row<'a> {
    Message { edge: &'a Edge, label: &'a Label, from: usize, to: usize, y: f64 },
    Section { title: &'a str, y: f64 },
    Names { y: f64 },
}

/// A placed fragment. Nested ones come after the one that holds them.
struct Fragment<'a> {
    operator: Operator,
    /// Top of each case, and its condition.
    cases: Vec<(f64, &'a str)>,
    bottom: f64,
    parent: Option<usize>,
    /// Rows of its own messages.
    messages: Vec<usize>,
}

#[derive(Default)]
struct Rows<'a> {
    rows: Vec<Row<'a>>,
    fragments: Vec<Fragment<'a>>,
    /// Lower end of the lifelines.
    bottom: f64,
}

/// How the messages are written.
struct Labels {
    style: Style,
    all: Vec<Label>,
    /// Width of the messages of each lane to itself: the same for all of them.
    loops: Vec<f64>,
}

/// The label of a message, broken into lines.
struct Label {
    lines: Vec<String>,
    /// Room for the sign of a message that changes, and for its number.
    lead: f64,
}

impl Labels {
    fn new(diagram: &Diagram, fonts: &Fonts, style: Style, longest: f64) -> Self {
        let wrap = |edge: &Edge| {
            // A message that goes past other lanes has room for a longer label.
            let is_near = lane(edge.from).abs_diff(lane(edge.to)) <= 1;
            let limit = if is_near { longest } else { LONGEST_LABEL };
            let lines = edge.label.as_ref().map(|label| fonts.wrap(label, style, limit)).unwrap_or_default();
            Label { lead: label::offset(edge), lines }
        };
        let all: Vec<Label> = diagram.edges().map(wrap).collect();
        let mut loops = vec![NARROWEST_LOOP; diagram.nodes.len()];
        for (edge, label) in diagram.edges().zip(&all).filter(|(edge, _)| edge.from == edge.to) {
            let widest = &mut loops[lane(edge.from)];
            *widest = widest.max(ceil8(label.lead + fonts.widest(&label.lines, style) + 48.0));
        }
        Self { style, all, loops }
    }

    fn width(&self, label: &Label, fonts: &Fonts) -> f64 {
        label.lead + fonts.widest(&label.lines, self.style)
    }

    /// Height of the lines above the last one.
    fn extra(&self, label: &Label) -> f64 {
        self.style.line_height * label.lines.len().saturating_sub(1) as f64
    }
}

fn render(diagram: &Diagram, theme: &Theme, fonts: &Fonts) -> Result<String> {
    let (labels, mut centers, content) = lane_centers(diagram, fonts);
    // Fragments reach past the lifelines, so they can make the drawing wider.
    let sides = fragment_sides(&place_rows(diagram, &labels, 0.0), &centers, &labels, fonts);
    let overflow = sides.iter().map(|side| -side.0).fold(0.0, f64::max).ceil();
    let content = sides.iter().map(|side| side.1.ceil()).fold(content, f64::max) + overflow;
    let mut canvas = Canvas::new(theme, fonts);
    let (width, top) = canvas.header(diagram, content);
    let stretch = (width - 2.0 * MARGIN) / content;
    centers.iter_mut().for_each(|center| *center = (MARGIN + (*center + overflow) * stretch).round());

    let described = diagram.nodes.iter().any(|node| node.description.is_some());
    let start = top + if described { 128.0 } else { 100.0 };
    let placed = place_rows(diagram, &labels, start);
    let sides = fragment_sides(&placed, &centers, &labels, fonts);

    for (fragment, &(left, right)) in placed.fragments.iter().zip(&sides) {
        frame(&mut canvas, fragment, left, right, depth(&placed.fragments, fragment));
    }
    for (lane, &x) in centers.iter().enumerate() {
        let mut hidden = interruptions(&placed.rows, lane, &labels, fonts, &centers);
        for (fragment, &(left, _)) in placed.fragments.iter().zip(&sides) {
            let conditions = fragment.cases.iter().enumerate();
            let covers = |(case, (_, condition)): &(usize, &(f64, &str))| {
                let (start, end) = condition_extent(fragment.operator, *case, condition, left, fonts);
                (if *case == 0 { left } else { start - 8.0 }..end + 8.0).contains(&x)
            };
            hidden.extend(conditions.filter(covers).map(|(_, (y, _))| (*y, y + FRAGMENT_HEADER)));
        }
        lifeline(&mut canvas, x, (start, placed.bottom), &hidden);
    }
    for (fragment, &(left, _)) in placed.fragments.iter().zip(&sides) {
        conditions(&mut canvas, fragment, left);
    }

    let has_highlight = diagram.nodes.iter().any(|node| node.highlighted);
    for (node, &x) in diagram.nodes.iter().zip(&centers) {
        let symbol = if node.highlighted {
            theme.accent.as_str()
        } else if diagram.delta {
            delta::paint(node, theme).symbol
        } else {
            theme.symbol.as_str()
        };
        let icon = Rect::centered(Point::new(x, top + 20.0), 40.0, 40.0);
        if let Some(name) = &node.icon {
            canvas.icon(name, icon.center(), icon.width, symbol);
        }
        delta::draw_badge(&mut canvas, node, icon, Some(icon), &theme.canvas);
        name(&mut canvas, node, Point::new(x, top + 75.0), NAME, diagram.delta);
        if let Some(subtitle) = &node.description {
            canvas.text(subtitle, Point::new(x, top + 102.0), DESCRIPTION, &theme.secondary, Anchor::Middle);
        }
    }
    for row in &placed.rows {
        match row {
            Row::Section { title, y } => {
                // The accent belongs to the highlighted participant, if there is one.
                let (ink, rule) =
                    if has_highlight { (&theme.ink, &theme.frame) } else { (&theme.accent, &theme.section_rule) };
                canvas.text(title, Point::new(MARGIN, y + 7.0), GROUP_TITLE, ink, Anchor::Start);
                let x = (MARGIN + fonts.width(title, GROUP_TITLE) + 20.0).round();
                canvas.path(&format!("M{x} {y}H{}", num(width - MARGIN)), "none", Some((rule, 2.0)));
            }
            Row::Names { y } => {
                for (node, &x) in diagram.nodes.iter().zip(&centers) {
                    name(&mut canvas, node, Point::new(x, *y), REPEATED_NAME, diagram.delta);
                }
            }
            Row::Message { edge, label, from, to, y } => {
                let (a, b) = (centers[*from], centers[*to]);
                let (corners, radius) = if from == to {
                    let far = a + loop_reach(&labels, *from);
                    let low = y + SELF_CALL_DEPTH;
                    (vec![(a, *y), (far, *y), (far, low), (a, low)], SELF_CALL_RADIUS)
                } else {
                    (vec![(a, *y), (b, *y)], 0.0)
                };
                let text_x = f64::midpoint(corners[0].0, corners[1].0);
                let corners: Vec<Point> = corners.into_iter().map(|(x, y)| Point::new(x, y)).collect();
                let link = if edge.asynchronous {
                    Link::sent(&corners, radius)
                } else {
                    Link::angular(&corners, radius, edge.dashed, false)
                };
                let first = Point::new(text_x, y - LABEL_LIFT - labels.extra(label));
                if diagram.delta {
                    let (color, width) = delta::link_stroke(edge, theme);
                    canvas.link_in(&link, &color, width);
                } else {
                    canvas.link(&link);
                }
                let ink = if diagram.delta { &theme.secondary } else { &theme.ink };
                if edge.change.is_some() || edge.number.is_some() {
                    let start = Point::new(text_x - labels.width(label, fonts) / 2.0, first.y);
                    label::write(&mut canvas, edge, &label.lines, start, labels.style, ink);
                } else {
                    canvas.lines(&label.lines, first, labels.style, ink, Anchor::Middle);
                }
            }
        }
    }
    Ok(canvas.finish(diagram, Size { width, height: (placed.bottom + MARGIN).ceil() }))
}

/// Writes the name of a participant above its lifeline.
fn name(canvas: &mut Canvas, node: &Node, at: Point, style: Style, is_delta: bool) {
    let theme = canvas.theme;
    let ink = if node.highlighted {
        &theme.accent
    } else if is_delta {
        delta::paint(node, theme).name
    } else {
        &theme.ink
    };
    if node.change == Some(Change::Removed) {
        delta::strike(canvas, &node.title, at, style, &theme.removed, Anchor::Middle);
    }
    canvas.text(&node.title, at, style, ink, Anchor::Middle);
}

/// Calls that wait for a reply, with who sent them and who received them.
type Calls = HashMap<(Endpoint, Endpoint), usize>;

/// A dashed message is a reply, which is the usual notation: the ones that answer no call would mislead.
fn astray_replies(diagram: &Diagram) -> Vec<Diagnostic> {
    let mut calls = Calls::new();
    // For each open fragment: the calls before it, and those that its cases can leave without a reply.
    let mut open: Vec<(Calls, Calls)> = Vec::new();
    let mut astray = Vec::new();
    for step in &diagram.steps {
        match step {
            Step::Message(edge) if edge.asynchronous => {}
            Step::Message(edge) if edge.dashed => match calls.get_mut(&(edge.to, edge.from)) {
                Some(count) if *count > 0 => *count -= 1,
                _ => astray.push(
                    Diagnostic::at(edge.span, "this reply answers no call")
                        .warning()
                        .help("write `->>` for a message that waits for no answer, or `->` for a call"),
                ),
            },
            Step::Message(edge) => *calls.entry((edge.from, edge.to)).or_default() += 1,
            Step::Section(_) => {}
            Step::Open(operator, _) => {
                // The messages of an `opt` or of a `loop` may never be sent.
                let left = if *operator == Operator::Alt { Calls::new() } else { calls.clone() };
                open.push((calls.clone(), left));
            }
            Step::Else(_) => {
                let (before, left) = open.last_mut().expect("the parser checks the fragments");
                keep_most(left, std::mem::replace(&mut calls, before.clone()));
            }
            Step::Close => {
                let (_, left) = open.pop().expect("the parser checks the fragments");
                keep_most(&mut calls, left);
            }
        }
    }
    astray
}

fn keep_most(calls: &mut Calls, others: Calls) {
    for (ends, count) in others {
        let kept = calls.entry(ends).or_default();
        *kept = (*kept).max(count);
    }
}

/// Number of fragments around this one.
fn depth(fragments: &[Fragment], fragment: &Fragment) -> usize {
    std::iter::successors(fragment.parent, |&parent| fragments[parent].parent).count()
}

/// Left and right sides of each fragment: around the lifelines of its messages, its nested fragments and its
/// conditions.
fn fragment_sides(placed: &Rows, centers: &[f64], labels: &Labels, fonts: &Fonts) -> Vec<(f64, f64)> {
    let mut sides = vec![(f64::INFINITY, f64::NEG_INFINITY); placed.fragments.len()];
    for (index, fragment) in placed.fragments.iter().enumerate().rev() {
        let (mut left, mut right) = sides[index];
        for &row in &fragment.messages {
            let Row::Message { from, to, .. } = &placed.rows[row] else { continue };
            let (a, b) = (centers[*from], centers[*to]);
            let far = if from == to { a + loop_reach(labels, *from) } else { b };
            (left, right) = (left.min(a.min(far) - FRAGMENT_REACH), right.max(a.max(far) + FRAGMENT_REACH));
        }
        for (case, (_, condition)) in fragment.cases.iter().enumerate() {
            right = right.max(condition_extent(fragment.operator, case, condition, left, fonts).1 + 16.0);
        }
        sides[index] = (left, right);
        if let Some(parent) = fragment.parent {
            let outer = &mut sides[parent];
            *outer = (outer.0.min(left - FRAGMENT_NESTING), outer.1.max(right + FRAGMENT_NESTING));
        }
    }
    sides
}

/// Where the condition of a case starts and ends. The first one comes after the name of the operator.
fn condition_extent(operator: Operator, case: usize, condition: &str, left: f64, fonts: &Fonts) -> (f64, f64) {
    let start = left + if case == 0 { tab_width(operator, fonts) + 12.0 } else { 16.0 };
    (start, start + fonts.width(&bracketed(condition), LABEL))
}

fn bracketed(condition: &str) -> String {
    format!("[{condition}]")
}

fn tab_width(operator: Operator, fonts: &Fonts) -> f64 {
    (fonts.width(operator.name(), OPERATOR) + 32.0).ceil()
}

/// The background of a fragment, under the lifelines.
fn frame(canvas: &mut Canvas, fragment: &Fragment, left: f64, right: f64, depth: usize) {
    let theme = canvas.theme;
    let top = fragment.cases[0].0;
    let area = Rect::new(left, top, right - left, fragment.bottom - top);
    canvas.rect(area, FRAGMENT_RADIUS, theme.group(depth), Some((&theme.outline, FRAGMENT_WIDTH)));
    for (y, _) in &fragment.cases[1..] {
        const DASH: f64 = 8.0;
        const PERIOD: f64 = 14.0;
        let dashes = ((right - left) / PERIOD) as usize;
        let data: String =
            (0..dashes).map(|i| format!("M{} {}h{DASH}", num(left + PERIOD * i as f64 + 6.0), num(*y))).collect();
        canvas.path(&data, "none", Some((&theme.outline, FRAGMENT_WIDTH)));
    }
}

/// The name of the operator in its tab, as in UML, and the condition of each case.
fn conditions(canvas: &mut Canvas, fragment: &Fragment, left: f64) {
    let (theme, fonts) = (canvas.theme, canvas.fonts);
    let width = tab_width(fragment.operator, fonts);
    let (top, r) = (fragment.cases[0].0, FRAGMENT_RADIUS);
    let low = top + 30.0;
    let tab = format!(
        "M{} {}V{}Q{} {} {} {}H{}V{}L{} {}Z",
        num(left),
        num(low),
        num(top + r),
        num(left),
        num(top),
        num(left + r),
        num(top),
        num(left + width),
        num(low - 10.0),
        num(left + width - 10.0),
        num(low)
    );
    canvas.path(&tab, &theme.shape, Some((&theme.outline, FRAGMENT_WIDTH)));
    canvas.text(fragment.operator.name(), Point::new(left + 14.0, top + 21.0), OPERATOR, &theme.ink, Anchor::Start);
    for (case, (y, condition)) in fragment.cases.iter().enumerate() {
        let (start, _) = condition_extent(fragment.operator, case, condition, left, fonts);
        let at = Point::new(start, y + if case == 0 { 21.0 } else { 26.0 });
        canvas.text(&bracketed(condition), at, LABEL, &theme.secondary, Anchor::Start);
    }
}

fn lane(endpoint: Endpoint) -> NodeId {
    match endpoint {
        Endpoint::Node(node) => node,
        Endpoint::Group(_) => unreachable!("the parser refuses groups in a sequence"),
    }
}

/// How far the messages of a lane to itself go, negative when they go to the left of the last one.
fn loop_reach(labels: &Labels, lane: usize) -> f64 {
    let (width, lanes) = (labels.loops[lane], labels.loops.len());
    if lane + 1 == lanes && lanes > 1 { -width } else { width }
}

/// The labels, the horizontal position of each lifeline, then the total width.
fn lane_centers(diagram: &Diagram, fonts: &Fonts) -> (Labels, Vec<f64>, f64) {
    let lanes = diagram.nodes.len();
    let labels = Labels::new(diagram, fonts, LABEL, LONGEST_LABEL);
    let pitch = lane_pitch(diagram, &labels, fonts);
    let total = pitch * lanes as f64;
    if total <= WIDEST_EQUAL {
        return (labels, (0..lanes).map(|lane| (lane as f64 + 0.5) * pitch).collect(), total);
    }
    let labels = Labels::new(diagram, fonts, DENSE_LABEL, LONGEST_DENSE_LABEL);
    let halves: Vec<f64> = diagram.nodes.iter().map(|node| name_width(node, fonts) / 2.0).collect();
    let mut centers = vec![halves[0]];
    for lane in 1..lanes {
        let beside = centers[lane - 1] + (halves[lane - 1] + halves[lane] + 32.0).max(NARROWEST_GAP);
        let messages = diagram.edges().zip(&labels.all).filter_map(|(edge, label)| {
            let (a, b) = (self::lane(edge.from), self::lane(edge.to));
            match (a.min(b), a.max(b)) {
                (from, to) if from == to => {
                    // The last lane has its own on the left.
                    let is_between = from + 1 == lane || (from == lane && lane + 1 == lanes);
                    is_between.then(|| centers[lane - 1] + labels.loops[from] + 24.0)
                }
                (from, to) => (to == lane).then(|| centers[from] + labels.width(label, fonts) + 48.0),
            }
        });
        let center = messages.fold(beside, f64::max);
        centers.push(center);
    }
    let total = ceil8(centers[lanes - 1] + halves[lanes - 1]);
    (labels, centers, total)
}

fn name_width(node: &Node, fonts: &Fonts) -> f64 {
    let subtitle = node.description.as_ref().map_or(0.0, |text| fonts.width(text, DESCRIPTION));
    fonts.width(&node.title, NAME).max(subtitle)
}

/// The narrowest equal lane that fits every name and every message.
fn lane_pitch(diagram: &Diagram, labels: &Labels, fonts: &Fonts) -> f64 {
    let names = diagram.nodes.iter().map(|node| name_width(node, fonts) + 48.0);
    // A single lifeline is in the middle, and only has half of its lane on the side of its calls to itself.
    let shares = if diagram.nodes.len() == 1 { 2.0 } else { 1.0 };
    let messages =
        diagram.edges().zip(&labels.all).map(|(edge, label)| match lane(edge.from).abs_diff(lane(edge.to)) {
            0 => shares * (labels.loops[lane(edge.from)] + 24.0),
            lanes => (labels.width(label, fonts) + 48.0) / lanes as f64,
        });
    ceil8(names.chain(messages).fold(NARROWEST_LANE, f64::max))
}

/// Vertical position of every row and of every fragment.
fn place_rows<'a>(diagram: &'a Diagram, labels: &'a Labels, start: f64) -> Rows<'a> {
    let mut placed = Rows::default();
    let mut lines = labels.all.iter();
    let mut open: Vec<usize> = Vec::new();
    let mut names = start;
    // The lowest ink so far, then where the next message and the next side of a fragment go.
    let mut last = start;
    let mut next = start + 60.0;
    let mut side = start + 24.0;
    let mut before = None;
    for step in &diagram.steps {
        match step {
            Step::Message(edge) => {
                // One version of the exchange ends, the other one starts.
                let versions = [before, edge.change];
                if [Change::Added, Change::Removed].iter().all(|&change| versions.contains(&Some(change))) {
                    next += VERSION_GAP;
                }
                before = edge.change;
                let label = lines.next().expect("every message has its lines");
                let (from, to) = (lane(edge.from), lane(edge.to));
                let y = next + labels.extra(label);
                if let Some(&fragment) = open.last() {
                    placed.fragments[fragment].messages.push(placed.rows.len());
                }
                placed.rows.push(Row::Message { edge, label, from, to, y });
                last = if from == to { y + SELF_CALL_DEPTH } else { y };
                (next, side) = (last + MESSAGE_STEP, last + 32.0);
            }
            Step::Section(title) => {
                let y = last + 40.0;
                placed.rows.push(Row::Section { title, y });
                last = y;
                if y - names > FAR_NAMES {
                    names = y + NAMES_DROP;
                    placed.rows.push(Row::Names { y: names });
                    last = names;
                }
                (next, side) = (last + 80.0, last + 48.0);
            }
            Step::Open(operator, condition) => {
                let (parent, cases) = (open.last().copied(), vec![(side, condition.as_str())]);
                open.push(placed.fragments.len());
                placed.fragments.push(Fragment {
                    operator: *operator,
                    cases,
                    bottom: side,
                    parent,
                    messages: Vec::new(),
                });
                last = side + FRAGMENT_HEADER;
                (next, side) = (last + FIRST_MESSAGE, last + 12.0);
            }
            Step::Else(condition) => {
                let fragment = *open.last().expect("the parser checks the fragments");
                placed.fragments[fragment].cases.push((side, condition));
                last = side + FRAGMENT_HEADER;
                (next, side) = (last + FIRST_MESSAGE, last + 12.0);
            }
            Step::Close => {
                let fragment = open.pop().expect("the parser checks the fragments");
                placed.fragments[fragment].bottom = side;
                last = side;
                (next, side) = (last + FIRST_MESSAGE, last + 24.0);
            }
        }
    }
    placed.bottom = last + 24.0;
    placed
}

/// Stretches of a lifeline hidden by the texts that cross it.
fn interruptions(rows: &[Row], lane: usize, labels: &Labels, fonts: &Fonts, centers: &[f64]) -> Vec<(f64, f64)> {
    rows.iter()
        .filter_map(|row| {
            let (label, from, to, y) = match row {
                Row::Message { label, from, to, y, .. } => (label, from, to, y),
                Row::Section { title, y } => {
                    let end = MARGIN + fonts.width(title, GROUP_TITLE) + 8.0;
                    return (centers[lane] < end).then_some((y - 16.0, y + 16.0));
                }
                Row::Names { y } => return Some((y - REPEATED_NAME.line_height, y + NAMES_AIR)),
            };
            let crossed = (from.min(to) + 1..*from.max(to)).contains(&lane);
            let middle = f64::midpoint(centers[*from], centers[*to]);
            let under_label = (centers[lane] - middle).abs() < labels.width(label, fonts) / 2.0 + 8.0;
            let above = LABEL_LIFT + 22.0 + labels.extra(label);
            crossed.then_some(if under_label { (y - above, *y) } else { (y - 6.0, y + 6.0) })
        })
        .collect()
}

/// Draws a dashed lifeline without the dashes that would touch a label.
fn lifeline(canvas: &mut Canvas, x: f64, (start, end): (f64, f64), hidden: &[(f64, f64)]) {
    let mut data = String::new();
    let mut y = start;
    while y + LIFELINE_DASH <= end {
        if hidden.iter().all(|&(top, bottom)| y + LIFELINE_DASH < top || y > bottom) {
            data.push_str(&format!("M{} {}v{LIFELINE_DASH}", num(x), num(y)));
        }
        y += LIFELINE_PERIOD;
    }
    let color = &canvas.theme.lifeline;
    canvas.path(&data, "none", Some((color, OUTLINE_WIDTH)));
}
