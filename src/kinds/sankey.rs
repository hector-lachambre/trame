//! Sankey diagrams: flows between stages, as wide as what goes through them.
//!
//! The compiler chooses the order of the nodes in each stage to cross as little as possible, then their place to keep the
//! flows level.

mod language;
mod layout;
mod network;
mod order;
mod ribbon;
mod stack;
mod value;

use super::Kind;
use crate::diagnostic::Result;
use crate::geometry::{Point, Size};
use crate::model::Diagram;
use crate::svg::{Anchor, Canvas, MARGIN, num};
use crate::text::{Fonts, GROUP_TITLE, LABEL, NAME, Style, Weight};
use crate::theme::Theme;
use layout::{Layout, RISE};
use network::Network;
use ribbon::Ribbon;
use value::Value;

pub static KIND: Kind = Kind {
    name: "sankey",
    help: "Where a quantity comes from and where it goes",
    page: include_str!("../../docs/kinds/sankey.md"),
    grammar: language::GRAMMAR,
    render: Some(render),
    warnings: language::warnings,
    ..Kind::GRAPH
};

const TOTAL: Style = Style { size: 20.0, weight: Weight::Medium, line_height: 27.0 };
/// Width of a bar, and the space between it and a text beside it.
const BAR: f64 = 16.0;
const TEXT_GAP: f64 = 20.0;
/// Between a name and the total on the same line, then between two lines of a name.
const TOTAL_GAP: f64 = 12.0;
const NAME_STEP: f64 = 28.0;
/// Widest line of the title of a stage.
const HEADING_LIMIT: f64 = 240.0;
/// From the top of the diagram to the title of its stages, to the rule under it, then to the bars.
const HEADING: f64 = 20.0;
const RULE: f64 = 20.0;
const RULE_GAP: f64 = 32.0;
/// Height of all the bars of a stage, for each item of the most crowded one.
const ITEM_HEIGHT: f64 = 114.0;
const HEIGHTS: (f64, f64) = (160.0, 456.0);
/// The same, when it is enough for the smallest flow to be seen.
const HIGHEST: f64 = 1000.0;
const THINNEST: f64 = 1.0;
/// Widest line between two ribbons.
const SEAM: f64 = 1.5;
/// Under these heights, a ribbon needs a stronger colour to be seen.
const THIN: f64 = 4.0;
const HAIR: f64 = 2.0;

/// The height of a unit. A higher drawing shows the smallest flow, unless it is too small for a page.
fn scale(network: &Network) -> f64 {
    let largest = network.largest_stage().value();
    let most = network.stages.iter().map(Vec::len).max().unwrap_or(0) as f64;
    let usual = (ITEM_HEIGHT * most).clamp(HEIGHTS.0, HEIGHTS.1) / largest;
    let smallest = network.flows.iter().map(|flow| flow.quantity).min().unwrap_or_default().value();
    let enough = THINNEST / smallest;
    if enough * largest <= HIGHEST { usual.max(enough) } else { usual }
}

fn render(diagram: &Diagram, theme: &Theme, fonts: &Fonts) -> Result<String> {
    let network = Network::new(diagram).ordered();
    // A long title can need more than the diagram.
    let usual = Layout::usual_width(network.stages.len());
    let (page, _) = Canvas::new(theme, fonts).header(diagram, usual);
    let mut layout = Layout::new(diagram, &network, page - 2.0 * MARGIN, fonts);
    let mut canvas = Canvas::new(theme, fonts);
    let (width, top) = canvas.header(diagram, layout.width());
    let body = draw_headings(&mut canvas, &layout, width, top);
    layout.tops.iter_mut().for_each(|top| *top += body);
    let (ribbons, seams) = layout.ribbons();
    draw_flows(&mut canvas, diagram, &ribbons, &seams);
    draw_values(&mut canvas, &layout, &ribbons);
    for (stage, items) in network.stages.iter().enumerate() {
        for &node in items.iter().filter(|&&item| network.is_node(item)) {
            let fill = if diagram.nodes[node].highlighted { &theme.accent } else { &theme.symbol };
            canvas.rect(layout.bar(node, stage), 0.0, fill, None);
        }
    }
    for (stage, items) in network.stages.iter().enumerate() {
        for &node in items.iter().filter(|&&item| network.is_node(item)) {
            draw_label(&mut canvas, &layout, node, stage, diagram.nodes[node].highlighted);
        }
    }
    Ok(canvas.finish(diagram, Size { width, height: (body + layout.height + MARGIN).ceil() }))
}

/// Writes the titles of the stages, and returns where the bars start.
fn draw_headings(canvas: &mut Canvas, layout: &Layout, width: f64, top: f64) -> f64 {
    let Some(most) = layout.titles.iter().map(Vec::len).max() else { return top };
    let theme = canvas.theme;
    for (stage, title) in layout.titles.iter().enumerate() {
        let first = top + HEADING + GROUP_TITLE.line_height * (most - title.len()) as f64;
        canvas.lines(title, Point::new(layout.middle(stage), first), GROUP_TITLE, &theme.symbol, Anchor::Middle);
    }
    let rule = top + HEADING + GROUP_TITLE.line_height * (most - 1) as f64 + RULE;
    let data = format!("M{MARGIN} {}H{}", num(rule), num(width - MARGIN));
    canvas.path(&data, "none", Some((&theme.frame, 1.5)));
    rule + RULE_GAP
}

/// Draws the ribbons, the thinnest ones last, then the lines between those that run side by side.
fn draw_flows(canvas: &mut Canvas, diagram: &Diagram, ribbons: &[Ribbon], seams: &[(String, f64)]) {
    let theme = canvas.theme;
    let mut order: Vec<_> = diagram.edges().zip(ribbons).collect();
    let joins_highlight = |edge: &crate::model::Edge| {
        let (from, to) = network::ends(edge);
        diagram.nodes[from].highlighted || diagram.nodes[to].highlighted
    };
    order.sort_by(|(a, first), (b, second)| {
        let thinness = |height: f64| if height < THIN { THIN - height } else { 0.0 };
        thinness(first.height).total_cmp(&thinness(second.height)).then(joins_highlight(a).cmp(&joins_highlight(b)))
    });
    for (edge, ribbon) in order {
        let paint = match (joins_highlight(edge), ribbon.height) {
            (true, THIN..) => (&*theme.accent, 0.3),
            (true, HAIR..) => (&*theme.accent, 0.72),
            (true, _) => (&*theme.accent, 1.0),
            (false, THIN..) => (&*theme.outline, 0.52),
            (false, HAIR..) => (&*theme.link, 0.68),
            (false, _) => (&*theme.link, 1.0),
        };
        let (from, to) = network::ends(edge);
        let [from, to] = [from, to].map(|node| &diagram.nodes[node].title);
        let title = format!("{from} → {to}: {}", network::quantity(edge).write(diagram.language.words()));
        // A thin band would vanish where it is steep. A line is as wide everywhere.
        if ribbon.height < THIN {
            canvas.veil(&ribbon.spine(), paint, Some(ribbon.height), &title);
        } else {
            canvas.veil(&ribbon.outline(), paint, None, &title);
        }
    }
    for (line, width) in seams {
        canvas.path(line, "none", Some((&theme.canvas, *width)));
    }
}

/// Writes the quantity of each flow, unless the total beside its start already says it. One that finds no free place keeps
/// it in its title only: over another ribbon, it would be read as the quantity of this one.
fn draw_values(canvas: &mut Canvas, layout: &Layout, ribbons: &[Ribbon]) {
    let theme = canvas.theme;
    let mut taken = layout.taken();
    for flow in layout.network.parts() {
        let text = &layout.values[flow];
        let Some(Value { area, baseline, is_over }) = value::place(text, flow, ribbons, &taken, canvas.fonts) else {
            continue;
        };
        if is_over {
            canvas.rect(area, 0.0, &theme.canvas, None);
        }
        canvas.text(text, baseline, LABEL, &theme.ink, Anchor::Start);
        taken.push(area);
    }
}

fn draw_label(canvas: &mut Canvas, layout: &Layout, node: usize, stage: usize, is_highlighted: bool) {
    let (theme, fonts) = (canvas.theme, canvas.fonts);
    let (ink, secondary) = if is_highlighted { (&theme.accent, &theme.accent) } else { (&theme.ink, &theme.secondary) };
    let (label, bar) = (&layout.labels[node], layout.bar(node, stage));
    let above = NAME_STEP * (label.lines.len() - 1) as f64;
    if layout.is_outer(stage) {
        let (x, anchor) =
            if stage == 0 { (bar.x - TEXT_GAP, Anchor::End) } else { (bar.right() + TEXT_GAP, Anchor::Start) };
        // The name and the total are centred on the bar together.
        let first = Point::new(x, bar.center().y - 6.0 - above / 2.0);
        canvas.lines(&label.lines, first, NAME, ink, anchor);
        canvas.text(&label.total, Point::new(x, first.y + above + TOTAL.line_height), TOTAL, secondary, anchor);
        return;
    }
    let (middle, baseline) = (bar.center().x, bar.y - RISE);
    let (last, others) = label.lines.split_last().expect("a label has at least one line");
    canvas.lines(others, Point::new(middle, baseline - above), NAME, ink, Anchor::Middle);
    let left = middle - label.last_width(fonts) / 2.0;
    if !last.is_empty() {
        canvas.text(last, Point::new(left, baseline), NAME, ink, Anchor::Start);
    }
    let total = Point::new(left + label.total_offset(fonts), baseline);
    canvas.text(&label.total, total, TOTAL, secondary, Anchor::Start);
}
