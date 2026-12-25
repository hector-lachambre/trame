//! The shape of each role: how much room its text needs, where links touch it, what outlines it.

use crate::classifier::Body;
use crate::geometry::{Point, Rect, Side, Size};
use crate::loops;
use crate::model::{Diagram, Endpoint, Node, Role};
use crate::svg::{HEAD_LENGTH, OUTLINE_WIDTH};
use crate::table;
use crate::text::{self, Fonts, NAME, Style};
use crate::theme::Theme;

/// Depth of the lid of a store.
pub const LID: f64 = 18.0;
/// Space between the outline of an element and the tip of a link.
const TOUCH: f64 = 1.0;
/// Between the side of an arrowhead and the slope of a diamond.
const HEAD_CLEARANCE: f64 = 2.5;
/// Smallest decision.
const DIAMOND: Size = Size { width: 272.0, height: 136.0 };
const TEXT_LIMIT: f64 = 288.0;
/// A question reads better on two short lines in the middle of its diamond.
const QUESTION_LIMIT: f64 = 176.0;

/// An element of an AWS diagram: its icon, the space around it, and the narrowest text.
pub const ICON: f64 = 72.0;
const ICON_GAP: f64 = 8.0;
const ICON_TEXT_LIMIT: f64 = 176.0;

/// The text of an element, broken into lines, and the size it asks for.
#[derive(Debug, Clone)]
pub struct Content {
    pub name: Vec<String>,
    pub description: Vec<String>,
    pub description_style: Style,
    /// What stands under the name of a class.
    pub body: Body,
    pub size: Size,
}

/// The colours of an element.
#[derive(Debug, Clone, Copy)]
pub struct Paint<'t> {
    pub fill: &'t str,
    pub line: &'t str,
    /// The lines inside the outline.
    pub seam: &'t str,
    pub name: &'t str,
    pub description: &'t str,
    pub symbol: &'t str,
    /// Width of the outline.
    pub width: f64,
}

impl<'t> Paint<'t> {
    pub fn of(node: &Node, theme: &'t Theme) -> Self {
        let is_deep = matches!(node.role, Role::Store | Role::Queue | Role::Decision);
        if node.highlighted {
            return Self::highlighted(theme);
        }
        Self {
            fill: if is_deep { &theme.shape } else { &theme.surface },
            line: &theme.outline,
            seam: &theme.outline,
            name: &theme.ink,
            description: &theme.secondary,
            symbol: &theme.symbol,
            width: OUTLINE_WIDTH,
        }
    }

    pub fn highlighted(theme: &'t Theme) -> Self {
        Self {
            fill: &theme.accent,
            line: &theme.accent,
            seam: &theme.on_accent,
            name: &theme.on_accent,
            description: &theme.on_accent_secondary,
            symbol: &theme.on_accent,
            width: OUTLINE_WIDTH,
        }
    }
}

/// Elements that keep their own size in the middle of their cell instead of filling it.
pub fn keeps_own_size(node: &Node) -> bool {
    is_frameless(node)
        || matches!(node.role, Role::Event | Role::Decision | Role::Icon | Role::Entity | Role::Class)
        || node.role.is_disc()
}

/// Whether an element can cover several cells and still look like what it is. A long cylinder no longer reads as one.
pub fn is_stretchable(node: &Node) -> bool {
    !matches!(node.role, Role::Store | Role::Queue)
}

/// The empty part of an element above what is drawn: an icon has its text under it, and its box is as tall on both sides.
pub fn headroom(node: &Node, size: Size) -> f64 {
    if node.role == Role::Icon { (size.height - ICON) / 2.0 } else { 0.0 }
}

/// The part of its box that an element fills.
pub fn visible(node: &Node, area: Rect) -> Rect {
    let empty = headroom(node, Size { width: area.width, height: area.height });
    Rect { y: area.y + empty, height: area.height - empty, ..area }
}

/// Elements that stand in open space, without an outline.
pub fn is_frameless(node: &Node) -> bool {
    matches!(node.role, Role::Person | Role::External) && !node.highlighted
}

/// Widest line of an ordinary element.
pub fn text_limit(diagram: &Diagram) -> f64 {
    diagram.kind.traits.text_limit.unwrap_or(TEXT_LIMIT - 64.0 * diagram.crowding())
}

/// `tightness` goes from 0 for a small diagram to 1 for a large one, with narrower boxes.
pub fn measure(node: &Node, tightness: f64, text_limit: f64, fonts: &Fonts) -> Content {
    if node.role.is_disc() {
        return loops::measure_disc(node.role);
    }
    let narrowest = ceil8(200.0 - 32.0 * tightness);
    let limit = match node.role {
        Role::Decision => QUESTION_LIMIT,
        Role::Icon => ICON_TEXT_LIMIT,
        _ => text_limit,
    };
    let name = fonts.wrap(&node.title, NAME, limit);
    let description_style = text::description(tightness);
    let description =
        node.description.as_deref().map(|text| fonts.wrap(text, description_style, limit)).unwrap_or_default();
    let width = fonts.widest(&name, NAME).max(fonts.widest(&description, description_style));
    let extra = 28.0 * (name.len() - 1) as f64 + 24.0 * description.len().saturating_sub(1) as f64;
    let boxed = |minimal: Size, padding: f64| Size {
        width: ceil8(minimal.width.max(width + 2.0 * padding)),
        height: ceil8(minimal.height + extra),
    };
    // As tall as what it holds, with the same air above and below.
    let height = match (node.icon.is_some(), description.is_empty()) {
        (false, true) => 72.0,
        (false, false) => 88.0,
        (true, true) => 104.0,
        (true, false) => 128.0,
    };
    let size = match node.role {
        Role::Person | Role::External if is_frameless(node) => boxed(Size { width: 0.0, height: 128.0 }, 8.0),
        // The text goes under the lid.
        Role::Store => boxed(Size { width: narrowest, height: height + 2.0 * LID }, 20.0),
        Role::Entity if table::is_table(node) => table::measure(node, fonts),
        // With or without a description, states weigh the same.
        Role::State => boxed(Size { width: narrowest, height: height.max(88.0) }, 20.0),
        Role::Service
        | Role::Step
        | Role::Person
        | Role::External
        | Role::Entity
        | Role::Class
        | Role::Period
        | Role::Component
        | Role::Item
        | Role::Task
        | Role::Milestone => boxed(Size { width: narrowest, height }, 20.0),
        Role::Queue => boxed(Size { width: narrowest, height }, 40.0),
        Role::Event => boxed(Size { width: 144.0, height: if description.is_empty() { 64.0 } else { 88.0 } }, 40.0),
        Role::Start | Role::End => unreachable!("a disc has no text"),
        // The icon is in the middle, where the links aim, so the box is as tall above it as below.
        Role::Icon => {
            let below = 28.0 * name.len() as f64 + 24.0 * description.len() as f64;
            Size { width: ceil8((width + 16.0).max(ICON + 24.0)), height: ceil8(ICON + 2.0 * (ICON_GAP + below)) }
        }
        Role::Decision => {
            let height = 28.0 * name.len() as f64 + 24.0 * description.len() as f64;
            // The padded text box must stay inside the sloping edges.
            let scale = ((width + 32.0) / DIAMOND.width + (height + 24.0) / DIAMOND.height).max(1.0);
            Size { width: ceil8(DIAMOND.width * scale), height: ceil8(DIAMOND.height * scale) }
        }
    };
    Content { name, description, description_style, body: Body::default(), size }
}

/// Questions weigh the same, so every decision takes the size of the largest one.
pub fn match_decisions(diagram: &Diagram, contents: &mut [Content]) {
    let is_decision = |(node, _): &(&Node, &mut Content)| node.role == Role::Decision;
    let largest = diagram.nodes.iter().zip(contents.iter_mut()).filter(is_decision).map(|(_, content)| content.size);
    let Some(largest) = largest.reduce(|a, b| Size { width: a.width.max(b.width), height: a.height.max(b.height) })
    else {
        return;
    };
    for (_, content) in diagram.nodes.iter().zip(contents).filter(is_decision) {
        content.size = largest;
    }
}

pub fn ceil8(value: f64) -> f64 {
    ceil_to(8.0, value)
}

/// The first multiple of `step` from `value` on.
pub fn ceil_to(step: f64, value: f64) -> f64 {
    (value / step).ceil() * step
}

pub fn is_decision(diagram: &Diagram, endpoint: Endpoint) -> bool {
    matches!(endpoint, Endpoint::Node(node) if diagram.nodes[node].role == Role::Decision)
}

/// The point where a link touches a side of an element, at `across` along that side, with an arrowhead or not.
pub fn attach(node: &Node, rect: Rect, side: Side, across: f64, has_head: bool) -> Point {
    let point = on_side(rect, side, across);
    let inset = match node.role {
        Role::Decision => diamond_inset(rect, side, point, has_head),
        Role::Icon => match side {
            Side::Bottom => -ICON_GAP,
            Side::Top => (rect.height - ICON) / 2.0 - ICON_GAP,
            Side::Left | Side::Right => (rect.width - ICON) / 2.0 - ICON_GAP,
        },
        Role::Entity => table::halo(node),
        Role::Start | Role::End => loops::disc_inset(rect, side, point),
        Role::Store if !side.is_horizontal() => lid_inset((point.x - rect.x) / rect.width),
        _ => corner_inset(rect, corner_radius(node.role, rect), side, point),
    };
    let inset = match (is_frameless(node), side) {
        // Without a description, the text stops earlier and the link comes closer.
        (true, Side::Bottom) if node.description.is_none() => 28.0,
        (true, _) => 0.0,
        (false, _) => inset - TOUCH,
    };
    let (dx, dy) = side.step();
    Point::new(point.x - dx as f64 * inset, point.y - dy as f64 * inset)
}

pub fn on_side(rect: Rect, side: Side, across: f64) -> Point {
    match side {
        Side::Right => Point::new(rect.right(), across),
        Side::Left => Point::new(rect.x, across),
        Side::Bottom => Point::new(across, rect.bottom()),
        Side::Top => Point::new(across, rect.y),
    }
}

/// A quarter of a diamond on a box of 336 by 184: from its top to its right, two rounded corners and an edge between
/// them. Each corner has a start, a control point and an end.
pub const DIAMOND_BOX: Size = Size { width: 336.0, height: 184.0 };
pub const DIAMOND_CORNERS: [[Point; 3]; 2] = [
    [Point::new(168.0, 0.0), Point::new(174.658, 0.0), Point::new(186.0, 6.0)],
    [Point::new(324.0, 79.0), Point::new(336.0, 85.348), Point::new(336.0, 92.0)],
];

/// Distance between the bounding box of a diamond and its edge. An arrowhead stops earlier, for the slope of the diamond
/// not to cover it.
fn diamond_inset(rect: Rect, side: Side, point: Point, has_head: bool) -> f64 {
    let center = rect.center();
    let shift = if side.is_horizontal() { point.y - center.y } else { point.x - center.x }.abs();
    // Half the width of an arrowhead is half the distance to its tip.
    let head = if has_head { HEAD_LENGTH } else { 0 };
    let reach = |back: f64| {
        let side_of_head = if back > 0.0 { back / 2.0 + HEAD_CLEARANCE } else { 0.0 };
        diamond_depth(rect, side, (shift - side_of_head).max(0.0)) + back
    };
    (0..=head).map(|back| reach(f64::from(back))).fold(f64::INFINITY, f64::min)
}

/// Distance between the bounding box of a diamond and its edge, at `shift` from the middle of a side.
fn diamond_depth(rect: Rect, side: Side, shift: f64) -> f64 {
    if side.is_horizontal() {
        let y = DIAMOND_BOX.height / 2.0 - shift / rect.height * DIAMOND_BOX.height;
        (DIAMOND_BOX.width - diamond_edge(y, |point| (point.y, point.x))) / DIAMOND_BOX.width * rect.width
    } else {
        let x = DIAMOND_BOX.width / 2.0 + shift / rect.width * DIAMOND_BOX.width;
        diamond_edge(x, |point| (point.x, point.y)) / DIAMOND_BOX.height * rect.height
    }
}

/// The other coordinate of the edge at `along`. `axes` gives both coordinates of a point, the known one first.
fn diamond_edge(along: f64, axes: impl Fn(Point) -> (f64, f64)) -> f64 {
    let between = |a: f64, b: f64, t: f64| a + (b - a) * t;
    let [top, right] = DIAMOND_CORNERS.map(|corner| corner.map(&axes));
    let (start, end) = (top[2], right[0]);
    if along < start.0 || along > end.0 {
        let [a, b, c] = if along < start.0 { top } else { right };
        let at = |t: f64, axis: fn((f64, f64)) -> f64| {
            between(between(axis(a), axis(b), t), between(axis(b), axis(c), t), t)
        };
        let (mut low, mut high) = (0.0, 1.0);
        for _ in 0..24 {
            let t = f64::midpoint(low, high);
            if at(t, |axes| axes.0) < along { low = t } else { high = t }
        }
        return at(low, |axes| axes.1);
    }
    between(start.1, end.1, (along - start.0) / (end.0 - start.0))
}

/// Radius of the corners of a shape.
pub fn corner_radius(role: Role, rect: Rect) -> f64 {
    match role {
        Role::Event | Role::Period => rect.height / 2.0,
        Role::Queue => 32.0,
        Role::Store => 0.0,
        _ => 20.0_f64.min(rect.width / 2.0),
    }
}

/// Distance between a side and the rounded corner that a link meets when it comes near its end.
fn corner_inset(rect: Rect, radius: f64, side: Side, point: Point) -> f64 {
    let to_end = if side.is_horizontal() {
        (point.y - rect.y).min(rect.bottom() - point.y)
    } else {
        (point.x - rect.x).min(rect.right() - point.x)
    };
    let past = (radius - to_end).clamp(0.0, radius);
    radius - (radius * radius - past * past).sqrt()
}

/// Distance between the bounding box of a store and its lid, at a fraction of its width.
fn lid_inset(fraction: f64) -> f64 {
    let (mut low, mut high) = (0.0, 1.0);
    for _ in 0..24 {
        let t = f64::midpoint(low, high);
        if t * t * (3.0 - 2.0 * t) < fraction { low = t } else { high = t }
    }
    LID - 72.0 * low * (1.0 - low)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_diamond_is_cut_where_it_is_drawn() {
        let rect = Rect::new(0.0, 0.0, DIAMOND_BOX.width, DIAMOND_BOX.height);
        let inset = |side, x, y| diamond_inset(rect, side, Point::new(x, y), false);
        assert!(inset(Side::Top, 168.0, 0.0).abs() < 1e-3);
        assert!(inset(Side::Left, 0.0, 92.0).abs() < 1e-3);
        assert!((inset(Side::Top, 186.0, 0.0) - 6.0).abs() < 1e-3);
        assert!((inset(Side::Bottom, 150.0, 184.0) - 6.0).abs() < 1e-3);
        assert!((inset(Side::Right, 336.0, 105.0) - 12.0).abs() < 1e-3);
        let head = |side, x, y| diamond_inset(rect, side, Point::new(x, y), true);
        assert!(head(Side::Right, 336.0, 92.0).abs() < 1e-3);
        assert!(head(Side::Right, 336.0, 105.0) < 11.0);
    }

    #[test]
    fn a_link_reaches_a_rounded_corner() {
        let rect = Rect::new(0.0, 0.0, 200.0, 80.0);
        let capsule = |side, x, y| corner_inset(rect, 40.0, side, Point::new(x, y));
        assert!(capsule(Side::Right, 200.0, 40.0).abs() < 1e-9);
        // 24 and 32 away from the centre of a circle of 40.
        assert!((capsule(Side::Right, 200.0, 16.0) - 8.0).abs() < 1e-9);
        assert!((capsule(Side::Left, 0.0, 72.0) - 16.0).abs() < 1e-9);
        assert!((capsule(Side::Top, 16.0, 0.0) - 8.0).abs() < 1e-9);
        assert!(capsule(Side::Bottom, 100.0, 80.0).abs() < 1e-9);
        assert!(corner_inset(rect, 0.0, Side::Top, Point::new(0.0, 0.0)).abs() < 1e-9);
    }

    #[test]
    fn the_lid_is_highest_in_the_middle() {
        assert!(lid_inset(0.5).abs() < 1e-6);
        assert!((lid_inset(0.0) - LID).abs() < 1e-3);
    }
}
