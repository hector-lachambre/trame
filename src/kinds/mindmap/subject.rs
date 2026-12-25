//! The subject, in an ellipse that hides where the main branches start.

use crate::geometry::{Point, Rect, Size};
use crate::model::Diagram;
use crate::shapes::ceil_to;
use crate::svg::{Anchor, Canvas};
use crate::text::{DESCRIPTION, Fonts, Style, Weight};

const NAME: Style = Style { size: 30.0, weight: Weight::SemiBold, line_height: 38.0 };
const LIMIT: f64 = 272.0;
const NARROWEST: f64 = 192.0;
/// What the ellipse adds to the lines of its text.
const PADDING: Size = Size { width: 72.0, height: 74.0 };
/// Between the ink of a line and the edge of the ellipse.
const CLEARANCE: Size = Size { width: 12.0, height: 6.0 };
/// From the middle of the ellipse down to the baseline of a single line.
const DROP: f64 = 11.0;

pub struct Subject {
    name: Vec<String>,
    description: Vec<String>,
    /// Half of the width and of the height of the ellipse.
    pub radii: Size,
}

impl Subject {
    pub fn new(diagram: &Diagram, fonts: &Fonts) -> Self {
        let name = fonts.wrap(&diagram.title, NAME, LIMIT);
        let description = fonts.wrap(diagram.subtitle.as_deref().unwrap_or_default(), DESCRIPTION, LIMIT);
        let text = fonts.widest(&name, NAME).max(fonts.widest(&description, DESCRIPTION));
        let lines = NAME.line_height * name.len() as f64 + DESCRIPTION.line_height * description.len() as f64;
        let radii = Size {
            width: ceil_to(16.0, text + PADDING.width).max(NARROWEST) / 2.0,
            height: ceil_to(8.0, lines + PADDING.height) / 2.0,
        };
        let subject = Self { name, description, radii };
        // How far the farthest corner of a line is, from 0 in the middle to 1 on the ellipse.
        let farthest = subject.lines().flat_map(|(line, style, baseline)| {
            let x = (fonts.width(line, style) / 2.0 + CLEARANCE.width) / radii.width;
            [baseline - fonts.ascent(line, style), baseline + fonts.descent(line, style)]
                .map(|y| x.hypot((y.abs() + CLEARANCE.height) / radii.height))
        });
        let scale = farthest.fold(1.0, f64::max);
        if scale == 1.0 {
            return subject;
        }
        let radii = Size { width: ceil_to(8.0, scale * radii.width), height: ceil_to(4.0, scale * radii.height) };
        Self { radii, ..subject }
    }

    /// Each line, with its baseline from the middle of the ellipse.
    fn lines(&self) -> impl Iterator<Item = (&String, Style, f64)> {
        let first = DROP
            - NAME.line_height * (self.name.len() - 1) as f64 / 2.0
            - DESCRIPTION.line_height * self.description.len() as f64 / 2.0;
        let below = first + NAME.line_height * (self.name.len() - 1) as f64 + DESCRIPTION.line_height;
        let name = self.name.iter().enumerate().map(move |(row, line)| (line, NAME, first, row));
        let description = self.description.iter().enumerate().map(move |(row, line)| (line, DESCRIPTION, below, row));
        name.chain(description).map(|(line, style, first, row)| (line, style, first + style.line_height * row as f64))
    }

    /// `is_focus` when no idea stands out more than the subject.
    pub fn draw(&self, canvas: &mut Canvas, center: Point, is_focus: bool) {
        let theme = canvas.theme;
        let (fill, ink) = if is_focus { (&theme.accent, &theme.on_accent) } else { (&theme.ink, &theme.canvas) };
        canvas.ellipse(Rect::centered(center, 2.0 * self.radii.width, 2.0 * self.radii.height), fill);
        for (line, style, baseline) in self.lines() {
            canvas.text(line, Point::new(center.x, center.y + baseline), style, ink, Anchor::Middle);
        }
    }
}
