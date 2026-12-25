//! The text of a task, of an event or of a period: a few lines in the styles of the diagrams proportional to time.

use crate::geometry::{Point, Size};
use crate::svg::{Anchor, Canvas};
use crate::text::{Fonts, Style, Weight};

pub const NAME: Style = Style { size: 18.0, weight: Weight::SemiBold, line_height: 24.0 };
pub const DETAIL: Style = Style { size: 16.0, weight: Weight::Regular, line_height: 22.0 };
pub const STRONG: Style = Style { size: 16.0, weight: Weight::SemiBold, line_height: 22.0 };

const ICON: f64 = 24.0;
const ICON_GAP: f64 = 8.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Tone {
    Ink,
    Accent,
    Secondary,
}

#[derive(Clone)]
struct Part {
    text: String,
    style: Style,
    tone: Tone,
    /// Where it starts on its line.
    left: f64,
}

#[derive(Clone, Default)]
struct Line {
    icon: Option<String>,
    parts: Vec<Part>,
    width: f64,
    height: f64,
}

#[derive(Clone, Default)]
pub struct Label {
    lines: Vec<Line>,
    pub size: Size,
}

impl Label {
    /// Adds a text on lines of its own, no wider than `limit`.
    pub fn write(&mut self, text: &str, style: Style, tone: Tone, limit: f64, fonts: &Fonts) {
        for line in fonts.wrap(text, style, limit) {
            self.lines.push(Line { height: style.line_height, ..Line::default() });
            self.append(&line, style, tone, 0.0, fonts);
        }
    }

    /// Adds a text on the last line, after a gap.
    pub fn append(&mut self, text: &str, style: Style, tone: Tone, gap: f64, fonts: &Fonts) {
        let line = self.lines.last_mut().expect("there is a line to go on with");
        let left = line.width + gap;
        line.width = left + fonts.width(text, style);
        line.parts.push(Part { text: text.to_owned(), style, tone, left });
        self.measure();
    }

    /// Adds an empty line, for what [`Label::append`] adds.
    pub fn break_line(&mut self, style: Style) {
        self.lines.push(Line { height: style.line_height, ..Line::default() });
    }

    /// Puts an icon before the first line.
    pub fn put_icon(&mut self, icon: &str) {
        let line = self.lines.first_mut().expect("an icon goes with a text");
        line.icon = Some(icon.to_owned());
        line.parts.iter_mut().for_each(|part| part.left += ICON + ICON_GAP);
        line.width += ICON + ICON_GAP;
        self.measure();
    }

    /// Adds another label under this one.
    pub fn stack(&mut self, mut other: Label, gap: f64) {
        if let Some(last) = self.lines.last_mut() {
            last.height += gap;
        }
        self.lines.append(&mut other.lines);
        self.measure();
    }

    /// The width of the last line.
    pub fn last_width(&self) -> f64 {
        self.lines.last().map_or(0.0, |line| line.width)
    }

    fn measure(&mut self) {
        let width = self.lines.iter().map(|line| line.width).fold(0.0, f64::max).ceil();
        self.size = Size { width, height: self.lines.iter().map(|line| line.height).sum() };
    }

    /// Writes it in the box that starts at `at`, against one of its sides or in its middle.
    pub fn draw(&self, canvas: &mut Canvas, at: Point, anchor: Anchor) {
        let theme = canvas.theme;
        let mut top = at.y;
        for line in &self.lines {
            let free = self.size.width - line.width;
            let left = at.x
                + match anchor {
                    Anchor::Start => 0.0,
                    Anchor::Middle => free / 2.0,
                    Anchor::End => free,
                };
            // The parts of a line share the baseline of the largest one.
            let largest = line.parts.iter().map(|part| part.style).max_by(|a, b| a.size.total_cmp(&b.size));
            let style = largest.expect("a line has a text");
            let middle = top + style.line_height / 2.0;
            if let Some(icon) = &line.icon {
                canvas.icon(icon, Point::new(left + ICON / 2.0, middle), ICON, &theme.symbol);
            }
            for part in &line.parts {
                let color = match part.tone {
                    Tone::Ink => &theme.ink,
                    Tone::Accent => &theme.accent,
                    Tone::Secondary => &theme.secondary,
                };
                let at = Point::new(left + part.left, middle + style.size * 0.36);
                canvas.text(&part.text, at, part.style, color, Anchor::Start);
            }
            top += line.height;
        }
    }
}
