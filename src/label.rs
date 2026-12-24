//! The label of a link: the sign of its change, its number, then its text.

use crate::delta;
use crate::geometry::{Point, Rect, Size};
use crate::model::Edge;
use crate::numbers;
use crate::svg::{Anchor, Canvas};
use crate::text::{Fonts, Style, label_height};

/// Space between a number and the text after it.
const GAP: f64 = 8.0;

/// What the sign and the number take ahead of the text.
pub fn offset(edge: &Edge) -> f64 {
    let number = edge.number.map_or(0.0, |number| numbers::LINK.width(number));
    let gap = if edge.number.is_some() && edge.label.is_some() { GAP } else { 0.0 };
    delta::label_offset(edge.change) + number + gap
}

/// The size of a label. A link that changes or that has a number shows it even without a text.
pub fn size(edge: &Edge, lines: &[String], style: Style, fonts: &Fonts) -> Option<Size> {
    let width = match (lines.is_empty(), edge.number, edge.change) {
        (false, ..) => offset(edge) + fonts.widest(lines, style),
        (true, Some(_), _) => offset(edge),
        (true, None, Some(_)) => 2.0 * delta::LABEL_SIGN,
        (true, None, None) => return None,
    };
    Some(Size { width, height: height(edge, lines.len()) })
}

/// Height of a label of so many lines.
pub fn height(edge: &Edge, lines: usize) -> f64 {
    label_height(lines).max(edge.number.map_or(0.0, |_| numbers::LINK.diameter))
}

/// Writes a label in the middle of `area`, from its left side.
pub fn draw(canvas: &mut Canvas, edge: &Edge, lines: &[String], area: Rect, style: Style, ink: &str) {
    let above = style.line_height * lines.len().saturating_sub(1) as f64 / 2.0;
    write(canvas, edge, lines, Point::new(area.x, area.center().y - above + 0.36 * style.size), style, ink);
}

/// Writes a label from `start` on the baseline of its first line. `ink` is the colour of a text that does not change.
pub fn write(canvas: &mut Canvas, edge: &Edge, lines: &[String], start: Point, style: Style, ink: &str) {
    let middle = start.y - 0.36 * style.size;
    if let Some(change) = edge.change {
        delta::draw_sign(canvas, change, Point::new(start.x + delta::LABEL_SIGN, middle), delta::LABEL_SIGN);
    }
    if let Some(number) = edge.number {
        let at = Point::new(start.x + delta::label_offset(edge.change), middle);
        numbers::LINK.draw(canvas, number, at);
    }
    for (row, line) in lines.iter().enumerate() {
        let at = Point::new(start.x + offset(edge), start.y + style.line_height * row as f64);
        canvas.text(line, at, style, if edge.change.is_some() { &canvas.theme.ink } else { ink }, Anchor::Start);
    }
}
