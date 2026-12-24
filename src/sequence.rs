//! Sequence diagrams: one lane per participant, one message per row.

use crate::geometry::{Point, Size};
use crate::model::{Diagram, Edge, Endpoint, Node, NodeId, Step};
use crate::shapes::ceil8;
use crate::svg::{Anchor, Canvas, Link, MARGIN, OUTLINE_WIDTH, num};
use crate::text::{DESCRIPTION, Fonts, GROUP_TITLE, LABEL, NAME};
use crate::theme::Theme;

const NARROWEST_LANE: f64 = 220.0;
/// Wider than this, equal lanes would make the texts too small: each one takes the room it needs.
const WIDEST_EQUAL: f64 = 1440.0;
const NARROWEST_GAP: f64 = 150.0;
const MESSAGE_STEP: f64 = 64.0;
const SELF_CALL_DEPTH: f64 = 40.0;
const SELF_CALL_RADIUS: f64 = 16.0;
const LIFELINE_DASH: f64 = 5.0;
const LIFELINE_PERIOD: f64 = 12.0;

/// A placed row of the diagram.
enum Row<'a> {
    Message { edge: &'a Edge, from: usize, to: usize, y: f64 },
    Section { title: &'a str, y: f64 },
}

pub fn render(diagram: &Diagram, theme: &Theme, fonts: &Fonts) -> String {
    let lanes = diagram.nodes.len();
    let mut centers = lane_centers(diagram, fonts);
    let mut canvas = Canvas::new(theme, fonts);
    let (width, top) = canvas.header(diagram, centers[lanes]);
    let stretch = (width - 2.0 * MARGIN) / centers[lanes];
    centers.iter_mut().for_each(|center| *center = (MARGIN + *center * stretch).round());
    let center = |lane: usize| centers[lane];

    let described = diagram.nodes.iter().any(|node| node.description.is_some());
    let start = top + if described { 128.0 } else { 100.0 };
    let (rows, spans) = place_rows(diagram, start);

    for lane in 0..lanes {
        lifeline(&mut canvas, center(lane), &spans, &interruptions(&rows, lane, fonts, &center));
    }
    let has_highlight = diagram.nodes.iter().any(|node| node.highlighted);
    for (lane, node) in diagram.nodes.iter().enumerate() {
        let (ink, symbol) = if node.highlighted { (&theme.accent, &theme.accent) } else { (&theme.ink, &theme.symbol) };
        if let Some(icon) = &node.icon {
            canvas.icon(icon, Point::new(center(lane), top + 20.0), 40.0, symbol);
        }
        canvas.text(&node.title, Point::new(center(lane), top + 75.0), NAME, ink, Anchor::Middle);
        if let Some(subtitle) = &node.description {
            canvas.text(subtitle, Point::new(center(lane), top + 102.0), DESCRIPTION, &theme.secondary, Anchor::Middle);
        }
    }
    let mut sections = 0;
    for row in &rows {
        match row {
            Row::Section { title, y } => {
                let highlighted = sections == 0 && !has_highlight;
                sections += 1;
                let (ink, rule) =
                    if highlighted { (&theme.accent, &theme.section_rule) } else { (&theme.ink, &theme.frame) };
                canvas.text(title, Point::new(MARGIN, y + 7.0), GROUP_TITLE, ink, Anchor::Start);
                let x = (MARGIN + fonts.width(title, GROUP_TITLE) + 20.0).round();
                canvas.path(&format!("M{x} {y}H{}", num(width - MARGIN)), "none", Some((rule, 2.0)));
            }
            Row::Message { edge, from, to, y } => {
                let (a, b) = (center(*from), center(*to));
                let text_x = if from == to {
                    let reach = self_call_width(edge, fonts) * if *from + 1 == lanes && lanes > 1 { -1.0 } else { 1.0 };
                    let corners =
                        [(a, *y), (a + reach, *y), (a + reach, y + SELF_CALL_DEPTH), (a, y + SELF_CALL_DEPTH)];
                    let corners = corners.map(|(x, y)| Point::new(x, y));
                    canvas.link(&Link::angular(&corners, SELF_CALL_RADIUS, edge.dashed, false));
                    a + reach / 2.0
                } else {
                    let ends = [Point::new(a, *y), Point::new(b, *y)];
                    canvas.link(&Link::angular(&ends, 0.0, edge.dashed, edge.both_ways));
                    f64::midpoint(a, b)
                };
                if let Some(label) = &edge.label {
                    canvas.text(label, Point::new(text_x, y - 14.0), LABEL, &theme.ink, Anchor::Middle);
                }
            }
        }
    }
    let bottom = spans.last().map_or(start, |span| span.1);
    canvas.finish(diagram, Size { width, height: (bottom + MARGIN).ceil() })
}

fn lane(endpoint: Endpoint) -> NodeId {
    match endpoint {
        Endpoint::Node(node) => node,
        Endpoint::Group(_) => unreachable!("the parser refuses groups in a sequence"),
    }
}

fn label_width(edge: &Edge, fonts: &Fonts) -> f64 {
    edge.label.as_ref().map_or(0.0, |label| fonts.width(label, LABEL))
}

fn self_call_width(edge: &Edge, fonts: &Fonts) -> f64 {
    ceil8(label_width(edge, fonts) + 48.0).max(96.0)
}

/// Horizontal position of each lifeline, then the total width.
fn lane_centers(diagram: &Diagram, fonts: &Fonts) -> Vec<f64> {
    let lanes = diagram.nodes.len();
    let pitch = lane_pitch(diagram, fonts);
    if pitch * lanes as f64 <= WIDEST_EQUAL {
        return (0..lanes).map(|lane| (lane as f64 + 0.5) * pitch).chain([lanes as f64 * pitch]).collect();
    }
    let halves: Vec<f64> = diagram.nodes.iter().map(|node| name_width(node, fonts) / 2.0).collect();
    let mut centers = vec![halves[0]];
    for lane in 1..lanes {
        let beside = centers[lane - 1] + (halves[lane - 1] + halves[lane] + 32.0).max(NARROWEST_GAP);
        let messages = diagram.edges().filter_map(|edge| {
            let (a, b) = (self::lane(edge.from), self::lane(edge.to));
            match (a.min(b), a.max(b)) {
                (from, to) if from == to => {
                    (from + 1 == lane).then(|| centers[from] + self_call_width(edge, fonts) + 24.0)
                }
                (from, to) => (to == lane).then(|| centers[from] + label_width(edge, fonts) + 48.0),
            }
        });
        let center = messages.fold(beside, f64::max);
        centers.push(center);
    }
    centers.push(ceil8(centers[lanes - 1] + halves[lanes - 1]));
    centers
}

fn name_width(node: &Node, fonts: &Fonts) -> f64 {
    let subtitle = node.description.as_ref().map_or(0.0, |text| fonts.width(text, DESCRIPTION));
    fonts.width(&node.title, NAME).max(subtitle)
}

/// The narrowest equal lane that fits every name and every message.
fn lane_pitch(diagram: &Diagram, fonts: &Fonts) -> f64 {
    let names = diagram.nodes.iter().map(|node| name_width(node, fonts) + 48.0);
    let messages = diagram.edges().map(|edge| match lane(edge.from).abs_diff(lane(edge.to)) {
        0 => self_call_width(edge, fonts) + 24.0,
        lanes => (label_width(edge, fonts) + 48.0) / lanes as f64,
    });
    ceil8(names.chain(messages).fold(NARROWEST_LANE, f64::max))
}

/// Vertical position of each row, and the stretches of lifeline between the sections.
fn place_rows(diagram: &Diagram, start: f64) -> (Vec<Row<'_>>, Vec<(f64, f64)>) {
    let mut rows = Vec::new();
    let mut spans = Vec::new();
    let mut span_start = start;
    let mut last = start;
    let mut next = start + 60.0;
    for step in &diagram.steps {
        match step {
            Step::Message(edge) => {
                let (from, to) = (lane(edge.from), lane(edge.to));
                rows.push(Row::Message { edge, from, to, y: next });
                last = if from == to { next + SELF_CALL_DEPTH } else { next };
                next = last + MESSAGE_STEP;
            }
            Step::Section(title) => {
                let y = last + 40.0;
                rows.push(Row::Section { title, y });
                if last > span_start {
                    spans.push((span_start, last + 1.0));
                }
                span_start = y + 32.0;
                last = span_start;
                next = y + 80.0;
            }
        }
    }
    spans.push((span_start, last + 24.0));
    (rows, spans)
}

/// Stretches of a lifeline hidden by the labels that cross it.
fn interruptions(rows: &[Row], lane: usize, fonts: &Fonts, center: &impl Fn(usize) -> f64) -> Vec<(f64, f64)> {
    rows.iter()
        .filter_map(|row| {
            let Row::Message { edge, from, to, y } = row else { return None };
            let crossed = (from.min(to) + 1..*from.max(to)).contains(&lane);
            let middle = f64::midpoint(center(*from), center(*to));
            let under_label = (center(lane) - middle).abs() < label_width(edge, fonts) / 2.0 + 8.0;
            crossed.then_some((if under_label { y - 36.0 } else { y - 6.0 }, if under_label { *y } else { y + 6.0 }))
        })
        .collect()
}

/// Draws a dashed lifeline without the dashes that would touch a label.
fn lifeline(canvas: &mut Canvas, x: f64, spans: &[(f64, f64)], hidden: &[(f64, f64)]) {
    let mut data = String::new();
    for &(start, end) in spans {
        let mut y = start;
        while y + LIFELINE_DASH <= end {
            if hidden.iter().all(|&(top, bottom)| y + LIFELINE_DASH < top || y > bottom) {
                data.push_str(&format!("M{} {}v{LIFELINE_DASH}", num(x), num(y)));
            }
            y += LIFELINE_PERIOD;
        }
    }
    let color = &canvas.theme.lifeline;
    canvas.path(&data, "none", Some((color, OUTLINE_WIDTH)));
}
