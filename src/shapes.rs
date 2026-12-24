//! The shape of each role: how much room its text needs, where links touch it, what outlines it.

use crate::entity;
use crate::geometry::{Point, Rect, Side, Size};
use crate::model::{Diagram, DiagramKind, Endpoint, Node, Role};
use crate::states;
use crate::svg::OUTLINE_WIDTH;
use crate::text::{self, Fonts, NAME, Style};
use crate::theme::Theme;

/// Depth of the lid of a store.
pub const LID: f64 = 18.0;
/// Space between the outline of an element and the tip of a link.
const TOUCH: f64 = 1.0;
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
            return Self {
                fill: &theme.accent,
                line: &theme.accent,
                seam: &theme.on_accent,
                name: &theme.on_accent,
                description: &theme.on_accent_secondary,
                symbol: &theme.on_accent,
                width: OUTLINE_WIDTH,
            };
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
}

/// Elements that keep their own size in the middle of their cell instead of filling it.
pub fn keeps_own_size(node: &Node) -> bool {
    is_frameless(node)
        || matches!(node.role, Role::Event | Role::Decision | Role::Icon | Role::Entity)
        || node.role.is_disc()
}

/// Elements that stand in open space, without an outline.
pub fn is_frameless(node: &Node) -> bool {
    matches!(node.role, Role::Person | Role::External) && !node.highlighted
}

/// Widest line of an ordinary element. The steps of a process share the width of the page, so theirs is short.
pub fn text_limit(diagram: &Diagram) -> f64 {
    if diagram.kind == DiagramKind::Swimlane { 184.0 } else { TEXT_LIMIT - 64.0 * diagram.crowding() }
}

/// `tightness` goes from 0 for a small diagram to 1 for a large one, with narrower boxes.
pub fn measure(node: &Node, tightness: f64, text_limit: f64, fonts: &Fonts) -> Content {
    if node.role.is_disc() {
        return states::measure_disc(node.role);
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
        Role::Entity if entity::is_table(node) => entity::measure(node, fonts),
        // With or without a description, states weigh the same.
        Role::State => boxed(Size { width: narrowest, height: height.max(88.0) }, 20.0),
        Role::Service | Role::Step | Role::Person | Role::External | Role::Entity | Role::Period => {
            boxed(Size { width: narrowest, height }, 20.0)
        }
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
    Content { name, description, description_style, size }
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
    (value / 8.0).ceil() * 8.0
}

pub fn is_decision(diagram: &Diagram, endpoint: Endpoint) -> bool {
    matches!(endpoint, Endpoint::Node(node) if diagram.nodes[node].role == Role::Decision)
}

/// The point where a link touches a side of an element, at `across` along that side.
pub fn attach(node: &Node, rect: Rect, side: Side, across: f64) -> Point {
    let point = on_side(rect, side, across);
    let inset = match node.role {
        Role::Decision => diamond_inset(rect, side, point),
        Role::Icon => match side {
            Side::Bottom => -ICON_GAP,
            Side::Top => (rect.height - ICON) / 2.0 - ICON_GAP,
            Side::Left | Side::Right => (rect.width - ICON) / 2.0 - ICON_GAP,
        },
        Role::Entity => entity::halo(node),
        Role::Start | Role::End => states::disc_inset(rect, side, point),
        Role::Store if !side.is_horizontal() => lid_inset((point.x - rect.x) / rect.width),
        _ => 0.0,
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

/// Distance between the bounding box of a diamond and its edge.
fn diamond_inset(rect: Rect, side: Side, point: Point) -> f64 {
    let center = rect.center();
    if side.is_horizontal() {
        (point.y - center.y).abs() / rect.height * rect.width
    } else {
        (point.x - center.x).abs() / rect.width * rect.height
    }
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
    fn the_lid_is_highest_in_the_middle() {
        assert!(lid_inset(0.5).abs() < 1e-6);
        assert!((lid_inset(0.0) - LID).abs() < 1e-3);
    }
}
