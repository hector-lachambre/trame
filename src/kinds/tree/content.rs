//! The text of an element: how it breaks, the room it takes, and how it is written.

use super::{Align, Fit, Place};
use crate::delta;
use crate::geometry::{Point, Rect};
use crate::graph::Flow;
use crate::kinds::nesting::Nesting;
use crate::model::{Change, Node};
use crate::shapes::{Paint, ceil8};
use crate::svg::{Anchor, Canvas};
use crate::text::{Fonts, GROUP_TITLE, NAME, SUBTITLE, Style, Weight};

const ROOT_NAME: Style = Style { size: 24.0, weight: Weight::SemiBold, line_height: 32.0 };
/// The names of a column are close to each other, and lighter.
const COLUMN_NAME: Style = Style { size: 20.0, weight: Weight::Medium, line_height: 28.0 };
const DESCRIPTION: Style = Style { line_height: 24.0, ..SUBTITLE };
/// Between the baselines of a name and of its description, for the root then for the others.
const ROOT_DROP: f64 = 28.0;
const DROP: f64 = 27.0;

/// Beside the text of a box.
const PADDING: f64 = 24.0;
/// The icon of a box above its name, and the one of a leaf beside it, with the space before the name.
const BOX_ICON: f64 = 32.0;
const LEAF_ICON: f64 = 24.0;
pub const LEAF_ICON_ROOM: f64 = 36.0;
/// From the baseline of a name up to the middle of its icon, above it then beside it.
const ICON_LIFT: f64 = 46.0;
const LEAF_ICON_LIFT: f64 = 7.0;

pub struct Content<'a> {
    pub node: &'a Node,
    pub is_leaf: bool,
    name: Vec<String>,
    description: Vec<String>,
    style: Style,
    /// Width of the longest line of the name, with the sign of its change, and of the description.
    pub name_width: f64,
    pub description_width: f64,
    /// Whether the description is a number with its unit, which can stand in a column.
    pub is_quantity: bool,
    pub width: f64,
    pub height: f64,
}

/// Widest line and narrowest box of an element at this depth.
fn limits(flow: Flow, fit: Fit, is_leaf: bool, depth: usize) -> (f64, f64) {
    let narrowest = match (flow, fit, depth) {
        (Flow::Downward, Fit::Usual, 0 | 1) => 304.0,
        (Flow::Downward, _, 0 | 1) => 240.0,
        (Flow::Downward, Fit::Usual, _) | (Flow::Rightward, _, 0) => 216.0,
        (Flow::Downward, ..) => 176.0,
        (Flow::Rightward, _, 1) => 224.0,
        (Flow::Rightward, ..) => 192.0,
    };
    let widest = match (flow, fit, is_leaf) {
        (Flow::Downward, Fit::Narrow, false) => 208.0,
        (Flow::Downward, _, false) => 264.0,
        (Flow::Downward, Fit::Narrow, true) | (Flow::Rightward, Fit::Narrow, false) => 168.0,
        (Flow::Downward, _, true) => 224.0,
        (Flow::Rightward, Fit::Narrow, true) => 240.0,
        (Flow::Rightward, _, true) => 320.0,
        (Flow::Rightward, _, false) => 208.0,
    };
    (widest, narrowest)
}

pub fn measure<'a>(tree: &Nesting<'a>, flow: Flow, fit: Fit, fonts: &Fonts) -> Vec<Content<'a>> {
    let content = |(id, node): (usize, &'a Node)| {
        let (is_leaf, depth) = (tree.is_leaf(id), tree.depths[id]);
        let (limit, narrowest) = limits(flow, fit, is_leaf, depth);
        let style = match (is_leaf, flow) {
            _ if depth == 0 => ROOT_NAME,
            (false, _) => NAME,
            (true, Flow::Downward) => GROUP_TITLE,
            (true, Flow::Rightward) => COLUMN_NAME,
        };
        Content::new(node, style, is_leaf, (limit, narrowest), fonts)
    };
    tree.nodes.iter().enumerate().map(content).collect()
}

impl<'a> Content<'a> {
    fn new(node: &'a Node, style: Style, is_leaf: bool, (limit, narrowest): (f64, f64), fonts: &Fonts) -> Self {
        let name = fonts.wrap(&node.title, style, limit);
        let description = node.description.as_deref().unwrap_or_default();
        let is_quantity = is_quantity(description);
        let description = fonts.wrap(description, DESCRIPTION, limit);
        let sign = if is_leaf { delta::label_offset(node.change) } else { 0.0 };
        let name_width = fonts.widest(&name, style).max(fonts.width(&name[0], style) + sign);
        let description_width = fonts.widest(&description, DESCRIPTION);
        let width = name_width.max(description_width);
        let has_icon = node.icon.is_some() && !is_leaf;
        let height = match (is_leaf, has_icon, description.is_empty()) {
            (true, _, true) => 32.0,
            (true, _, false) => 56.0,
            (false, true, true) => 104.0,
            (false, true, false) => 128.0,
            (false, false, true) => 64.0 + style.size - NAME.size,
            (false, false, false) => 88.0 + style.size - NAME.size,
        };
        let mut content = Self {
            node,
            is_leaf,
            name,
            description,
            style,
            name_width,
            description_width,
            is_quantity,
            width: if is_leaf { ceil8(width) } else { ceil8(width + 2.0 * PADDING).max(narrowest) },
            height,
        };
        content.height = ceil8(height + content.more_lines());
        content
    }

    /// Height of the lines after the first ones.
    fn more_lines(&self) -> f64 {
        self.more_names() + DESCRIPTION.line_height * self.description.len().saturating_sub(1) as f64
    }

    fn more_names(&self) -> f64 {
        self.style.line_height * (self.name.len() - 1) as f64
    }

    /// How many times its texts are cut.
    pub fn breaks(&self) -> usize {
        self.name.len() - 1 + self.description.len().saturating_sub(1)
    }

    /// Height of a leaf whose description is on the line of its name.
    pub fn name_height(&self) -> f64 {
        ceil8(32.0 + self.more_names())
    }

    /// From the middle of the element to the baseline of its name.
    fn first_baseline(&self, is_tabular: bool) -> f64 {
        let has_icon = self.node.icon.is_some() && !self.is_leaf;
        match (has_icon, self.description.is_empty() || is_tabular) {
            (true, true) => 30.0 - self.more_names() / 2.0,
            (true, false) => 16.0 - self.more_lines() / 2.0,
            (false, true) => (0.36 * self.style.size).round() - self.more_names() / 2.0,
            (false, false) => -5.0 - self.more_lines() / 2.0,
        }
    }

    pub fn draw(&self, canvas: &mut Canvas, place: &Place, is_delta: bool, depth: usize) {
        let theme = canvas.theme;
        let node = self.node;
        let mut paint = if is_delta { delta::paint(node, theme) } else { Paint::of(node, theme) };
        if self.is_leaf && node.highlighted {
            paint = Paint { name: &theme.accent, symbol: &theme.accent, description: &theme.secondary, ..paint };
        }
        let Rect { x, .. } = place.area;
        let Point { x: middle, y } = place.area.center();
        let first = y + self.first_baseline(place.is_tabular);
        if !self.is_leaf {
            // The first two levels stand out.
            let is_plain = !node.highlighted && node.change.is_none();
            let fill = if is_plain && depth < 2 { &theme.shape } else { paint.fill };
            let radius = if depth < 2 { 20.0 } else { 16.0 };
            canvas.rect(place.area, radius, fill, Some((paint.line, paint.width)));
            delta::draw_badge(canvas, node, place.area, None, &theme.canvas);
        }
        let (start, anchor) = match place.align {
            Align::Start => (x + place.icon_room, Anchor::Start),
            Align::Middle => (middle + place.icon_room / 2.0, Anchor::Middle),
            Align::End => (place.area.right() - place.icon_room, Anchor::End),
        };
        if let Some(icon) = &node.icon {
            let beside = LEAF_ICON_ROOM - LEAF_ICON / 2.0;
            let center = match place.align {
                _ if !self.is_leaf => Point::new(middle, first - ICON_LIFT),
                Align::Start => Point::new(start - beside, first - LEAF_ICON_LIFT),
                Align::Middle => {
                    let half = canvas.fonts.widest(&self.name, self.style) / 2.0;
                    Point::new(start - half - beside, first - LEAF_ICON_LIFT)
                }
                Align::End => Point::new(start + beside, first - LEAF_ICON_LIFT),
            };
            canvas.icon(icon, center, if self.is_leaf { LEAF_ICON } else { BOX_ICON }, paint.symbol);
        }
        if node.change == Some(Change::Removed) {
            for (row, line) in self.name.iter().enumerate() {
                let at = Point::new(start, first + self.style.line_height * row as f64);
                delta::strike(canvas, line, at, self.style, &theme.removed, anchor);
            }
        }
        if let Some(change) = node.change.filter(|_| self.is_leaf) {
            // On the side of the name that no link comes from.
            let width = canvas.fonts.width(&self.name[0], self.style);
            let beside = delta::label_offset(node.change) - delta::LABEL_SIGN;
            let at = match place.align {
                Align::Start => start + width + beside,
                Align::Middle => start + width / 2.0 + beside,
                Align::End => start - width - beside,
            };
            let center = Point::new(at, first - 0.36 * self.style.size);
            delta::draw_sign(canvas, change, center, delta::LABEL_SIGN);
        }
        let next = canvas.lines(&self.name, Point::new(start, first), self.style, paint.name, anchor);
        let below = next - self.style.line_height + if depth == 0 { ROOT_DROP } else { DROP };
        let (at, anchor) = match (place.is_tabular, place.align) {
            (true, _) => (Point::new(place.area.right(), first), Anchor::End),
            (false, Align::Middle) => (Point::new(middle, below), anchor),
            (false, _) => (Point::new(start, below), anchor),
        };
        canvas.lines(&self.description, at, DESCRIPTION, paint.description, anchor);
    }
}

/// Whether a text is a number, with a unit in one word at most: `2,400 kB`, `−4.5%`, `€12`.
fn is_quantity(text: &str) -> bool {
    let is_currency = |c: char| "€$£¥".contains(c);
    let number = text.trim().trim_start_matches(['+', '-', '−']).trim_start_matches(is_currency);
    let unit = number.trim_start_matches(|c: char| c.is_ascii_digit() || " .,'’\u{a0}\u{202f}".contains(c));
    number.starts_with(|c: char| c.is_ascii_digit())
        && !unit.contains(char::is_whitespace)
        && unit.chars().next().is_none_or(|c| c.is_alphabetic() || is_currency(c) || c == '%')
}

#[cfg(test)]
mod tests {
    use super::is_quantity;

    #[test]
    fn a_quantity_is_a_number_with_its_unit() {
        for text in ["0", "1 kB", "−4.5%", "2,400 kB", "€12", "12 €", "+3", "1'000", " 7 "] {
            assert!(is_quantity(text), "{text}");
        }
        for text in ["", "Data engineer", "2 data engineers", "24/7", "v2", "-", "10-20 kB", "€"] {
            assert!(!is_quantity(text), "{text}");
        }
    }
}
