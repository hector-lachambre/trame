//! The axis of a scale: the names of its graduations over the drawing, and the lines where they are marked.

use super::calendar::Minutes;
use super::scale::{CUT, Scale, Tick};
use crate::geometry::Point;
use crate::model::Diagram;
use crate::svg::{Anchor, Canvas, num};
use crate::text::{Style, Weight};
use crate::words::Words;

const GRADUATION: Style = Style { size: 16.0, weight: Weight::Regular, line_height: 24.0 };
const CONTEXT: Style = Style { size: 16.0, weight: Weight::SemiBold, line_height: 24.0 };
/// Where the line stops on both sides of a cut.
const CUT_EDGE: f64 = 16.0;
/// Height of a graduation on a line.
const MARK: f64 = 10.0;
/// Between two names.
const NAME_GAP: f64 = 8.0;
/// Under the names.
const UNDER: f64 = 10.0;

/// A scale, and where it starts on the page.
pub struct Axis {
    pub scale: Scale,
    /// The year, the month or the day of the graduations.
    contexts: Vec<Tick>,
    words: &'static Words,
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

    /// What the names take.
    pub fn height(&self) -> f64 {
        GRADUATION.line_height + UNDER + if self.contexts.is_empty() { 0.0 } else { CONTEXT.line_height }
    }

    /// The names of the graduations, under the year, the month or the day they belong to.
    pub fn draw_names(&self, canvas: &mut Canvas, top: f64) {
        let theme = canvas.theme;
        let baseline = top + self.height() - UNDER - 7.0;
        let width = |canvas: &Canvas, tick: &Tick, style| canvas.fonts.width(&tick.label, style);
        for tick in &self.contexts {
            // A name that does not fit belongs to a graduation the drawing cuts short.
            if tick.from + width(canvas, tick, CONTEXT) <= tick.to.min(self.scale.width()) {
                let at = Point::new(self.left + tick.from, baseline - GRADUATION.line_height);
                canvas.text(&tick.label, at, CONTEXT, &theme.ink, Anchor::Start);
            }
        }
        let has_instants = self.scale.has_instants();
        let mut free = 0.0;
        for tick in self.scale.ticks(self.words) {
            let width = width(canvas, &tick, GRADUATION);
            // An instant has its name on its graduation, a month between two of them.
            let middle = if has_instants { tick.from } else { f64::midpoint(tick.from, tick.to) };
            let x = (middle - width / 2.0).max(0.0);
            let x = if has_instants { x.min(self.scale.width() - width) } else { x };
            if x >= free && x + width <= self.scale.width() {
                let at = Point::new(self.left + x, baseline);
                canvas.text(&tick.label, at, GRADUATION, &theme.secondary, Anchor::Start);
                free = x + width + NAME_GAP;
            }
        }
        for (x, length) in self.scale.cuts(self.words) {
            let at = Point::new(self.left + x + CUT / 2.0, baseline);
            canvas.text(&length, at, GRADUATION, &theme.secondary, Anchor::Middle);
        }
    }

    /// A line with its graduations, open where the scale is cut. Those that `is_hidden` tells would touch something.
    pub fn draw_line(&self, canvas: &mut Canvas, y: f64, is_hidden: impl Fn(f64) -> bool) {
        let color = &canvas.theme.outline;
        let mut line = String::new();
        let mut from = self.left;
        for (x, _) in self.scale.cuts(self.words) {
            let (left, right) = (self.left + x + CUT_EDGE, self.left + x + CUT - CUT_EDGE);
            line.push_str(&format!("M{} {}H{}", num(from), num(y), num(left)));
            for x in [left, right] {
                line.push_str(&format!("M{} {}l8 -16", num(x - 4.0), num(y + 8.0)));
            }
            from = right;
        }
        line.push_str(&format!("M{} {}H{}", num(from), num(y), num(self.right())));
        canvas.path(&line, "none", Some((color, 2.0)));

        let ticks = self.scale.ticks(self.words).into_iter().map(|tick| self.left + tick.from);
        let shown = ticks.chain([self.right()]).filter(|x| !is_hidden(*x));
        let marks: String = shown.map(|x| format!("M{} {}v{MARK}", num(x), num(y - MARK / 2.0))).collect();
        canvas.path(&marks, "none", Some((color, 1.25)));
    }
}
