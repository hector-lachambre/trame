//! The numbers that a page calls the steps and the links by.
//!
//! An outline with a digit, never a filled disc: those are the signs of what changes between two versions.

use crate::geometry::{Point, Rect};
use crate::svg::{Anchor, Canvas};
use crate::text::{Style, Weight};

/// What each digit after the first one adds.
const DIGIT: f64 = 8.0;
const OUTLINE: f64 = 2.0;
/// Height of a digit, as a share of the size of the text.
const DIGIT_HEIGHT: f64 = 0.727;

/// The look of a number: a disc, that widens with its digits.
#[derive(Debug, Clone, Copy)]
pub struct Badge {
    pub diameter: f64,
    style: Style,
}

/// On the corner of a step.
pub const STEP: Badge =
    Badge { diameter: 28.0, style: Style { size: 17.0, weight: Weight::SemiBold, line_height: 24.0 } };
/// Before the label of a link.
pub const LINK: Badge =
    Badge { diameter: 24.0, style: Style { size: 15.0, weight: Weight::SemiBold, line_height: 24.0 } };

impl Badge {
    pub fn width(self, number: usize) -> f64 {
        self.diameter + DIGIT * number.to_string().len().saturating_sub(1) as f64
    }

    /// Draws a number from the middle of its left side.
    pub fn draw(self, canvas: &mut Canvas, number: usize, left: Point) {
        let theme = canvas.theme;
        let area = Rect::new(left.x, left.y - self.diameter / 2.0, self.width(number), self.diameter);
        let inner = area.inflate(-OUTLINE / 2.0);
        canvas.rect(inner, inner.height / 2.0, &theme.surface, Some((&theme.symbol, OUTLINE)));
        let baseline = left.y + DIGIT_HEIGHT * self.style.size / 2.0;
        let at = Point::new(area.center().x, baseline);
        canvas.text(&number.to_string(), at, self.style, &theme.ink, Anchor::Middle);
    }
}

/// From the top left corner of a step to the middle of its number, and the ring that separates it from the outline.
const INSET: f64 = 9.0;
const RING: f64 = 3.0;

/// The number of a step, on its top left corner: a sign of change has the other one.
pub fn draw_on_corner(canvas: &mut Canvas, number: usize, step: Rect, backdrop: &str) {
    let radius = STEP.diameter / 2.0;
    let left = Point::new(step.x + INSET - radius, step.y + INSET);
    let around = Rect::new(left.x, left.y - radius, STEP.width(number), STEP.diameter).inflate(RING);
    canvas.rect(around, around.height / 2.0, backdrop, None);
    STEP.draw(canvas, number, left);
}
