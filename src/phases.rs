//! The phases of a process: a bracket along the lanes, outside of their frame, with a name.

use crate::geometry::{Point, Rect, Size};
use crate::graph::Flow;
use crate::model::{Diagram, Phase};
use crate::svg::{Anchor, Canvas, num};
use crate::text::{Fonts, Style, Weight};

const NAME: Style = Style { size: 20.0, weight: Weight::SemiBold, line_height: 25.0 };
/// Widest name beside lanes that stand side by side.
const BESIDE: f64 = 180.0;
/// What a bracket keeps on both sides of its name.
const MARGIN: f64 = 8.0;
/// From the frame of the lanes to the ticks of the brackets, then the length of a tick.
const CLEARANCE: f64 = 10.0;
const TICK: f64 = 8.0;
const LINE: f64 = 2.0;
/// From a bracket to its name, above it or beside it.
const LIFT: f64 = 8.0;
const ASIDE: f64 = 12.0;
/// Height of a capital letter, and what goes under the baseline, as shares of the size of the text.
const CAPITAL: f64 = 0.727;
const DESCENT: f64 = 0.24;

/// The least room for the name of a phase: its width on two lines above the lanes, its height beside them.
pub fn measure(phase: &Phase, fonts: &Fonts) -> Size {
    let beside = fonts.wrap(&phase.title, NAME, BESIDE).len() as f64;
    Size { width: two_lines(&phase.title, fonts) + 2.0 * MARGIN, height: beside * NAME.line_height + 2.0 * MARGIN }
}

/// Width of the longest line of a name broken in two where it is the most even.
fn two_lines(name: &str, fonts: &Fonts) -> f64 {
    let whole = fonts.width(name, NAME);
    let breaks = name.match_indices(' ').map(|(at, _)| {
        let (first, second) = (&name[..at], &name[at + 1..]);
        fonts.width(first, NAME).max(fonts.width(second, NAME))
    });
    breaks.fold(whole, f64::min).ceil()
}

/// The brackets of a drawing, from its lanes.
pub struct Brackets {
    flow: Flow,
    /// Where each one starts and ends along the process, and the lines of its name.
    all: Vec<((f64, f64), Vec<String>)>,
}

impl Brackets {
    /// `cells` is where the steps of each phase start and end: a bracket goes from its first element to its last one, and
    /// further when its name is longer.
    pub fn new(diagram: &Diagram, nodes: &[Rect], cells: &[(f64, f64)], flow: Flow, fonts: &Fonts) -> Self {
        let extent =
            |rect: &Rect| if flow == Flow::Rightward { (rect.x, rect.right()) } else { (rect.y, rect.bottom()) };
        let bracket = |(phase, &(low, high)): (&Phase, &(f64, f64))| {
            let held = phase.nodes.iter().map(|&node| extent(&nodes[node]));
            let (start, end) = held.reduce(|a, b| (a.0.min(b.0), a.1.max(b.1))).expect("a phase is never empty");
            let room = measure(phase, fonts);
            let least = if flow == Flow::Rightward { room.width } else { room.height };
            let missing = (least - (end - start)).max(0.0) / 2.0;
            let shift = (low - (start - missing)).max(0.0) - (end + missing - high).max(0.0);
            let (start, end) = ((start - missing + shift).round(), (end + missing + shift).round());
            let limit = if flow == Flow::Rightward { end - start - 2.0 * MARGIN } else { BESIDE };
            ((start, end), fonts.wrap(&phase.title, NAME, limit))
        };
        Self { flow, all: diagram.phases.iter().zip(cells).map(bracket).collect() }
    }

    /// The room they take before the lanes: above them, or on their left.
    pub fn room(&self, fonts: &Fonts) -> Point {
        let line = CLEARANCE + TICK;
        match self.flow {
            _ if self.all.is_empty() => Point::new(0.0, 0.0),
            Flow::Rightward => {
                let lines = self.all.iter().map(|(_, lines)| lines.len()).max().unwrap_or(0);
                let text = CAPITAL + DESCENT;
                Point::new(0.0, (line + LIFT + NAME.line_height * (lines - 1) as f64 + text * NAME.size).ceil())
            }
            Flow::Downward => {
                let widest = self.all.iter().map(|(_, lines)| fonts.widest(lines, NAME)).fold(0.0, f64::max);
                Point::new((line + ASIDE + widest).ceil(), 0.0)
            }
        }
    }

    /// Draws them before lanes whose frame starts at `corner`.
    pub fn draw(&self, canvas: &mut Canvas, corner: Point) {
        let theme = canvas.theme;
        let stroke = Some((theme.outline.as_str(), LINE));
        for ((start, end), lines) in &self.all {
            let above = NAME.line_height * (lines.len() - 1) as f64;
            match self.flow {
                Flow::Rightward => {
                    let (start, end) = (corner.x + start, corner.x + end);
                    let (tip, bar) = (corner.y - CLEARANCE, corner.y - CLEARANCE - TICK);
                    let line = format!("M{} {}V{}H{}V{}", num(start), num(tip), num(bar), num(end), num(tip));
                    canvas.path(&line, "none", stroke);
                    let first = bar - LIFT - DESCENT * NAME.size - above;
                    let at = Point::new(f64::midpoint(start, end), first);
                    canvas.lines(lines, at, NAME, &theme.symbol, Anchor::Middle);
                }
                Flow::Downward => {
                    let (start, end) = (corner.y + start, corner.y + end);
                    let (tip, bar) = (corner.x - CLEARANCE, corner.x - CLEARANCE - TICK);
                    let line = format!("M{} {}H{}V{}H{}", num(tip), num(start), num(bar), num(end), num(tip));
                    canvas.path(&line, "none", stroke);
                    let first = f64::midpoint(start, end) + CAPITAL * NAME.size / 2.0 - above / 2.0;
                    for (row, line) in lines.iter().enumerate() {
                        let x = bar - ASIDE - canvas.fonts.width(line, NAME);
                        let at = Point::new(x, first + NAME.line_height * row as f64);
                        canvas.text(line, at, NAME, &theme.symbol, Anchor::Start);
                    }
                }
            }
        }
    }
}
