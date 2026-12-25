//! The axis of a scale: its line, its graduations, and the year, the month or the day they belong to.

use super::calendar::Minutes;
use super::scale::{CUT, Scale, Tick};
use crate::geometry::Point;
use crate::model::Diagram;
use crate::svg::{Anchor, Canvas, num};
use crate::text::{Style, Weight};
use crate::words::Words;

const GRADUATION: Style = Style { size: 17.0, weight: Weight::Regular, line_height: 24.0 };
const CONTEXT: Style = Style { size: 17.0, weight: Weight::SemiBold, line_height: 24.0 };
/// Where the line stops on both sides of a cut.
const CUT_EDGE: f64 = 16.0;
/// Length of a graduation that has its label underneath.
const INSTANT: f64 = 8.0;
/// Between a graduation and what it says.
const TICK_GAP: f64 = 6.0;

/// A scale, and where it starts on the page.
pub struct Axis {
    pub scale: Scale,
    /// The year, the month or the day of the graduations.
    contexts: Vec<Tick>,
    pub words: &'static Words,
    pub left: f64,
}

impl Axis {
    /// The title of the diagram often says the year already: it is not repeated.
    pub fn new(scale: Scale, left: f64, diagram: &Diagram) -> Self {
        let words = diagram.language.words();
        let is_known = |contexts: &[Tick]| matches!(contexts, [only] if diagram.title.contains(&only.label));
        let contexts = Some(scale.contexts(words)).filter(|contexts| !is_known(contexts)).unwrap_or_default();
        Self { scale, contexts, words, left }
    }

    pub fn x(&self, at: Minutes) -> f64 {
        self.left + self.scale.x(at)
    }

    pub fn right(&self) -> f64 {
        self.left + self.scale.width()
    }

    /// What the graduations and their labels take under the line.
    pub fn height(&self) -> f64 {
        if self.contexts.is_empty() { 36.0 } else { 60.0 }
    }

    /// The line, open where the scale is cut.
    pub fn draw_line(&self, canvas: &mut Canvas, y: f64) {
        let mut data = String::new();
        let mut from = self.left;
        for (x, _) in self.scale.cuts(self.words) {
            let (left, right) = (self.left + x + CUT_EDGE, self.left + x + CUT - CUT_EDGE);
            data.push_str(&format!("M{} {y}H{}", num(from), num(left)));
            for x in [left, right] {
                data.push_str(&format!("M{} {}l8 -16", num(x - 4.0), num(y + 8.0)));
            }
            from = right;
        }
        data.push_str(&format!("M{} {y}H{}", num(from), num(self.right())));
        canvas.path(&data, "none", Some((&canvas.theme.outline, 2.0)));
    }

    /// The line, its graduations, and under them the year, the month or the day they belong to.
    pub fn draw(&self, canvas: &mut Canvas, y: f64) {
        let theme = canvas.theme;
        self.draw_line(canvas, y);
        let ticks = self.scale.ticks(self.words);
        let (contexts, height) = (&self.contexts, self.height());
        let has_instants = self.scale.has_instants();
        let depth = |tick: &Tick| {
            let is_first = contexts.is_empty() || contexts.iter().any(|context| context.from == tick.from);
            match (has_instants, is_first) {
                (true, _) => INSTANT,
                (false, true) => height,
                (false, false) => 28.0,
            }
        };
        let mark = |tick: &Tick| format!("M{} {y}v{}", num(self.left + tick.from), num(depth(tick)));
        let marks: String = ticks.iter().map(mark).collect();
        canvas.path(&marks, "none", Some((&theme.frame, 1.5)));
        // An instant is written under its graduation, a month after the graduation it starts with.
        let gap = if has_instants { -canvas.fonts.width(&ticks[0].label, GRADUATION) / 2.0 } else { TICK_GAP };
        for (labels, style, color, baseline) in
            [(&ticks, GRADUATION, &theme.secondary, 25.0), (contexts, CONTEXT, &theme.ink, height - 10.0)]
        {
            for tick in labels {
                // A label that does not fit belongs to a graduation the drawing cuts short.
                let start = (tick.from + gap).max(0.0);
                let end = (tick.to + gap.min(0.0)).min(self.scale.width());
                if start + canvas.fonts.width(&tick.label, style) <= end {
                    let at = Point::new(self.left + start, y + baseline + if has_instants { 2.0 } else { 0.0 });
                    canvas.text(&tick.label, at, style, color, Anchor::Start);
                }
            }
        }
        for (x, length) in self.scale.cuts(self.words) {
            let at = Point::new(self.left + x + CUT / 2.0, y + 25.0);
            canvas.text(&length, at, GRADUATION, &theme.secondary, Anchor::Middle);
        }
    }
}
